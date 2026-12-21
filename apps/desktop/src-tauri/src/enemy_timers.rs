//! Match-local player-started enemy timers. Elapsed time is derived only from admitted GSI game time.

use crate::command_error::{CommandError, CommandResult};
use kohbor_gamedata::sha256;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tauri::Manager;

use crate::gamedata_store::CachedNumbers;

/// Every build that has a bundled cooldown table, sorted ascending. Must list exactly the builds that
/// `CooldownTable::for_build` accepts (a unit test enforces it).
const KNOWN_TABLE_BUILDS: [u32; 6] = [7014, 7016, 7021, 7022, 7024, 7041];

const COOLDOWN_TABLE_7014: &str =
    include_str!("../../src/assets/game-data/7.42/cooldowns-b7014.numbers.json");
const COOLDOWN_TABLE_7016: &str =
    include_str!("../../src/assets/game-data/7.42/cooldowns-b7016.numbers.json");
const COOLDOWN_TABLE_7021: &str =
    include_str!("../../src/assets/game-data/7.42/cooldowns-b7021.numbers.json");
const COOLDOWN_TABLE_7022: &str =
    include_str!("../../src/assets/game-data/7.42/cooldowns-b7022.numbers.json");
const COOLDOWN_TABLE_7024: &str =
    include_str!("../../src/assets/game-data/7.42/cooldowns-b7024.numbers.json");
const COOLDOWN_TABLE_7041: &str =
    include_str!("../../src/assets/game-data/7.42/cooldowns-b7041.numbers.json");

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cooldowns {
    pub(crate) ultimate: Option<[u32; 3]>,
    pub(crate) bkb: Option<u32>,
    pub(crate) ult_icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CooldownTable {
    pub(crate) build: u32,
    heroes: BTreeMap<String, Cooldowns>,
}

impl CooldownTable {
    /// The JSON of the table bundled in the app for exactly `build`.
    fn bundled_json(build: u32) -> Option<&'static str> {
        match build {
            7014 => Some(COOLDOWN_TABLE_7014),
            7016 => Some(COOLDOWN_TABLE_7016),
            7021 => Some(COOLDOWN_TABLE_7021),
            7022 => Some(COOLDOWN_TABLE_7022),
            7024 => Some(COOLDOWN_TABLE_7024),
            7041 => Some(COOLDOWN_TABLE_7041),
            _ => None,
        }
    }

    pub(crate) fn for_build(build: u32) -> Option<Self> {
        Self::parse(Self::bundled_json(build)?, build)
    }

    /// Table to use for an installed build. An exact table wins. Otherwise the newest table whose build is
    /// lower than the installed one is used and marked as an estimate. A build older than every table gets
    /// nothing: a newer table is never applied backwards.
    #[cfg(test)]
    pub(crate) fn resolve(installed_build: u32) -> Option<ResolvedTable> {
        Self::resolve_with(installed_build, None)
    }

    /// The choice of UI-007 and UPDATE-006, in this order: a verified table of the installed build
    /// that delivery fetched in this run (`Delivered`) or an earlier one (`Cached`); the table
    /// bundled for that build (`Bundled`); the newest older bundled table (`Estimated`). A delivered
    /// file that does not read as a cooldown table of that build is skipped, so the next source
    /// applies. A delivered file with the bytes of the bundled table is the bundled table: it keeps
    /// that label. A value a table does not give stays unknown in every case.
    pub(crate) fn resolve_with(
        installed_build: u32,
        delivered: Option<&CachedNumbers>,
    ) -> Option<ResolvedTable> {
        if let Some(item) = delivered {
            let table = std::str::from_utf8(&item.bytes)
                .ok()
                .and_then(|json| Self::parse(json, installed_build));
            if let Some(table) = table {
                let bundled = Self::bundled_json(installed_build)
                    .is_some_and(|json| sha256(json.as_bytes()) == item.sha256);
                let source = if bundled {
                    TableSource::Bundled
                } else if item.delivered {
                    TableSource::Delivered
                } else {
                    TableSource::Cached
                };
                return Some(ResolvedTable {
                    table,
                    table_build: installed_build,
                    exact: true,
                    source,
                });
            }
        }
        let (table_build, exact) = resolve_table_build(installed_build)?;
        Some(ResolvedTable {
            table: Self::for_build(table_build)?,
            table_build,
            exact,
            source: if exact {
                TableSource::Bundled
            } else {
                TableSource::Estimated
            },
        })
    }

    fn parse(json: &str, expected_build: u32) -> Option<Self> {
        let value: Value = serde_json::from_str(json).ok()?;
        if value["schema"].as_str()? != "kohbor.enemy-timer-cooldowns/1"
            || value["build"].as_u64()? != u64::from(expected_build)
        {
            return None;
        }
        let heroes = value["heroes"]
            .as_array()?
            .iter()
            .filter_map(|hero| {
                let id = hero["hero_id"].as_str()?.to_owned();
                let ultimate = (hero["ultimate"]["status"].as_str() == Some("known"))
                    .then(|| hero["ultimate"]["seconds_by_level"].as_array())
                    .flatten()
                    .and_then(|values| {
                        Some([
                            whole_seconds(values.first()?)?,
                            whole_seconds(values.get(1)?)?,
                            whole_seconds(values.get(2)?)?,
                        ])
                    });
                let known_number = |kind: &str| {
                    (hero[kind]["status"].as_str() == Some("known"))
                        .then(|| whole_seconds(&hero[kind]["seconds"]))
                        .flatten()
                };
                Some((
                    id,
                    Cooldowns {
                        ultimate,
                        bkb: known_number("bkb"),
                        ult_icon: hero["ultimate"]["ability_id"]
                            .as_str()
                            .filter(|id| {
                                (1..=64).contains(&id.len())
                                    && id.bytes().all(|b| {
                                        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'
                                    })
                            })
                            .map(str::to_owned),
                    },
                ))
            })
            .collect();
        Some(Self {
            build: expected_build,
            heroes,
        })
    }

    pub(crate) fn get(&self, hero_id: &str) -> Option<&Cooldowns> {
        self.heroes.get(hero_id)
    }
}

/// Where the cooldown table in use came from (UI-007, UPDATE-006).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableSource {
    /// A verified table of the installed build that delivery fetched in this run.
    Delivered,
    /// A verified table of the installed build that an earlier run fetched.
    Cached,
    /// The table bundled in the app for the installed build.
    Bundled,
    /// The newest older bundled table: the numbers are an estimate.
    Estimated,
}

impl TableSource {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Delivered => "delivered",
            Self::Cached => "cached",
            Self::Bundled => "bundled",
            Self::Estimated => "estimated",
        }
    }
}

/// A cooldown table chosen for the installed build. `exact` is false when it is an older build's table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedTable {
    pub(crate) table: CooldownTable,
    pub(crate) table_build: u32,
    pub(crate) exact: bool,
    pub(crate) source: TableSource,
}

/// Pure build choice behind `CooldownTable::resolve`: `(table_build, exact)`.
fn resolve_table_build(installed_build: u32) -> Option<(u32, bool)> {
    if KNOWN_TABLE_BUILDS.contains(&installed_build) {
        return Some((installed_build, true));
    }
    KNOWN_TABLE_BUILDS
        .iter()
        .copied()
        .filter(|build| *build < installed_build)
        .max()
        .map(|build| (build, false))
}

/// `(table_build, cooldowns_estimated)` as the strip view reports them.
fn table_label(resolved: Option<&ResolvedTable>) -> (Option<u32>, bool) {
    match resolved {
        Some(item) => (Some(item.table_build), !item.exact),
        None => (None, false),
    }
}

/// True once per distinct (installed, table) pair of an estimated table; exact tables never log.
fn should_log_fallback(
    last_logged: &mut Option<(u32, u32)>,
    installed_build: u32,
    table_build: u32,
    exact: bool,
) -> bool {
    if exact || *last_logged == Some((installed_build, table_build)) {
        return false;
    }
    *last_logged = Some((installed_build, table_build));
    true
}

/// Two timers per enemy (ult, BKB). There is no teleport timer.
pub(crate) const MAX_TIMERS: usize = 10;
pub(crate) const MAX_BACKDATE_S: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TimerKind {
    Ult,
    Bkb,
}

/// Where a timer start came from. Neither value is an observation of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TimerSource {
    Tap,
    UserReported,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TimerView {
    pub(crate) slot: u8,
    pub(crate) kind: TimerKind,
    pub(crate) duration_s: u32,
    pub(crate) remaining_s: u32,
    pub(crate) level: Option<u8>,
    pub(crate) state: &'static str,
    pub(crate) source: TimerSource,
}

#[derive(Clone, Debug)]
struct Timer {
    duration_s: u32,
    started_game_s: i64,
    level: Option<u8>,
    source: TimerSource,
}

/// Whole seconds from a JSON number. The generated tables write some values as floats ("80.0"), so an
/// integer-only read silently dropped them; a non-integral or negative value stays unknown.
fn whole_seconds(value: &serde_json::Value) -> Option<u32> {
    if let Some(n) = value.as_u64() {
        return u32::try_from(n).ok();
    }
    let f = value.as_f64()?;
    (f.is_finite() && f >= 0.0 && f.fract() == 0.0 && f <= f64::from(u32::MAX)).then_some(f as u32)
}

/// Ultimate level implied by a hero level: 6 and up L1, 12 and up L2, 18 and up L3 (below 6 stays L1).
pub(crate) fn ult_level_for_hero_level(hero_level: u8) -> u8 {
    match hero_level {
        18.. => 3,
        12..=17 => 2,
        _ => 1,
    }
}

/// Where the shown ultimate level came from. Only `Manual` and `Scoreboard` are observations;
/// `Default` is a guess (level 1) and must never be presented as measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LevelSource {
    Manual,
    Scoreboard,
    Default,
}

/// The timer state has no wall-clock input. `tick` is called only with an admitted live GSI clock.
#[derive(Default)]
pub(crate) struct EnemyTimerStore {
    epoch: Option<u64>,
    game_s: Option<i64>,
    rebase_next: bool,
    timers: BTreeMap<(u8, TimerKind), Timer>,
    ult_levels: BTreeMap<u8, u8>,
}

impl EnemyTimerStore {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn tick(
        &mut self,
        epoch: u64,
        live: bool,
        fresh: bool,
        paused: bool,
        game_s: Option<i64>,
    ) {
        if self.epoch != Some(epoch) {
            self.timers.clear();
            self.ult_levels.clear();
            self.epoch = Some(epoch);
            self.game_s = None;
            self.rebase_next = false;
        }
        if live && fresh && !paused {
            if let Some(clock) = game_s.filter(|clock| *clock >= 0) {
                if self.rebase_next {
                    if let Some(previous) = self.game_s {
                        let gap = clock.saturating_sub(previous).max(0);
                        for timer in self.timers.values_mut() {
                            timer.started_game_s = timer.started_game_s.saturating_add(gap);
                        }
                    }
                    self.game_s = Some(clock);
                    self.rebase_next = false;
                    return;
                }
                // A regressed clock is not allowed to make a timer finish early.
                if self.game_s.is_none_or(|previous| clock >= previous) {
                    self.game_s = Some(clock);
                }
            }
        } else {
            self.rebase_next = true;
        }
    }

    pub(crate) fn set_ult_level(&mut self, slot: u8, level: u8) -> Result<(), &'static str> {
        if slot >= 5 || !(1..=3).contains(&level) {
            return Err("INVALID_SLOT_OR_LEVEL");
        }
        self.ult_levels.insert(slot, level);
        Ok(())
    }

    /// Ultimate level and its source: the owner's manual choice first, then the last scoreboard hero
    /// level (a held floor, not the current level), else level 1 as an unmeasured default.
    pub(crate) fn ult_level(
        &self,
        slot: u8,
        scoreboard_hero_level: Option<u8>,
    ) -> (u8, LevelSource) {
        if let Some(level) = self.ult_levels.get(&slot) {
            return (*level, LevelSource::Manual);
        }
        match scoreboard_hero_level {
            Some(hero_level) => (
                ult_level_for_hero_level(hero_level).clamp(1, 3),
                LevelSource::Scoreboard,
            ),
            None => (1, LevelSource::Default),
        }
    }

    /// True while a timer for this key is still counting down (an expired one may be restarted).
    fn is_running(&self, slot: u8, kind: TimerKind) -> bool {
        let Some(now) = self.game_s else {
            return false;
        };
        self.timers.get(&(slot, kind)).is_some_and(|timer| {
            let elapsed = now.saturating_sub(timer.started_game_s).max(0) as u32;
            timer.duration_s > elapsed
        })
    }

    pub(crate) fn start(
        &mut self,
        slot: u8,
        kind: TimerKind,
        duration_s: Option<u32>,
        level: Option<u8>,
    ) -> Result<(), &'static str> {
        if slot >= 5 {
            return Err("INVALID_ENEMY_SLOT");
        }
        let now = self.game_s.ok_or("GAME_CLOCK_UNAVAILABLE")?;
        let duration = duration_s
            .filter(|value| *value > 0)
            .ok_or("COOLDOWN_UNKNOWN")?;
        let key = (slot, kind);
        // A running timer is never restarted by a click; the owner cancels it first.
        if self.is_running(slot, kind) {
            return Err("TIMER_RUNNING");
        }
        if !self.timers.contains_key(&key) && self.timers.len() >= MAX_TIMERS {
            return Err("TIMER_CAP_REACHED");
        }
        self.timers.insert(
            key,
            Timer {
                duration_s: duration,
                started_game_s: now,
                level,
                source: TimerSource::Tap,
            },
        );
        Ok(())
    }

    pub(crate) fn start_reported(
        &mut self,
        slot: u8,
        kind: TimerKind,
        duration_s: Option<u32>,
        level: Option<u8>,
        key_down_game_s: i64,
    ) -> Result<(), &'static str> {
        if slot >= 5 {
            return Err("INVALID_ENEMY_SLOT");
        }
        let now = self.game_s.ok_or("GAME_CLOCK_UNAVAILABLE")?;
        let duration = duration_s
            .filter(|value| *value > 0)
            .ok_or("COOLDOWN_UNKNOWN")?;
        let key = (slot, kind);
        // A running timer is never restarted by a report; the owner cancels it first.
        if self.is_running(slot, kind) {
            return Err("TIMER_RUNNING");
        }
        if !self.timers.contains_key(&key) && self.timers.len() >= MAX_TIMERS {
            return Err("TIMER_CAP_REACHED");
        }
        let lower = now.saturating_sub(MAX_BACKDATE_S).max(0);
        self.timers.insert(
            key,
            Timer {
                duration_s: duration,
                started_game_s: key_down_game_s.clamp(lower, now),
                level,
                source: TimerSource::UserReported,
            },
        );
        Ok(())
    }

    pub(crate) fn reset(&mut self, slot: u8, kind: TimerKind) -> Result<(), &'static str> {
        if slot >= 5 {
            return Err("INVALID_ENEMY_SLOT");
        }
        self.timers.remove(&(slot, kind));
        Ok(())
    }

    pub(crate) fn list(&self) -> Vec<TimerView> {
        let Some(now) = self.game_s else {
            return Vec::new();
        };
        self.timers
            .iter()
            .map(|(&(slot, kind), timer)| {
                let elapsed = now.saturating_sub(timer.started_game_s).max(0) as u32;
                let remaining = timer.duration_s.saturating_sub(elapsed);
                TimerView {
                    slot,
                    kind,
                    duration_s: timer.duration_s,
                    remaining_s: remaining,
                    level: timer.level,
                    state: if remaining == 0 {
                        "estimated_ready"
                    } else {
                        "running"
                    },
                    source: timer.source,
                }
            })
            .collect()
    }

    #[cfg(test)]
    fn count(&self) -> usize {
        self.timers.len()
    }
}

#[derive(Default)]
pub(crate) struct EnemyTimersHost {
    store: Mutex<EnemyTimerStore>,
    /// Last (installed build, table build) pair logged as a fallback; `view` runs every few hundred ms.
    last_fallback_logged: Mutex<Option<(u32, u32)>>,
    /// Last logged partial-roster state `(known, unknown_slots)`; same dedupe as above.
    last_partial_logged: Mutex<Option<(u8, u8)>>,
}

/// Rejection for a strip action on a column whose enemy hero is not known.
const SLOT_HERO_UNKNOWN: &str = "SLOT_HERO_UNKNOWN";

#[derive(Serialize)]
struct EnemySlotView {
    slot: u8,
    /// `None` (serialized as null) when this enemy slot's hero is not known yet.
    hero_id: Option<String>,
    ult: Option<u32>,
    bkb: Option<u32>,
    ult_icon: Option<String>,
    level: u8,
    level_source: LevelSource,
}

#[derive(Serialize)]
struct EnemyTimersView {
    visible: bool,
    reason: Option<&'static str>,
    build: Option<u32>,
    /// Build of the cooldown table in use (equals `build` when exact); `None` when no table applies.
    table_build: Option<u32>,
    /// True when the table is an older build's: the numbers are an estimate and must be labelled.
    cooldowns_estimated: bool,
    /// `delivered`, `cached`, `bundled` or `estimated` (UI-007); `None` when no table applies.
    table_source: Option<&'static str>,
    enemies: Vec<EnemySlotView>,
    /// Number of enemy slots with a known hero (0-5).
    enemies_known: u8,
    timers: Vec<TimerView>,
}

/// `(known, unknown_slots)` of a five-slot enemy roster; bit n of the mask is strip column n.
fn roster_known_mask(roster: &[Option<String>]) -> (u8, u8) {
    roster
        .iter()
        .take(5)
        .enumerate()
        .fold((0, 0), |(known, mask), (slot, hero)| match hero {
            Some(_) => (known + 1, mask),
            None => (known, mask | (1 << slot)),
        })
}

/// True once per distinct `(known, unknown_slots)` state; `view` runs every 250 ms.
fn should_log_partial(last_logged: &mut Option<(u8, u8)>, known: u8, unknown_slots: u8) -> bool {
    if *last_logged == Some((known, unknown_slots)) {
        return false;
    }
    *last_logged = Some((known, unknown_slots));
    true
}

/// Strip columns in roster order. An unknown slot keeps its column with no cooldowns, level 1
/// and the default level source; the cooldown table and the scoreboard level are read only for
/// known heroes.
fn enemy_slot_views(
    roster: Vec<Option<String>>,
    table: &CooldownTable,
    store: &EnemyTimerStore,
    scoreboard_level: impl Fn(&str) -> Option<u8>,
) -> Vec<EnemySlotView> {
    roster
        .into_iter()
        .take(5)
        .enumerate()
        .map(|(slot, hero_id)| {
            let slot = slot as u8;
            let Some(hero) = hero_id else {
                return EnemySlotView {
                    slot,
                    hero_id: None,
                    ult: None,
                    bkb: None,
                    ult_icon: None,
                    level: 1,
                    level_source: LevelSource::Default,
                };
            };
            let cooldowns = table.get(&hero);
            let (level, level_source) = store.ult_level(slot, scoreboard_level(&hero));
            EnemySlotView {
                slot,
                ult: cooldowns
                    .and_then(|item| item.ultimate.map(|levels| levels[level as usize - 1])),
                bkb: cooldowns.and_then(|item| item.bkb),
                ult_icon: cooldowns.and_then(|item| item.ult_icon.clone()),
                hero_id: Some(hero),
                level,
                level_source,
            }
        })
        .collect()
}

/// A strip action on a shown column whose hero is unknown is rejected before the store is touched.
/// When the strip is hidden (no columns), the store's own checks decide as before.
fn reject_unknown_slot(enemies: &[EnemySlotView], slot: u8) -> Result<(), &'static str> {
    match enemies.get(slot as usize) {
        Some(enemy) if enemy.hero_id.is_none() => Err(SLOT_HERO_UNKNOWN),
        _ => Ok(()),
    }
}

/// The cooldown and ultimate level a start on this column would use.
fn resolve_start(
    view_reason: Option<&'static str>,
    enemies: &[EnemySlotView],
    slot: u8,
    kind: TimerKind,
) -> Result<(Option<u32>, Option<u8>), String> {
    let enemy = enemies
        .get(slot as usize)
        .ok_or_else(|| view_reason.unwrap_or("ROSTER_UNKNOWN").to_owned())?;
    reject_unknown_slot(enemies, slot).map_err(str::to_owned)?;
    let duration = match kind {
        TimerKind::Ult => enemy.ult,
        TimerKind::Bkb => enemy.bkb,
    };
    let level = (kind == TimerKind::Ult).then_some(enemy.level);
    Ok((duration, level))
}

fn start_on_view(
    store: &mut EnemyTimerStore,
    view_reason: Option<&'static str>,
    enemies: &[EnemySlotView],
    slot: u8,
    kind: TimerKind,
    report: Option<i64>,
) -> Result<(), String> {
    let (duration, level) = resolve_start(view_reason, enemies, slot, kind)?;
    match report {
        None => store.start(slot, kind, duration, level),
        Some(key_down_game_s) => store.start_reported(slot, kind, duration, level, key_down_game_s),
    }
    .map_err(str::to_owned)
}

/// A spoken report: start the timer from the key-down second and return the duration it started
/// (the number the voice read-back says). The report is `TimerSource::UserReported`: an estimate
/// the user asked for, never an observation.
fn start_reported_on_view(
    store: &mut EnemyTimerStore,
    view_reason: Option<&'static str>,
    enemies: &[EnemySlotView],
    slot: u8,
    kind: TimerKind,
    key_down_game_s: i64,
) -> Result<u32, String> {
    let (duration, level) = resolve_start(view_reason, enemies, slot, kind)?;
    store
        .start_reported(slot, kind, duration, level, key_down_game_s)
        .map_err(str::to_owned)?;
    duration
        .filter(|value| *value > 0)
        .ok_or_else(|| "COOLDOWN_UNKNOWN".to_owned())
}

/// Reset one timer on a column whose hero is known.
fn reset_on_view(
    store: &mut EnemyTimerStore,
    enemies: &[EnemySlotView],
    slot: u8,
    kind: TimerKind,
) -> Result<(), String> {
    reject_unknown_slot(enemies, slot).map_err(str::to_owned)?;
    store.reset(slot, kind).map_err(str::to_owned)
}

impl EnemyTimersHost {
    fn view(&self, app: &tauri::AppHandle<tauri::Wry>) -> EnemyTimersView {
        let runtime = &app.state::<crate::AppState>().runtime;
        let intake = runtime.enemy_timer_clock();
        let mut store = crate::intake::lock(&self.store);
        if intake.match_ended {
            store.clear();
        }
        store.tick(
            intake.epoch.unwrap_or(0),
            intake.live,
            intake.fresh,
            intake.paused != Some(false),
            intake.game_s,
        );
        let build = crate::game_data::installed_game_build();
        let roster = crate::capture_host::enemy_roster_snapshot();
        let delivered = build.and_then(|build| {
            crate::gamedata_delivery::service(app).and_then(|service| service.cooldown_table(build))
        });
        let resolved =
            build.and_then(|build| CooldownTable::resolve_with(build, delivered.as_ref()));
        let reason = if !intake.live || !intake.fresh || intake.paused.is_none() {
            Some("LIVE_GSI_UNAVAILABLE")
        } else if intake.game_s.is_none() {
            Some("GAME_CLOCK_UNAVAILABLE")
        } else if crate::capture_host::scoreboard_panel_confirmed() {
            // The strip sits over the scoreboard; hide it while the scoreboard is open (as HG does).
            // Only a CONFIRMED scoreboard hides it: the cheap panel check alone also passes on
            // some normal play frames, which made the strip vanish without a scoreboard (live
            // log 2026-12-10). Confirmed = the opening's read accepted at least 5 portraits, or
            // the opening is unread and younger than 1.5 s (see `scoreboard_reader`).
            Some("SCOREBOARD_OPEN")
        } else if let Err(reason) = roster {
            Some(reason)
        } else if build.is_none() {
            Some("BUILD_UNAVAILABLE")
        } else if resolved.is_none() {
            Some("COOLDOWNS_UNAVAILABLE_FOR_BUILD")
        } else {
            None
        };
        let (table_build, cooldowns_estimated) = if reason.is_none() {
            table_label(resolved.as_ref())
        } else {
            (None, false)
        };
        let table_source = resolved
            .as_ref()
            .filter(|_| reason.is_none())
            .map(|item| item.source.code());
        if let (Some(installed), Some(table_build), true) =
            (build, table_build, cooldowns_estimated)
        {
            let mut last = crate::intake::lock(&self.last_fallback_logged);
            if should_log_fallback(&mut last, installed, table_build, false) {
                crate::log_info!(
                    "enemy_timers",
                    "cooldown_table_fallback",
                    "estimated cooldown table in use",
                    installed_build = installed,
                    table_build = table_build
                );
            }
        }
        if let Ok(slots) = roster.as_ref() {
            let (known, unknown_slots) = roster_known_mask(slots);
            let mut last = crate::intake::lock(&self.last_partial_logged);
            if should_log_partial(&mut last, known, unknown_slots) {
                crate::log_info!(
                    "enemy_timers",
                    "enemy_roster_partial",
                    "enemy roster state for the timer strip",
                    known = known,
                    unknown_slots = unknown_slots
                );
            }
        }
        let mut enemies = Vec::new();
        if let (None, Some(ResolvedTable { table, .. })) = (reason, resolved.as_ref()) {
            enemies = enemy_slot_views(
                roster.unwrap_or_default(),
                table,
                &store,
                crate::capture_host::scoreboard_level_for_hero,
            );
        }
        let enemies_known = enemies
            .iter()
            .filter(|enemy| enemy.hero_id.is_some())
            .count() as u8;
        EnemyTimersView {
            visible: reason.is_none(),
            reason,
            build,
            table_build,
            cooldowns_estimated,
            table_source,
            enemies,
            enemies_known,
            timers: store.list(),
        }
    }

    pub(crate) fn is_visible(&self, app: &tauri::AppHandle<tauri::Wry>) -> bool {
        self.view(app).visible
    }

    /// Why the strip is hidden right now, or `None` when it may show.
    pub(crate) fn hidden_reason(&self, app: &tauri::AppHandle<tauri::Wry>) -> Option<&'static str> {
        self.view(app).reason
    }

    fn start(
        &self,
        app: &tauri::AppHandle<tauri::Wry>,
        slot: u8,
        kind: TimerKind,
    ) -> Result<(), String> {
        let view = self.view(app);
        let mut store = crate::intake::lock(&self.store);
        start_on_view(&mut store, view.reason, &view.enemies, slot, kind, None)
    }

    /// A spoken report (voice): start from the key-down second and return the duration started.
    pub(crate) fn start_reported(
        &self,
        app: &tauri::AppHandle<tauri::Wry>,
        slot: u8,
        kind: TimerKind,
        key_down_game_s: i64,
    ) -> Result<u32, String> {
        let view = self.view(app);
        let mut store = crate::intake::lock(&self.store);
        start_reported_on_view(
            &mut store,
            view.reason,
            &view.enemies,
            slot,
            kind,
            key_down_game_s,
        )
    }
    pub(crate) fn reset(
        &self,
        app: &tauri::AppHandle<tauri::Wry>,
        slot: u8,
        kind: TimerKind,
    ) -> Result<(), String> {
        let view = self.view(app);
        let mut store = crate::intake::lock(&self.store);
        reset_on_view(&mut store, &view.enemies, slot, kind)
    }
    fn set_level(
        &self,
        app: &tauri::AppHandle<tauri::Wry>,
        slot: u8,
        level: u8,
    ) -> Result<(), String> {
        reject_unknown_slot(&self.view(app).enemies, slot).map_err(str::to_owned)?;
        crate::intake::lock(&self.store)
            .set_ult_level(slot, level)
            .map_err(str::to_owned)
    }
}

/// What the spoken commands read and change: the strip's roster, the reported start and reset
/// on this host, and the admitted game clock. Built once at setup; the timer state itself is
/// looked up on each call because it is managed after the voice host starts.
pub(crate) fn voice_bridge(
    app: tauri::AppHandle<tauri::Wry>,
    runtime: std::sync::Arc<crate::intake::Runtime>,
) -> crate::voice::intent_wire::TimerBridge {
    use crate::voice::intent_wire::{timer_kind, TimerBridge};
    let start_app = app.clone();
    let remaining_app = app.clone();
    TimerBridge {
        roster: std::sync::Arc::new(crate::capture_host::enemy_roster_snapshot),
        start: std::sync::Arc::new(move |slot, kind, key_down_game_s| {
            let state = start_app
                .try_state::<crate::AppState>()
                .ok_or_else(|| "TIMER_STATE_UNAVAILABLE".to_owned())?;
            state
                .enemy_timers
                .start_reported(&start_app, slot, timer_kind(kind), key_down_game_s)
        }),
        reset: std::sync::Arc::new(move |slot, kind| {
            let state = app
                .try_state::<crate::AppState>()
                .ok_or_else(|| "TIMER_STATE_UNAVAILABLE".to_owned())?;
            state.enemy_timers.reset(&app, slot, timer_kind(kind))
        }),
        game_s: std::sync::Arc::new(move || runtime.enemy_timer_clock().game_s),
        remaining: std::sync::Arc::new(move |slot, kind| {
            let state = remaining_app.try_state::<crate::AppState>()?;
            let view = state.enemy_timers.view(&remaining_app);
            running_remaining_s(&view.timers, slot, timer_kind(kind))
        }),
    }
}

/// Seconds left on the running timer of this slot and kind in a strip view. `None` when there is
/// no such timer or it has already run out: a spoken reply then names no number.
fn running_remaining_s(timers: &[TimerView], slot: u8, kind: TimerKind) -> Option<u32> {
    timers
        .iter()
        .find(|timer| timer.slot == slot && timer.kind == kind && timer.state == "running")
        .map(|timer| timer.remaining_s)
}

fn timers_window_only(webview: &tauri::Webview) -> Result<(), String> {
    if timers_window_allowed(webview.label()) {
        Ok(())
    } else {
        Err("WINDOW_NOT_ALLOWED".to_owned())
    }
}

/// Strip layout in physical pixels, mirrored by `.enemy-timers-strip` in styles.css: five 62 px columns,
/// each a 2x2 grid of 29x27 cells with a 2 px gap, 2 px above the first row. Ult is top-left, BKB top-right;
/// the bottom row is empty and passes the mouse to the game.
const STRIP_COLUMN_W: i32 = 62;
const STRIP_CELL_W: i32 = 29;
const STRIP_CELL_H: i32 = 27;
const STRIP_GAP: i32 = 2;
const STRIP_PAD_TOP: i32 = 2;
const STRIP_PAD_LEFT: i32 = 1;

/// Button rectangles (left, top, right, bottom) in window pixels, for the window region that lets every
/// other pixel of the strip window pass mouse input to the game without toggling window styles.
pub(crate) fn strip_cell_rects() -> Vec<(i32, i32, i32, i32)> {
    let mut rects = Vec::with_capacity(10);
    for column in 0..5 {
        for (col, row) in [(0, 0), (1, 0)] {
            let left = column * STRIP_COLUMN_W + STRIP_PAD_LEFT + col * (STRIP_CELL_W + STRIP_GAP);
            let top = STRIP_PAD_TOP + row * (STRIP_CELL_H + STRIP_GAP);
            rects.push((left, top, left + STRIP_CELL_W, top + STRIP_CELL_H));
        }
    }
    rects
}

fn timers_window_allowed(label: &str) -> bool {
    label == "timers"
}

#[tauri::command]
pub(crate) fn enemy_timers_list(
    webview: tauri::Webview,
    app: tauri::AppHandle<tauri::Wry>,
) -> CommandResult<serde_json::Value> {
    timers_window_only(&webview)?;
    serde_json::to_value(app.state::<crate::AppState>().enemy_timers.view(&app))
        .map_err(|_| CommandError::from("TIMER_STATE_UNAVAILABLE"))
}
#[tauri::command]
pub(crate) fn enemy_timers_start(
    webview: tauri::Webview,
    app: tauri::AppHandle<tauri::Wry>,
    slot: u8,
    kind: TimerKind,
) -> CommandResult<()> {
    timers_window_only(&webview)?;
    Ok(app
        .state::<crate::AppState>()
        .enemy_timers
        .start(&app, slot, kind)?)
}
#[tauri::command]
pub(crate) fn enemy_timers_reset(
    webview: tauri::Webview,
    app: tauri::AppHandle<tauri::Wry>,
    slot: u8,
    kind: TimerKind,
) -> CommandResult<()> {
    timers_window_only(&webview)?;
    Ok(app
        .state::<crate::AppState>()
        .enemy_timers
        .reset(&app, slot, kind)?)
}
#[tauri::command]
pub(crate) fn enemy_timers_set_level(
    webview: tauri::Webview,
    app: tauri::AppHandle<tauri::Wry>,
    slot: u8,
    level: u8,
) -> CommandResult<()> {
    timers_window_only(&webview)?;
    Ok(app
        .state::<crate::AppState>()
        .enemy_timers
        .set_level(&app, slot, level)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Evidence class: synthetic parsing of float-written whole seconds (review finding: TP 80.0 was dropped).
    #[test]
    fn whole_seconds_accepts_integers_and_integral_floats_only() {
        use serde_json::json;
        assert_eq!(whole_seconds(&json!(95)), Some(95));
        assert_eq!(whole_seconds(&json!(80.0)), Some(80));
        assert_eq!(whole_seconds(&json!(92.5)), None);
        assert_eq!(whole_seconds(&json!(-3.0)), None);
        assert_eq!(whole_seconds(&json!("80")), None);
    }

    /// Evidence class: source table 7016 float parsing guard. The table writes some whole seconds as
    /// floats (80.0); the data reader must keep them. TP is read here as table data only; the strip has no TP.
    #[test]
    fn b7016_table_float_seconds_parse_for_every_hero() {
        let value: Value = serde_json::from_str(COOLDOWN_TABLE_7016).expect("json");
        let heroes = value["heroes"].as_array().expect("heroes");
        assert!(!heroes.is_empty());
        assert!(
            heroes
                .iter()
                .filter(|hero| hero["tp"]["status"].as_str() == Some("known"))
                .all(|hero| whole_seconds(&hero["tp"]["seconds"]) == Some(80)),
            "tp seconds must parse for all heroes"
        );
        let table = CooldownTable::for_build(7016).expect("table 7016");
        assert!(table.heroes.values().any(|c| c.bkb.is_some()));
    }

    /// Evidence class: synthetic level mapping (owner rule: hero level 12 means ult L2).
    #[test]
    fn hero_level_maps_to_ult_level() {
        assert_eq!(ult_level_for_hero_level(1), 1);
        assert_eq!(ult_level_for_hero_level(6), 1);
        assert_eq!(ult_level_for_hero_level(11), 1);
        assert_eq!(ult_level_for_hero_level(12), 2);
        assert_eq!(ult_level_for_hero_level(17), 2);
        assert_eq!(ult_level_for_hero_level(18), 3);
        assert_eq!(ult_level_for_hero_level(30), 3);
    }

    /// Evidence class: source-level geometry predicate.
    #[test]
    fn only_the_two_buttons_per_enemy_take_the_mouse() {
        let rects = strip_cell_rects();
        assert_eq!(rects.len(), 10);
        assert_eq!(rects[0], (1, 2, 30, 29));
        assert_eq!(rects[1], (32, 2, 61, 29));
        assert_eq!(rects[2].0, 62 + 1, "second column starts 62 px later");
        assert!(rects.iter().all(|r| r.1 == 2), "the bottom row stays empty");
        assert!(
            rects.iter().all(|r| r.2 <= 310 && r.3 <= 59),
            "inside the 310x59 window"
        );
    }

    /// Evidence class: source-level command admission predicate.
    #[test]
    fn timer_commands_accept_only_the_timers_window() {
        assert!(timers_window_allowed("timers"));
        for label in ["control", "overlay", "hud", "draft", "orb", "unknown"] {
            assert!(!timers_window_allowed(label));
        }
    }

    fn ready() -> EnemyTimerStore {
        let mut store = EnemyTimerStore::default();
        store.tick(1, true, true, false, Some(100));
        store
    }

    /// Evidence class: synthetic store/game-clock trace.
    #[test]
    fn start_counts_down_only_when_admitted_game_clock_advances() {
        let mut store = ready();
        store.start(0, TimerKind::Bkb, Some(20), None).unwrap();
        assert_eq!(store.list()[0].remaining_s, 20);
        store.tick(1, true, true, false, Some(111));
        assert_eq!(store.list()[0].remaining_s, 9);
    }

    /// Evidence class: synthetic pause/stale/recovery clock trace.
    #[test]
    fn pause_and_stale_updates_freeze_and_cannot_become_ready_from_wall_time() {
        let mut store = ready();
        store.start(0, TimerKind::Bkb, Some(10), None).unwrap();
        store.tick(1, true, true, true, Some(200));
        assert_eq!(store.list()[0].remaining_s, 10);
        store.tick(1, true, false, false, Some(200));
        assert_eq!(store.list()[0].remaining_s, 10);
        store.tick(1, true, true, false, Some(205));
        assert_eq!(store.list()[0].remaining_s, 10);
        store.tick(1, true, true, false, Some(206));
        assert_eq!(store.list()[0].remaining_s, 9);
    }

    /// Evidence class: synthetic session-epoch transition.
    #[test]
    fn new_epoch_clears_all_match_state() {
        let mut store = ready();
        store.set_ult_level(0, 3).unwrap();
        store.start(0, TimerKind::Ult, Some(100), Some(3)).unwrap();
        store.tick(2, true, true, false, Some(0));
        assert!(store.list().is_empty());
        assert_eq!(store.ult_level(0, None), (1, LevelSource::Default));
    }

    /// Evidence class: synthetic match-end reset.
    #[test]
    fn explicit_match_end_clear_drops_timers_and_level_overrides() {
        let mut store = ready();
        store.set_ult_level(0, 3).unwrap();
        store.start(0, TimerKind::Ult, Some(100), Some(3)).unwrap();
        store.clear();
        assert!(store.list().is_empty());
        assert_eq!(store.ult_level(0, None), (1, LevelSource::Default));
    }

    /// Evidence class: synthetic store capacity and unknown cooldown behavior.
    #[test]
    fn limits_keys_to_ten_and_refuses_unknown_cooldowns() {
        let mut store = ready();
        assert_eq!(
            store.start(0, TimerKind::Ult, None, Some(1)),
            Err("COOLDOWN_UNKNOWN")
        );
        for slot in 0..5 {
            for kind in [TimerKind::Ult, TimerKind::Bkb] {
                store.start(slot, kind, Some(30), None).unwrap();
            }
        }
        assert_eq!(store.count(), MAX_TIMERS);
        // Every timer is running, so a second start is refused and nothing grows.
        assert_eq!(
            store.start(0, TimerKind::Ult, Some(30), None),
            Err("TIMER_RUNNING")
        );
        assert_eq!(store.count(), MAX_TIMERS);
    }

    /// Evidence class: synthetic per-slot level override.
    #[test]
    fn explicit_ult_level_override_is_per_slot_and_persists_until_epoch_change() {
        let mut store = ready();
        assert_eq!(store.ult_level(0, Some(12)), (2, LevelSource::Scoreboard));
        store.set_ult_level(0, 3).unwrap();
        store.tick(1, true, true, false, Some(101));
        assert_eq!(store.ult_level(0, Some(1)), (3, LevelSource::Manual));
        assert_eq!(store.ult_level(1, None), (1, LevelSource::Default));
    }

    /// Evidence class: synthetic click-safety rule (running timers are not restarted; expired ones are).
    #[test]
    fn running_timer_cannot_be_restarted_but_can_be_reset_or_rerun_after_expiry() {
        let mut store = ready();
        store.start(0, TimerKind::Ult, Some(10), Some(1)).unwrap();
        store.tick(1, true, true, false, Some(105));
        assert_eq!(
            store.start(0, TimerKind::Ult, Some(10), Some(1)),
            Err("TIMER_RUNNING")
        );
        assert_eq!(store.list()[0].remaining_s, 5);
        store.reset(0, TimerKind::Ult).unwrap();
        assert!(store.list().is_empty());
        store.start(0, TimerKind::Ult, Some(10), Some(1)).unwrap();
        store.tick(1, true, true, false, Some(120));
        assert_eq!(store.list()[0].state, "estimated_ready");
        assert_eq!(store.start(0, TimerKind::Ult, Some(10), Some(1)), Ok(()));
    }

    /// Evidence class: bundled source table for exact build 7014.
    #[test]
    fn source_cooldown_table_is_exactly_keyed_by_build_and_unknowns_stay_unknown() {
        let table = CooldownTable::for_build(7014).expect("committed 7014 table");
        assert_eq!(table.build, 7014);
        assert_eq!(CooldownTable::for_build(7015), None);
        let later = CooldownTable::for_build(7016).expect("committed 7016 table");
        assert_eq!(later.build, 7016);
        assert_eq!(
            later.get("npc_dota_hero_abaddon"),
            table.get("npc_dota_hero_abaddon")
        );
        let abaddon = table.get("npc_dota_hero_abaddon").unwrap();
        assert_eq!(abaddon.ultimate, Some([85, 75, 65]));
        assert_eq!(abaddon.bkb, Some(95));
        let unknown = table.get("npc_dota_hero_drow_ranger").unwrap();
        assert_eq!(unknown.ultimate, None);
    }

    /// Evidence class: bundled source table for exact build 7021 (tools/gamedata run
    /// a934df3a-6f56-4c94-908f-b4b84d01a529). 130 heroes incl. Bex & Bogg; TP floats parse.
    #[test]
    fn b7021_table_is_keyed_by_build_and_has_bex() {
        let value: Value = serde_json::from_str(COOLDOWN_TABLE_7021).expect("json");
        let heroes = value["heroes"].as_array().expect("heroes");
        assert_eq!(heroes.len(), 130);
        assert!(heroes
            .iter()
            .filter(|hero| hero["tp"]["status"].as_str() == Some("known"))
            .all(|hero| whole_seconds(&hero["tp"]["seconds"]) == Some(80)));
        assert_eq!(CooldownTable::for_build(7020), None);
        let table = CooldownTable::for_build(7021).expect("committed 7021 table");
        assert_eq!(table.build, 7021);
        assert_eq!(table.heroes.len(), 130);
        let bex = table.get("npc_dota_hero_bex").expect("Bex row");
        assert_eq!(bex.ultimate, Some([110, 100, 90]));
        assert_eq!(bex.ult_icon.as_deref(), Some("bex_howling_mass"));
        assert_eq!(bex.bkb, Some(95));
        // Ogre Magi's ultimate is the passive Multicast (no cooldown): it stays unknown.
        assert_eq!(table.get("npc_dota_hero_ogre_magi").unwrap().ultimate, None);
        assert!(CooldownTable::parse(COOLDOWN_TABLE_7021, 7016).is_none());
    }

    /// Evidence class: bundled source table for exact build 7022 (tools/gamedata run
    /// d02eec10-c9f4-472d-b070-f8f6b7db1c98). 130 heroes incl. Bex & Bogg; identical to 7021.
    #[test]
    fn b7022_table_is_keyed_by_build_and_has_bex() {
        let value: Value = serde_json::from_str(COOLDOWN_TABLE_7022).expect("json");
        let heroes = value["heroes"].as_array().expect("heroes");
        assert_eq!(heroes.len(), 130);
        assert!(heroes
            .iter()
            .filter(|hero| hero["tp"]["status"].as_str() == Some("known"))
            .all(|hero| whole_seconds(&hero["tp"]["seconds"]) == Some(80)));
        assert_eq!(CooldownTable::for_build(7023), None);
        let table = CooldownTable::for_build(7022).expect("committed 7022 table");
        assert_eq!(table.build, 7022);
        assert_eq!(table.heroes.len(), 130);
        let bex = table.get("npc_dota_hero_bex").expect("Bex row");
        assert_eq!(bex.ultimate, Some([110, 100, 90]));
        assert_eq!(bex.ult_icon.as_deref(), Some("bex_howling_mass"));
        assert_eq!(bex.bkb, Some(95));
        assert_eq!(table.get("npc_dota_hero_ogre_magi").unwrap().ultimate, None);
        assert!(CooldownTable::parse(COOLDOWN_TABLE_7022, 7021).is_none());
    }

    /// Evidence class: bundled source table for exact build 7024 (tools/gamedata run
    /// e2704155-3af5-433c-825a-5cf5e9947ac2). Extracted from the installed 7024; every value the app
    /// uses is identical to 7022 (report 2026-12-11-cooldowns-diff-b7022-b7024).
    #[test]
    fn b7024_table_is_keyed_by_build_and_matches_7022_values() {
        let table = CooldownTable::for_build(7024).expect("committed 7024 table");
        assert_eq!(table.build, 7024);
        let old = CooldownTable::for_build(7022).expect("7022 table");
        assert_eq!(table.heroes, old.heroes);
        assert!(CooldownTable::parse(COOLDOWN_TABLE_7024, 7022).is_none());
    }

    /// Evidence class: bundled source table for exact build 7041 (tools/gamedata run
    /// 9c5affec-c384-4baa-b055-e11214b1f9da). Extracted from the installed 7041; the table diff against
    /// 7024 reports no changed ultimate, BKB or TP value, so the app-visible rows equal 7024.
    #[test]
    fn b7041_table_is_keyed_by_build_and_matches_7024_values() {
        let table = CooldownTable::for_build(7041).expect("committed 7041 table");
        assert_eq!(table.build, 7041);
        let old = CooldownTable::for_build(7024).expect("7024 table");
        assert_eq!(table.heroes, old.heroes);
        assert!(CooldownTable::parse(COOLDOWN_TABLE_7041, 7024).is_none());
    }

    /// Evidence class: source-level consistency of the known-build list with `for_build`.
    #[test]
    fn known_table_builds_are_sorted_and_all_resolve_exactly() {
        assert!(KNOWN_TABLE_BUILDS.windows(2).all(|pair| pair[0] < pair[1]));
        for build in KNOWN_TABLE_BUILDS {
            assert!(CooldownTable::for_build(build).is_some(), "{build}");
            let resolved = CooldownTable::resolve(build).expect("exact");
            assert!(resolved.exact);
            assert_eq!(resolved.table_build, build);
            assert_eq!(resolved.table.build, build);
        }
        // Nothing outside the list may be accepted by for_build either.
        for build in 7000..7100 {
            assert_eq!(
                CooldownTable::for_build(build).is_some(),
                KNOWN_TABLE_BUILDS.contains(&build),
                "{build}"
            );
        }
    }

    /// Evidence class: synthetic resolver rule (exact, newer than all, between tables, older than all).
    #[test]
    fn resolver_prefers_exact_then_nearest_older_and_never_goes_up() {
        let pick = |build| CooldownTable::resolve(build).map(|r| (r.table_build, r.exact));
        assert_eq!(pick(7016), Some((7016, true)));
        assert_eq!(pick(7023), Some((7022, false)), "between 7022 and 7024");
        assert_eq!(pick(9999), Some((7041, false)));
        assert_eq!(pick(7025), Some((7024, false)));
        assert_eq!(pick(7041), Some((7041, true)));
        assert_eq!(pick(7020), Some((7016, false)), "between 7016 and 7021");
        assert_eq!(pick(7015), Some((7014, false)));
        assert_eq!(pick(7013), None, "older than every table");
        assert_eq!(pick(0), None);
        assert_eq!(resolve_table_build(7020), Some((7016, false)));
    }

    /// Evidence class: synthetic view-model flag.
    #[test]
    fn view_flags_mark_only_estimated_tables() {
        assert_eq!(table_label(None), (None, false));
        let exact = CooldownTable::resolve(7022);
        assert_eq!(table_label(exact.as_ref()), (Some(7022), false));
        let estimated = CooldownTable::resolve(7023);
        assert_eq!(table_label(estimated.as_ref()), (Some(7022), true));
    }

    /// Evidence class: synthetic log dedupe rule.
    #[test]
    fn fallback_is_logged_once_per_distinct_pair_and_never_for_exact() {
        let mut last = None;
        assert!(!should_log_fallback(&mut last, 7022, 7022, true));
        assert_eq!(last, None);
        assert!(should_log_fallback(&mut last, 7023, 7022, false));
        assert!(!should_log_fallback(&mut last, 7023, 7022, false));
        assert!(should_log_fallback(&mut last, 7024, 7022, false));
        assert!(should_log_fallback(&mut last, 7023, 7022, false));
    }

    /// Evidence class: synthetic hero missing from an older table keeps its cooldown unknown.
    #[test]
    fn hero_missing_from_the_fallback_table_has_no_cooldowns() {
        let resolved = CooldownTable::resolve(7020).expect("fallback to 7016");
        assert!(resolved.table.get("npc_dota_hero_bex").is_none());
        assert!(resolved.table.get("npc_dota_hero_abaddon").is_some());
    }

    /// Evidence class: synthetic malformed build association.
    #[test]
    fn rejects_a_cooldown_document_for_a_different_build() {
        assert!(CooldownTable::parse(COOLDOWN_TABLE_7014, 7015).is_none());
    }

    /// Evidence class: synthetic. An unknown enemy keeps its column with no cooldowns, level 1
    /// from the default source, and its scoreboard level is never looked up.
    #[test]
    fn unknown_enemy_slot_has_no_cooldowns_and_keeps_its_column() {
        let table = CooldownTable::for_build(7022).expect("committed 7022 table");
        let mut store = EnemyTimerStore::default();
        store.set_ult_level(2, 3).unwrap();
        let looked_up = std::cell::RefCell::new(Vec::new());
        let roster = vec![
            Some("npc_dota_hero_axe".to_owned()),
            Some("npc_dota_hero_bane".to_owned()),
            None,
            Some("npc_dota_hero_dazzle".to_owned()),
            Some("npc_dota_hero_enigma".to_owned()),
        ];
        let views = enemy_slot_views(roster, &table, &store, |hero| {
            looked_up.borrow_mut().push(hero.to_owned());
            None
        });
        assert_eq!(views.len(), 5);
        assert_eq!(
            views.iter().map(|view| view.slot).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4]
        );
        let unknown = &views[2];
        assert_eq!(unknown.hero_id, None);
        assert_eq!(
            (unknown.ult, unknown.bkb, unknown.ult_icon.as_deref()),
            (None, None, None)
        );
        assert_eq!(unknown.level, 1);
        assert_eq!(unknown.level_source, LevelSource::Default);
        assert!(views[0].ult.is_some() && views[0].bkb.is_some());
        assert_eq!(views[0].hero_id.as_deref(), Some("npc_dota_hero_axe"));
        assert_eq!(looked_up.borrow().len(), 4);
        assert!(!looked_up.borrow().iter().any(|hero| hero.is_empty()));
        let json = serde_json::to_value(unknown).unwrap();
        assert!(json["hero_id"].is_null());
        assert_eq!(
            roster_known_mask(&[None, Some(String::new()), None, None, None]),
            (1, 0b11101)
        );
    }

    /// Evidence class: synthetic. Start, level and reset on an unknown column are rejected
    /// before the store is touched; known columns and a hidden strip behave as before.
    #[test]
    fn unknown_enemy_slot_rejects_every_action_without_touching_the_store() {
        let table = CooldownTable::for_build(7022).expect("committed 7022 table");
        let store = EnemyTimerStore::default();
        let roster = vec![Some("npc_dota_hero_axe".to_owned()), None, None, None, None];
        let views = enemy_slot_views(roster, &table, &store, |_| None);
        assert_eq!(reject_unknown_slot(&views, 1), Err(SLOT_HERO_UNKNOWN));
        assert_eq!(reject_unknown_slot(&views, 4), Err(SLOT_HERO_UNKNOWN));
        assert_eq!(reject_unknown_slot(&views, 0), Ok(()));
        assert_eq!(reject_unknown_slot(&[], 1), Ok(()));
        assert_eq!(store.count(), 0);
        assert_eq!(store.ult_level(1, None), (1, LevelSource::Default));
    }

    /// Evidence class: synthetic. The partial-roster line is logged once per distinct state.
    #[test]
    fn partial_roster_log_dedupes_on_known_and_mask() {
        let mut last = None;
        assert!(should_log_partial(&mut last, 4, 0b00100));
        assert!(!should_log_partial(&mut last, 4, 0b00100));
        assert!(should_log_partial(&mut last, 4, 0b01000));
        assert!(should_log_partial(&mut last, 5, 0));
        assert!(!should_log_partial(&mut last, 5, 0));
    }

    fn reported_slot(
        slot: u8,
        hero_id: Option<&str>,
        ult: Option<u32>,
        bkb: Option<u32>,
        level: u8,
    ) -> EnemySlotView {
        EnemySlotView {
            slot,
            hero_id: hero_id.map(str::to_owned),
            ult,
            bkb,
            ult_icon: None,
            level,
            level_source: LevelSource::Scoreboard,
        }
    }

    fn assert_timer_view_has_source_and_no_observation(view: &TimerView, source: TimerSource) {
        assert_eq!(
            view.source, source,
            "timer source must be retained in the view"
        );
        assert!(
            matches!(view.state, "running" | "estimated_ready"),
            "timer state must remain estimated: {}",
            view.state
        );
        let serialized = serde_json::to_string(view).expect("timer view serializes");
        assert!(
            !serialized.contains("observed"),
            "a timer view must never serialize as an observation: {serialized}"
        );
    }

    /// Evidence class: synthetic timer rows; the spoken "already tracking" reply reads this.
    #[test]
    fn remaining_seconds_are_reported_only_for_a_running_timer_of_that_slot_and_kind() {
        let row = |slot, kind, remaining_s, state| TimerView {
            slot,
            kind,
            duration_s: 95,
            remaining_s,
            level: None,
            state,
            source: TimerSource::UserReported,
        };
        let timers = vec![
            row(1, TimerKind::Bkb, 42, "running"),
            row(1, TimerKind::Ult, 0, "estimated_ready"),
            row(3, TimerKind::Ult, 17, "running"),
        ];
        assert_eq!(running_remaining_s(&timers, 1, TimerKind::Bkb), Some(42));
        assert_eq!(running_remaining_s(&timers, 3, TimerKind::Ult), Some(17));
        assert_eq!(
            running_remaining_s(&timers, 1, TimerKind::Ult),
            None,
            "a timer that already ran out names no number"
        );
        assert_eq!(running_remaining_s(&timers, 3, TimerKind::Bkb), None);
        assert_eq!(running_remaining_s(&timers, 2, TimerKind::Bkb), None);
        assert_eq!(running_remaining_s(&[], 1, TimerKind::Bkb), None);
    }

    /// Evidence class: synthetic store/game-clock trace for a key-down report.
    #[test]
    fn reported_start_uses_key_down_game_clock_and_counts_down_from_it() {
        let mut store = ready();
        assert_eq!(
            store.start_reported(0, TimerKind::Ult, Some(95), Some(2), 100),
            Ok(()),
            "a valid reported cooldown should start"
        );
        let timer = store
            .list()
            .into_iter()
            .next()
            .expect("reported timer is listed");
        assert_eq!(timer.source, TimerSource::UserReported);
        assert_eq!(timer.state, "running");
        assert_eq!(timer.remaining_s, 95);
        store.tick(1, true, true, false, Some(120));
        assert_eq!(store.list()[0].remaining_s, 75);
    }

    /// Evidence class: synthetic clamping of an admitted key-down game-clock second.
    #[test]
    fn reported_start_clamps_future_and_old_key_down_times() {
        let mut store = ready();
        let cases = [(0, 98, 93), (1, 140, 95), (2, 10, 65)];
        for (slot, key_down, remaining) in cases {
            assert_eq!(
                store.start_reported(slot, TimerKind::Bkb, Some(95), None, key_down),
                Ok(()),
                "reported start should admit key-down time {key_down}"
            );
            let timer = store
                .list()
                .into_iter()
                .find(|timer| timer.slot == slot)
                .expect("reported timer for test slot");
            assert_eq!(timer.remaining_s, remaining, "key-down time {key_down}");
            assert_eq!(timer.source, TimerSource::UserReported);
        }

        let mut low_clock = EnemyTimerStore::default();
        low_clock.tick(1, true, true, false, Some(10));
        assert_eq!(
            low_clock.start_reported(3, TimerKind::Ult, Some(95), Some(1), -2),
            Ok(()),
            "negative key-down time should clamp at game clock zero"
        );
        assert_eq!(low_clock.list()[0].remaining_s, 85);
        assert_eq!(MAX_BACKDATE_S, 30);
    }

    /// Evidence class: synthetic guard ordering; invalid slots precede clock/cooldown checks.
    #[test]
    fn reported_start_rejects_invalid_slot_without_mutating_store() {
        let mut store = EnemyTimerStore::default();
        assert_eq!(
            store.start_reported(5, TimerKind::Bkb, None, None, 100),
            Err("INVALID_ENEMY_SLOT"),
            "invalid enemy slot must be the first store guard, ahead of cooldown and clock checks"
        );
        assert_eq!(store.count(), 0);
    }

    /// Evidence class: synthetic guard ordering for an unavailable admitted clock.
    #[test]
    fn reported_start_requires_an_admitted_game_clock() {
        let mut store = EnemyTimerStore::default();
        assert_eq!(
            store.start_reported(0, TimerKind::Bkb, None, None, 100),
            Err("GAME_CLOCK_UNAVAILABLE"),
            "clock availability must be checked before cooldown availability"
        );
        assert_eq!(store.count(), 0);
    }

    /// Evidence class: synthetic cooldown validation for both absent and zero values.
    #[test]
    fn reported_start_rejects_unknown_or_zero_cooldown_without_mutation() {
        let mut store = ready();
        for duration in [None, Some(0)] {
            assert_eq!(
                store.start_reported(0, TimerKind::Bkb, duration, None, 100),
                Err("COOLDOWN_UNKNOWN"),
                "reported cooldown {duration:?} must stay unknown"
            );
            assert_eq!(store.count(), 0);
        }
    }

    /// Evidence class: synthetic same-key running guard shared by tap and reported starts.
    #[test]
    fn a_running_tap_timer_blocks_a_reported_start() {
        let mut store = ready();
        store
            .start(0, TimerKind::Bkb, Some(95), None)
            .expect("tap timer starts before report guard is checked");
        assert_eq!(
            store.start_reported(0, TimerKind::Bkb, Some(95), None, 100),
            Err("TIMER_RUNNING"),
            "reported start must not replace a running tap timer"
        );
        assert_eq!(store.count(), 1);
    }

    /// Evidence class: synthetic same-source running guard for repeated reports.
    #[test]
    fn a_second_reported_start_is_rejected_while_the_first_is_running() {
        let mut store = ready();
        assert_eq!(
            store.start_reported(0, TimerKind::Ult, Some(95), Some(2), 100),
            Ok(()),
            "first reported timer starts"
        );
        assert_eq!(
            store.start_reported(0, TimerKind::Ult, Some(95), Some(2), 100),
            Err("TIMER_RUNNING"),
            "a running reported timer must not restart"
        );
        assert_eq!(store.count(), 1);
    }

    /// Evidence class: synthetic same-key running guard shared by reported and tap starts.
    #[test]
    fn a_running_reported_timer_blocks_a_tap_start() {
        let mut store = ready();
        assert_eq!(
            store.start_reported(0, TimerKind::Bkb, Some(95), None, 100),
            Ok(()),
            "reported timer should start before tap guard is checked"
        );
        assert_eq!(
            store.start(0, TimerKind::Bkb, Some(95), None),
            Err("TIMER_RUNNING"),
            "tap start must not replace a running reported timer"
        );
        assert_eq!(store.count(), 1);
    }

    /// Evidence class: synthetic key-space bound. Five slots x two kinds has no eleventh valid key.
    #[test]
    fn valid_timer_keys_cannot_reach_the_timer_cap_guard() {
        let mut store = ready();
        for slot in 0..5 {
            for kind in [TimerKind::Ult, TimerKind::Bkb] {
                store
                    .start(slot, kind, Some(95), None)
                    .expect("each distinct valid key fits the timer store");
            }
        }
        assert_eq!(store.count(), MAX_TIMERS);
        for slot in 0..5 {
            for kind in [TimerKind::Ult, TimerKind::Bkb] {
                assert_eq!(
                    store.start_reported(slot, kind, Some(95), None, 100),
                    Err("TIMER_RUNNING"),
                    "every valid key is already running, so TIMER_CAP_REACHED is unreachable"
                );
            }
        }
        assert_eq!(store.count(), MAX_TIMERS);
    }

    /// Evidence class: synthetic expiry/restart behavior for a user-reported timer.
    #[test]
    fn an_expired_reported_timer_can_restart_with_its_own_source() {
        let mut store = ready();
        assert_eq!(
            store.start_reported(0, TimerKind::Ult, Some(10), Some(2), 100),
            Ok(()),
            "reported timer starts"
        );
        store.tick(1, true, true, false, Some(110));
        let expired = store
            .list()
            .into_iter()
            .next()
            .expect("expired report remains listed");
        assert_eq!(expired.state, "estimated_ready");
        assert_eq!(expired.remaining_s, 0);
        assert_eq!(expired.source, TimerSource::UserReported);
        assert_eq!(
            store.start_reported(0, TimerKind::Ult, Some(10), Some(2), 110),
            Ok(()),
            "an expired report may be restarted"
        );
        let restarted = store
            .list()
            .into_iter()
            .next()
            .expect("restarted report is listed");
        assert_eq!(restarted.remaining_s, 10);
        assert_eq!(restarted.source, TimerSource::UserReported);
    }

    /// Evidence class: synthetic reset semantics for reported timers and absent keys.
    #[test]
    fn reset_removes_a_reported_timer_and_remains_idempotent() {
        let mut store = ready();
        assert_eq!(
            store.reset(0, TimerKind::Bkb),
            Ok(()),
            "absent reset is harmless"
        );
        assert_eq!(
            store.reset(5, TimerKind::Bkb),
            Err("INVALID_ENEMY_SLOT"),
            "reset retains the existing invalid-slot guard"
        );
        assert_eq!(
            store.start_reported(0, TimerKind::Bkb, Some(95), None, 100),
            Ok(()),
            "reported timer starts before reset"
        );
        assert_eq!(store.count(), 1);
        assert_eq!(store.reset(0, TimerKind::Bkb), Ok(()));
        assert_eq!(store.count(), 0);
    }

    /// Evidence class: synthetic pause/stale clock trace for a reported timer.
    #[test]
    fn reported_timer_freezes_during_pause_and_stale_updates() {
        let mut store = ready();
        assert_eq!(
            store.start_reported(0, TimerKind::Bkb, Some(10), None, 100),
            Ok(()),
            "reported timer starts"
        );
        store.tick(1, true, true, true, Some(200));
        assert_eq!(store.list()[0].remaining_s, 10);
        store.tick(1, true, false, false, Some(200));
        assert_eq!(store.list()[0].remaining_s, 10);
        store.tick(1, true, true, false, Some(205));
        assert_eq!(store.list()[0].remaining_s, 10);
        store.tick(1, true, true, false, Some(206));
        assert_eq!(store.list()[0].remaining_s, 9);
    }

    /// Evidence class: synthetic match epoch transition for a reported timer.
    #[test]
    fn a_new_epoch_clears_reported_timers() {
        let mut store = ready();
        assert_eq!(
            store.start_reported(0, TimerKind::Ult, Some(95), Some(2), 100),
            Ok(()),
            "reported timer starts"
        );
        store.tick(2, true, true, false, Some(0));
        assert!(
            store.list().is_empty(),
            "new game epoch clears reported timers"
        );
    }

    /// Evidence class: synthetic source serialization and estimated-only timer state.
    #[test]
    fn timer_views_serialize_source_without_observed_state() {
        let mut store = ready();
        store
            .start(0, TimerKind::Bkb, Some(10), None)
            .expect("tap timer starts for source serialization");
        assert_timer_view_has_source_and_no_observation(
            store.list().first().expect("tap timer listed"),
            TimerSource::Tap,
        );
        assert!(
            serde_json::to_string(&store.list()[0])
                .expect("tap timer view serializes")
                .contains("\"source\":\"tap\""),
            "tap timer source serializes as tap"
        );

        assert_eq!(
            store.start_reported(1, TimerKind::Ult, Some(10), Some(2), 100),
            Ok(()),
            "reported timer starts for source serialization"
        );
        assert_timer_view_has_source_and_no_observation(
            store
                .list()
                .iter()
                .find(|timer| timer.slot == 1)
                .expect("reported timer listed"),
            TimerSource::UserReported,
        );
        assert!(
            serde_json::to_string(&store.list()[1])
                .expect("reported timer view serializes")
                .contains("\"source\":\"user_reported\""),
            "reported timer source serializes as user_reported"
        );
        store.tick(1, true, true, false, Some(110));
        assert_timer_view_has_source_and_no_observation(
            store
                .list()
                .iter()
                .find(|timer| timer.slot == 1)
                .expect("expired reported timer remains listed"),
            TimerSource::UserReported,
        );
        assert_eq!(
            store
                .list()
                .iter()
                .find(|timer| timer.slot == 1)
                .expect("expired reported timer remains listed")
                .state,
            "estimated_ready"
        );
    }

    /// Evidence class: synthetic slot-view adapter for known heroes and cooldown data.
    #[test]
    fn start_on_view_uses_resolved_cooldown_and_ult_level_for_reports() {
        let enemies = vec![reported_slot(
            0,
            Some("npc_dota_hero_axe"),
            Some(60),
            Some(95),
            2,
        )];
        let mut store = ready();
        assert_eq!(
            start_on_view(&mut store, None, &enemies, 0, TimerKind::Ult, Some(100),),
            Ok(()),
            "reported ultimate starts on the resolved hero slot"
        );
        let ult = store
            .list()
            .into_iter()
            .next()
            .expect("reported ultimate is listed");
        assert_eq!(ult.level, Some(2));
        assert_eq!(ult.source, TimerSource::UserReported);

        assert_eq!(
            start_on_view(&mut store, None, &enemies, 0, TimerKind::Bkb, Some(100),),
            Ok(()),
            "reported BKB starts on the resolved hero slot"
        );
        let bkb = store
            .list()
            .into_iter()
            .find(|timer| timer.kind == TimerKind::Bkb)
            .expect("reported BKB is listed");
        assert_eq!(bkb.level, None, "BKB has no ultimate level");
        assert_eq!(bkb.source, TimerSource::UserReported);
    }

    /// Evidence class: synthetic slot/roster guards run before the reported-store stub.
    #[test]
    fn start_on_view_keeps_unknown_slot_and_roster_errors_before_store_access() {
        let unknown = vec![reported_slot(0, None, Some(60), Some(95), 1)];
        let mut store = ready();
        assert_eq!(
            start_on_view(&mut store, None, &unknown, 0, TimerKind::Ult, Some(100),),
            Err("SLOT_HERO_UNKNOWN".to_owned()),
            "unknown hero column is rejected before a reported start"
        );
        assert_eq!(store.count(), 0, "unknown hero leaves store unchanged");
        assert_eq!(
            start_on_view(
                &mut store,
                Some("LIVE_GSI_UNAVAILABLE"),
                &[],
                0,
                TimerKind::Bkb,
                Some(100),
            ),
            Err("LIVE_GSI_UNAVAILABLE".to_owned())
        );
        assert_eq!(
            start_on_view(&mut store, None, &[], 0, TimerKind::Bkb, Some(100),),
            Err("ROSTER_UNKNOWN".to_owned())
        );

        let known = vec![reported_slot(
            0,
            Some("npc_dota_hero_axe"),
            Some(60),
            Some(95),
            2,
        )];
        assert_eq!(
            start_on_view(&mut store, None, &known, 0, TimerKind::Ult, Some(100)),
            Ok(()),
            "a known hero report can proceed after roster guards"
        );
    }

    /// Evidence class: synthetic cooldown guard and unchanged tap adapter behavior.
    #[test]
    fn start_on_view_keeps_unknown_cooldown_and_tap_errors() {
        let unknown_cooldown = vec![reported_slot(
            0,
            Some("npc_dota_hero_axe"),
            None,
            Some(95),
            2,
        )];
        let mut report_store = ready();
        assert_eq!(
            start_on_view(
                &mut report_store,
                None,
                &unknown_cooldown,
                0,
                TimerKind::Ult,
                Some(100),
            ),
            Err("COOLDOWN_UNKNOWN".to_owned()),
            "unknown cooldown stays unknown for reports"
        );
        assert_eq!(report_store.count(), 0);

        let known = vec![reported_slot(
            0,
            Some("npc_dota_hero_axe"),
            Some(60),
            Some(95),
            2,
        )];
        let mut tap_store = ready();
        assert_eq!(
            start_on_view(&mut tap_store, None, &known, 0, TimerKind::Ult, None),
            Ok(()),
            "tap adapter continues to start through the existing store path"
        );
        assert_eq!(tap_store.list()[0].source, TimerSource::Tap);
    }

    /// Evidence class: synthetic equivalence of tap and reported slot errors for identical inputs.
    #[test]
    fn tap_and_reported_view_paths_share_slot_and_store_errors() {
        let cases = vec![
            (
                Some("LIVE_GSI_UNAVAILABLE"),
                Vec::new(),
                0,
                TimerKind::Bkb,
                "LIVE_GSI_UNAVAILABLE",
            ),
            (None, Vec::new(), 0, TimerKind::Bkb, "ROSTER_UNKNOWN"),
            (
                None,
                vec![reported_slot(0, None, Some(60), Some(95), 1)],
                0,
                TimerKind::Ult,
                "SLOT_HERO_UNKNOWN",
            ),
            (
                None,
                vec![reported_slot(
                    0,
                    Some("npc_dota_hero_axe"),
                    None,
                    Some(95),
                    2,
                )],
                0,
                TimerKind::Ult,
                "COOLDOWN_UNKNOWN",
            ),
        ];

        for (reason, enemies, slot, kind, expected_error) in cases {
            let mut tap_store = ready();
            let mut reported_store = ready();
            let tap = start_on_view(&mut tap_store, reason, &enemies, slot, kind, None);
            let reported =
                start_on_view(&mut reported_store, reason, &enemies, slot, kind, Some(100));
            let expected = Err(expected_error.to_owned());
            assert_eq!(tap, expected, "tap error remains {expected_error}");
            assert_eq!(
                reported, tap,
                "reported path must keep the same error for {expected_error}"
            );
            assert_eq!(tap_store.count(), 0);
            assert_eq!(reported_store.count(), 0);
        }
    }

    /// Evidence class: source scan only; excludes the test module from the timer-module boundary scan.
    #[test]
    fn timer_store_has_no_risk_or_vision_dependency() {
        let source = include_str!("enemy_timers.rs");
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("timer module source has a test marker");
        for forbidden in [
            "risk_admission",
            "kohbor_vision",
            "kohbor_risk",
            "kohbor_gsi",
            "kohbor-risk",
            "kohbor-vision",
        ] {
            assert!(
                !production.contains(forbidden),
                "timer production source must not reference {forbidden}"
            );
        }
        let risk_admission = include_str!("risk_admission.rs");
        assert!(
            !risk_admission.contains("enemy_timers"),
            "risk admission must not depend on the timer store"
        );
        let risk_test_cue = include_str!("risk_test_cue.rs");
        assert!(
            !risk_test_cue.contains("enemy_timers"),
            "risk test cue must not depend on the timer store"
        );
    }

    /// Evidence class: synthetic. The voice read-back says the duration the store started.
    #[test]
    fn start_reported_on_view_returns_the_duration_it_started() {
        let enemies = vec![reported_slot(
            0,
            Some("npc_dota_hero_axe"),
            Some(60),
            Some(95),
            2,
        )];
        let mut store = ready();
        assert_eq!(
            start_reported_on_view(&mut store, None, &enemies, 0, TimerKind::Ult, 100),
            Ok(60),
            "an ultimate reports the resolved ultimate cooldown"
        );
        assert_eq!(
            start_reported_on_view(&mut store, None, &enemies, 0, TimerKind::Bkb, 100),
            Ok(95),
            "a BKB reports the resolved BKB cooldown"
        );
        assert_eq!(store.count(), 2);
        assert!(store
            .list()
            .iter()
            .all(|timer| timer.source == TimerSource::UserReported));
    }

    /// Evidence class: synthetic. A refused report returns the same error text as before and
    /// changes nothing, so the voice layer can map it.
    #[test]
    fn start_reported_on_view_refuses_without_changing_the_store() {
        let enemies = vec![
            reported_slot(0, Some("npc_dota_hero_axe"), Some(60), None, 1),
            reported_slot(1, None, Some(60), Some(95), 1),
        ];
        let mut store = ready();
        assert_eq!(
            start_reported_on_view(&mut store, None, &enemies, 1, TimerKind::Ult, 100),
            Err("SLOT_HERO_UNKNOWN".to_owned())
        );
        assert_eq!(
            start_reported_on_view(&mut store, None, &enemies, 0, TimerKind::Bkb, 100),
            Err("COOLDOWN_UNKNOWN".to_owned()),
            "no BKB cooldown is known for this hero: no number is invented"
        );
        assert_eq!(
            start_reported_on_view(
                &mut store,
                Some("SCOREBOARD_OPEN"),
                &[],
                0,
                TimerKind::Ult,
                100
            ),
            Err("SCOREBOARD_OPEN".to_owned()),
            "a hidden strip reports its own reason"
        );
        assert_eq!(store.count(), 0);
        assert_eq!(
            start_reported_on_view(&mut store, None, &enemies, 0, TimerKind::Ult, 100),
            Ok(60)
        );
        assert_eq!(
            start_reported_on_view(&mut store, None, &enemies, 0, TimerKind::Ult, 100),
            Err("TIMER_RUNNING".to_owned()),
            "a running timer is not restarted by a second report"
        );
        assert_eq!(store.count(), 1);
    }

    /// Evidence class: synthetic. Voice cancel resets only a column whose hero is known.
    #[test]
    fn reset_on_view_removes_one_timer_and_rejects_an_unknown_column() {
        let enemies = vec![
            reported_slot(0, Some("npc_dota_hero_axe"), Some(60), Some(95), 1),
            reported_slot(1, None, Some(60), Some(95), 1),
        ];
        let mut store = ready();
        start_reported_on_view(&mut store, None, &enemies, 0, TimerKind::Ult, 100).unwrap();
        start_reported_on_view(&mut store, None, &enemies, 0, TimerKind::Bkb, 100).unwrap();
        assert_eq!(
            reset_on_view(&mut store, &enemies, 1, TimerKind::Ult),
            Err("SLOT_HERO_UNKNOWN".to_owned())
        );
        assert_eq!(store.count(), 2, "an unknown column resets nothing");
        assert_eq!(
            reset_on_view(&mut store, &enemies, 0, TimerKind::Ult),
            Ok(())
        );
        let left = store.list();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].kind, TimerKind::Bkb, "only the named kind is reset");
        assert_eq!(
            reset_on_view(&mut store, &enemies, 7, TimerKind::Bkb),
            Err("INVALID_ENEMY_SLOT".to_owned())
        );
    }

    /// A delivered table: the bundled 7022 JSON with one hero's ultimate changed, for `build`.
    fn delivered_json(build: u32) -> (String, String) {
        let mut value: Value = serde_json::from_str(COOLDOWN_TABLE_7022).expect("json");
        value["build"] = Value::from(build);
        let hero = value["heroes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|hero| hero["ultimate"]["status"] == "known")
            .expect("a hero with a known ultimate");
        hero["ultimate"]["seconds_by_level"] = serde_json::json!([11, 22, 33]);
        let id = hero["hero_id"].as_str().unwrap().to_owned();
        (value.to_string(), id)
    }

    fn held(json: &str, delivered: bool) -> CachedNumbers {
        CachedNumbers {
            bytes: json.as_bytes().to_vec(),
            sha256: sha256(json.as_bytes()),
            delivered,
        }
    }

    /// Evidence class: synthetic. UI-007 and UPDATE-006: delivered, cached, bundled, estimated.
    #[test]
    fn the_table_chooser_takes_delivered_then_cached_then_bundled_then_estimated() {
        let (json, hero) = delivered_json(7022);
        let ultimate =
            |resolved: &ResolvedTable| resolved.table.get(&hero).and_then(|item| item.ultimate);

        let fetched = CooldownTable::resolve_with(7022, Some(&held(&json, true))).unwrap();
        assert_eq!(fetched.source, TableSource::Delivered);
        assert_eq!((fetched.table_build, fetched.exact), (7022, true));
        assert_eq!(ultimate(&fetched), Some([11, 22, 33]));

        let earlier = CooldownTable::resolve_with(7022, Some(&held(&json, false))).unwrap();
        assert_eq!(earlier.source, TableSource::Cached);
        assert_eq!(ultimate(&earlier), Some([11, 22, 33]));

        let bundled = CooldownTable::resolve_with(7022, None).unwrap();
        assert_eq!(bundled.source, TableSource::Bundled);
        assert_ne!(ultimate(&bundled), Some([11, 22, 33]));

        let estimated = CooldownTable::resolve_with(7023, None).unwrap();
        assert_eq!(estimated.source, TableSource::Estimated);
        assert_eq!((estimated.table_build, estimated.exact), (7022, false));
        assert!(CooldownTable::resolve_with(6000, None).is_none());

        for (source, code) in [
            (TableSource::Delivered, "delivered"),
            (TableSource::Cached, "cached"),
            (TableSource::Bundled, "bundled"),
            (TableSource::Estimated, "estimated"),
        ] {
            assert_eq!(source.code(), code);
        }
    }

    /// Evidence class: synthetic. A verified table of the installed build is exact even when the
    /// app bundles no table for that build, and it is never applied to another build.
    #[test]
    fn a_delivered_table_serves_a_build_the_app_does_not_bundle_and_no_other_build() {
        let (json, hero) = delivered_json(7099);
        let resolved = CooldownTable::resolve_with(7099, Some(&held(&json, true))).unwrap();
        assert_eq!(
            (resolved.source, resolved.table_build, resolved.exact),
            (TableSource::Delivered, 7099, true)
        );
        assert!(resolved.table.get(&hero).is_some());
        // The same file offered for another installed build reads as a table of 7099 only.
        let other = CooldownTable::resolve_with(7100, Some(&held(&json, true))).unwrap();
        assert_eq!(other.source, TableSource::Estimated);
        assert_eq!(other.table_build, 7041);
    }

    /// Evidence class: synthetic. A file that does not read as a cooldown table of the installed
    /// build is skipped and the next source applies; a file with the bytes of the bundled table
    /// stays labelled bundled.
    #[test]
    fn a_delivered_file_that_is_no_table_or_the_bundled_table_does_not_change_the_label() {
        let bundled = |json: &str| CooldownTable::resolve_with(7022, Some(&held(json, true)));
        for bad in [
            "not json",
            "{}",
            r#"{"schema":"kohbor.enemy-timer-cooldowns/2","build":7022,"heroes":[]}"#,
            &delivered_json(7021).0,
        ] {
            let resolved = bundled(bad).expect("falls back");
            assert_eq!(resolved.source, TableSource::Bundled, "{bad}");
            assert_eq!(resolved.table, CooldownTable::for_build(7022).unwrap());
        }
        let same = bundled(COOLDOWN_TABLE_7022).unwrap();
        assert_eq!(same.source, TableSource::Bundled);
        let not_utf8 = CachedNumbers {
            bytes: vec![0xff, 0xfe],
            sha256: sha256(&[0xff, 0xfe]),
            delivered: true,
        };
        let resolved = CooldownTable::resolve_with(7022, Some(&not_utf8)).unwrap();
        assert_eq!(resolved.source, TableSource::Bundled);
    }

    /// Evidence class: synthetic. A value the delivered table does not give stays unknown.
    #[test]
    fn a_value_the_delivered_table_does_not_give_stays_unknown() {
        let mut value: Value = serde_json::from_str(&delivered_json(7022).0).unwrap();
        let hero = value["heroes"][0].clone();
        let id = hero["hero_id"].as_str().unwrap().to_owned();
        value["heroes"][0]["ultimate"]["status"] = Value::from("unknown");
        value["heroes"][0]["bkb"]["status"] = Value::from("unknown");
        let json = value.to_string();
        let resolved = CooldownTable::resolve_with(7022, Some(&held(&json, true))).unwrap();
        let cooldowns = resolved.table.get(&id).expect("hero is listed");
        assert_eq!((cooldowns.ultimate, cooldowns.bkb), (None, None));
        assert_eq!(resolved.table.get("npc_dota_hero_not_in_the_table"), None);
    }
}
