//! Draft-bar reference loading and enemy roster helpers of the capture host. Moved out of `capture_host.rs` unchanged.

use super::*;

/// Render the scoreboard level templates from the installed game fonts and log the outcome:
/// counts and a failure code only, never a path.
pub(super) fn load_level_templates() -> Option<crate::scoreboard_reader::LevelTemplates> {
    let result = crate::intake::locate_game()
        .map_err(|_| "game_not_found")
        .and_then(|game| crate::scoreboard_reader::LevelTemplates::from_game(&game));
    match result {
        Ok(templates) => {
            crate::log_info!(
                "capture_host",
                "scoreboard_level_templates",
                "scoreboard level templates built",
                templates = templates.len(),
                failure = "none"
            );
            Some(templates)
        }
        Err(failure) => {
            crate::log_info!(
                "capture_host",
                "scoreboard_level_templates",
                "scoreboard level templates not built",
                templates = 0,
                failure = failure
            );
            None
        }
    }
}

/// Build 5b references from the installed game and log the outcome: counts, a failure code and
/// the bounded internal `npc_dota_hero_*` ids that have no reference image (game data, not player
/// data); never a path (paths contain the Windows user name) or a display name.
pub(super) fn load_draft_references() -> DraftBarMatcher {
    let Ok(game) = crate::intake::locate_game() else {
        crate::log_info!(
            "capture_host",
            "draft_references_built",
            "draft bar references not built",
            built = 0,
            failure = "game_not_found"
        );
        return DraftBarMatcher::empty();
    };
    let Ok(vpk) = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")) else {
        crate::log_info!(
            "capture_host",
            "draft_references_built",
            "draft bar references not built",
            built = 0,
            failure = "vpk_unreadable"
        );
        return DraftBarMatcher::empty();
    };
    let (matcher, report) = DraftBarMatcher::from_vpk_with_report(&vpk);
    crate::log_info!(
        "capture_host",
        "draft_references_built",
        "draft bar references built",
        roster = report.roster,
        built = report.built,
        ycocg = report.ycocg,
        missing = report.missing,
        missing_ids = report.missing_ids_field(),
        unreadable = report.unreadable,
        decode_failed = report.decode_failed,
        templates = report.templates(),
        alternates_added = report.alternates_added,
        heroes_with_alternates = report.heroes_with_alternates,
        failure = report.failure
    );
    matcher
}

pub(super) fn draft_bar_window_allowed(label: &str) -> bool {
    label == "control"
}

/// Read only the fresh, identified hero keys from the existing 5b memory packet. The packet's
/// pixels and other metadata remain local and are not returned to the draft-column host.
pub(crate) fn draft_bar_snapshot() -> crate::hero_stats::host::DraftBarObservation {
    let Some(draft) = DRAFT_BAR.get() else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let memory = lock(&draft.memory);
    let snapshot = draft.gsi.read();
    let epoch = if HOST_STOP.load(Ordering::Acquire) {
        None
    } else {
        draft_epoch(&snapshot)
    };
    let Some(epoch) = epoch else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let (config, _, _, commands) = draft.config.snapshot();
    let display_enabled = !config.paused && !commands.invalidated;
    let Ok(packet) = memory.packet(Some(epoch), Instant::now(), display_enabled) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let Some(header) = packet.get(..4) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let metadata_len = u32::from_le_bytes(header.try_into().unwrap_or_default()) as usize;
    let Some(metadata) = packet.get(4..4usize.saturating_add(metadata_len)) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let Ok(metadata) = serde_json::from_slice::<Value>(metadata) else {
        return crate::hero_stats::host::DraftBarObservation::default();
    };
    let available = metadata.get("active").and_then(Value::as_bool) == Some(true)
        && metadata.get("has_frame").and_then(Value::as_bool) == Some(true)
        && display_enabled;
    if !available {
        return crate::hero_stats::host::DraftBarObservation::default();
    }
    let slots: Vec<crate::hero_stats::counters::IdentifiedSlot> = metadata
        .get("slots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|slot| slot.get("reason").and_then(Value::as_str) == Some("identified"))
        .filter_map(|slot| {
            let key = slot.get("hero_id").and_then(Value::as_str)?;
            (key.starts_with("npc_dota_hero_") && key.len() <= 128).then(|| {
                crate::hero_stats::counters::IdentifiedSlot {
                    hero_key: key.to_owned(),
                    side: slot
                        .get("team")
                        .and_then(Value::as_str)
                        .and_then(crate::hero_stats::counters::Side::from_slot_team),
                }
            })
        })
        .collect();
    crate::hero_stats::host::DraftBarObservation {
        available,
        hero_keys: slots.iter().map(|slot| slot.hero_key.clone()).collect(),
        slots,
    }
}

/// The five enemy slots in strip order (the roster's own slot order, Radiant 0-4 or Dire 5-9),
/// each with its held hero or `None` when that slot is still unknown, only from the current,
/// fresh Live GSI session. The roster is held in match-local draft memory; no pixels or other
/// fields leave this accessor. `Err("ROSTER_UNKNOWN")` when a session precondition fails or when no
/// enemy hero is known. A hero held in two or more of the ten slots (either team) is `None` in
/// every slot that holds it (unknown beats wrong, owner 2026-12-11).
/// A consumer that needs all five heroes must check that every slot is `Some` itself.
pub(crate) fn enemy_roster_snapshot() -> Result<Vec<Option<String>>, &'static str> {
    let Some(draft) = DRAFT_BAR.get() else {
        return Err("ROSTER_UNKNOWN");
    };
    let memory = lock(&draft.memory);
    let snapshot = draft.gsi.read();
    enemy_roster_slots(
        EnemyRosterGate {
            gsi_epoch: snapshot.session_epoch,
            memory_epoch: memory.session_epoch(),
            live: snapshot.game_phase == Some(GamePhase::Live),
            in_match: snapshot.in_match,
            fresh: snapshot
                .age_ms
                .is_some_and(|age| age <= kohbor_gsi::FRESH_MAX_AGE_MS),
            team: snapshot.team.as_deref(),
        },
        &memory.roster().slots,
    )
}

/// Session preconditions of [`enemy_roster_slots`], read from the GSI snapshot and draft memory.
#[derive(Clone, Copy, Debug)]
pub(super) struct EnemyRosterGate<'a> {
    pub(super) gsi_epoch: Option<u64>,
    pub(super) memory_epoch: Option<u64>,
    pub(super) live: bool,
    pub(super) in_match: bool,
    pub(super) fresh: bool,
    pub(super) team: Option<&'a str>,
}

/// Pure core of [`enemy_roster_snapshot`]: the five enemy slots in roster order with `None` for
/// an unknown (or malformed) hero or a hero held in two or more of the ten slots; `Err` when a
/// precondition fails or no enemy is known.
pub(super) fn enemy_roster_slots(
    gate: EnemyRosterGate<'_>,
    slots: &[crate::draft_roster::SlotProfile],
) -> Result<Vec<Option<String>>, &'static str> {
    let epoch = gate.gsi_epoch.ok_or("ROSTER_UNKNOWN")?;
    if !gate.live || !gate.in_match || !gate.fresh || gate.memory_epoch != Some(epoch) {
        return Err("ROSTER_UNKNOWN");
    }
    let own_side = gate
        .team
        .and_then(crate::hero_stats::counters::Side::from_slot_team)
        .ok_or("ROSTER_UNKNOWN")?;
    let own_side_name = match own_side {
        crate::hero_stats::counters::Side::Radiant => "radiant",
        crate::hero_stats::counters::Side::Dire => "dire",
    };
    // A hero held in two or more of the ten slots (either team) is unknown in every slot that
    // holds it (owner 2026-12-11); the roster memory is unchanged.
    let heroes = crate::draft_roster::output_heroes(slots);
    let enemies: Vec<Option<String>> = slots
        .iter()
        .zip(&heroes)
        .filter(|(slot, _)| slot.side != own_side_name)
        .map(|(_, hero)| {
            hero.filter(|hero| hero.starts_with("npc_dota_hero_") && hero.len() <= 128)
                .map(str::to_owned)
        })
        .collect();
    let known: Vec<&String> = enemies.iter().flatten().collect();
    let unique = known.iter().collect::<std::collections::HashSet<_>>();
    if enemies.len() != 5 || known.is_empty() || unique.len() != known.len() {
        return Err("ROSTER_UNKNOWN");
    }
    Ok(enemies)
}
