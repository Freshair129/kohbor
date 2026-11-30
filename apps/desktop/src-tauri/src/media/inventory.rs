//! Host-owned inventory and readiness view for critical event media.
//!
//! The production functions are pure apart from reading the supplied engine
//! atomics. They do not perform I/O, acquire locks, read a clock, or panic.

use std::sync::atomic::Ordering;

use kohbor_audio::{CriticalMedia, ReadinessInput, assess};
use kohbor_events::EventId;

/// Every event known to this host's detector, in detector declaration order.
pub const ALL_EVENTS: [kohbor_events::EventId; 17] = [
    EventId::MultiKill,
    EventId::Streak,
    EventId::FirstBlood,
    EventId::HeroKill,
    EventId::HeroDeath,
    EventId::LevelMilestone,
    EventId::HealthLow,
    EventId::ManaLow,
    EventId::MatchEnded,
    EventId::MatchStarted,
    EventId::HeroRespawn,
    EventId::HealthDanger,
    EventId::ClutchKill,
    EventId::PosthumousKill,
    EventId::ComebackKill,
    EventId::UltimateFired,
    EventId::UltimateKill,
];

/// Special detectors that have fixture coverage but still need a real capture
/// before the host may emit or advertise them as available.
pub const EVENTS_PENDING_LIVE_CAPTURE: &[EventId] = &[
    EventId::ClutchKill,
    EventId::PosthumousKill,
    EventId::ComebackKill,
];

// Keep this exhaustive match independent of ALL_EVENTS: adding an EventId must
// fail compilation until the host inventory and its fixed-size declaration are
// deliberately updated.
fn event_variant_guard(id: EventId) {
    match id {
        EventId::MultiKill => {}
        EventId::Streak => {}
        EventId::FirstBlood => {}
        EventId::HeroKill => {}
        EventId::HeroDeath => {}
        EventId::LevelMilestone => {}
        EventId::HealthLow => {}
        EventId::ManaLow => {}
        EventId::MatchEnded => {}
        EventId::MatchStarted => {}
        EventId::HeroRespawn => {}
        EventId::HealthDanger => {}
        EventId::ClutchKill => {}
        EventId::PosthumousKill => {}
        EventId::ComebackKill => {}
        EventId::UltimateFired => {}
        EventId::UltimateKill => {}
    }
}

const _: fn(EventId) = event_variant_guard;

/// Critical detector events available to this host, regardless of caller input.
pub fn available_critical() -> Vec<EventId> {
    ALL_EVENTS
        .iter()
        .copied()
        .filter(|id| id.is_critical() && !crate::intake::EVENT_UNAVAILABLE.contains(id))
        .collect()
}

/// Store and tier-less table facts published by the future media service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFacts {
    pub store_ok: bool,
    pub critical: Vec<CriticalMedia>,
    /// Critical events whose binding is mapped and verified but whose audio is not on the authorized
    /// list (`contracts/critical-media-authorized.json`, DEC-CRITICAL-MEDIA amendment 2026-11-30).
    pub unauthorized: Vec<String>,
}

/// Reason code for a verified critical binding whose audio is not authorized.
pub const MEDIA_UNAUTHORIZED: &str = "MEDIA_UNAUTHORIZED";

/// The authorized critical clip list, compiled in from the contract so a build cannot drift from it.
const AUTHORIZED_CONTRACT: &str =
    include_str!("../../../../../contracts/critical-media-authorized.json");

fn parse_hex32(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0_u8; 32];
    for (index, pair) in bytes.chunks(2).enumerate() {
        let high = (pair[0] as char).to_digit(16)?;
        let low = (pair[1] as char).to_digit(16)?;
        out[index] = u8::try_from(high * 16 + low).ok()?;
    }
    Some(out)
}

/// `(event_id, audio SHA-256)` pairs from the contract. A malformed entry is skipped, so it can only
/// remove an authorization, never add one.
fn authorized_list() -> &'static [(String, [u8; 32])] {
    static LIST: std::sync::OnceLock<Vec<(String, [u8; 32])>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(AUTHORIZED_CONTRACT) else {
            return Vec::new();
        };
        value["authorized"]
            .as_array()
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| {
                        let event = entry["event_id"].as_str()?;
                        let hash = parse_hex32(entry["audio_sha256"].as_str()?)?;
                        Some((event.to_owned(), hash))
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// True when `audio_sha256` is authorized for `event`. Unknown hashes are never authorized.
pub fn audio_authorized(event: EventId, audio_sha256: Option<[u8; 32]>) -> bool {
    audio_sha256.is_some_and(|hash| {
        authorized_list()
            .iter()
            .any(|(id, listed)| id == event.as_str() && *listed == hash)
    })
}

/// Every audio file the tier-less binding of `id` can play is authorized. A variant set needs every
/// playable variant on the list, because any of them may be selected.
fn binding_authorized(table: &crate::audio::resolve::PrewarmTable, id: EventId) -> bool {
    match table.lookup_binding(id, None) {
        crate::audio::resolve::BindingLookup::Ready { clip, .. } => {
            audio_authorized(id, clip.audio_sha256)
        }
        crate::audio::resolve::BindingLookup::Variants { binding, .. } => {
            let mut playable = binding
                .variants
                .iter()
                .filter_map(|variant| variant.media.as_ref().ok())
                .peekable();
            playable.peek().is_some()
                && playable.all(|clip| audio_authorized(id, clip.audio_sha256))
        }
        crate::audio::resolve::BindingLookup::Unmapped
        | crate::audio::resolve::BindingLookup::Invalid => false,
    }
}

/// Build readiness facts from the engine-held table for the complete host inventory.
pub fn facts_from_table(
    table: &crate::audio::resolve::PrewarmTable,
    probe: &dyn Fn(EventId) -> Option<bool>,
    store_ok: bool,
) -> MediaFacts {
    let available = available_critical();
    let mut critical = Vec::with_capacity(available.len());
    let mut unauthorized = Vec::new();

    for id in available {
        let media = match table.lookup(id, None) {
            crate::audio::resolve::Lookup::Ready(clip) => {
                let probe_ok = if clip.visual_url.is_none() {
                    // DEC-PACK-AUDIO-OPTIONAL-VISUAL: audio-only clips need no probe.
                    Some(true)
                } else {
                    probe(id)
                };
                if !binding_authorized(table, id) {
                    unauthorized.push(id.as_str().to_owned());
                }
                CriticalMedia {
                    event_id: id.as_str().to_owned(),
                    mapped: true,
                    verified: true,
                    prewarmed: true,
                    probe_ok,
                }
            }
            crate::audio::resolve::Lookup::Invalid => CriticalMedia {
                event_id: id.as_str().to_owned(),
                mapped: true,
                verified: false,
                prewarmed: false,
                probe_ok: None,
            },
            crate::audio::resolve::Lookup::Unmapped => CriticalMedia {
                event_id: id.as_str().to_owned(),
                mapped: false,
                verified: false,
                prewarmed: false,
                probe_ok: None,
            },
        };
        critical.push(media);
    }

    MediaFacts {
        store_ok,
        critical,
        unauthorized,
    }
}

/// Assess runtime media readiness using the complete host inventory and engine state.
pub fn media_status(
    facts: &MediaFacts,
    shared: &crate::audio::lanes::EngineShared,
    now_ms: u64,
) -> (&'static str, Option<&'static str>) {
    let heartbeat_ms = shared.heartbeat_ms.load(Ordering::Relaxed);
    if now_ms.saturating_sub(heartbeat_ms) > 2_000
        || shared.degraded.load(Ordering::Relaxed)
        || shared.critical_overflow.load(Ordering::Relaxed) > 0
    {
        return ("unavailable", Some("CAPABILITY_UNAVAILABLE"));
    }

    let muted = shared.muted.load(Ordering::Relaxed);
    let device_available = shared.device_available.load(Ordering::Relaxed);
    let available_critical = available_critical()
        .into_iter()
        .map(|id| {
            facts
                .critical
                .iter()
                .find(|media| media.event_id == id.as_str())
                .cloned()
                .unwrap_or_else(|| CriticalMedia {
                    event_id: id.as_str().to_owned(),
                    mapped: false,
                    verified: false,
                    prewarmed: false,
                    probe_ok: None,
                })
        })
        .collect();
    let readiness = assess(&ReadinessInput {
        available_critical,
        muted,
        device_available,
    });

    if !facts.store_ok && !muted && device_available {
        return ("not_ready", Some("MEDIA_INVALID"));
    }
    // DEC-CRITICAL-MEDIA amendment (2026-11-30): verified is not authorized. Only media that would
    // otherwise be ready is checked, so every earlier, more specific reason still wins.
    if readiness.state == kohbor_audio::ReadinessState::Ready
        && self::available_critical()
            .iter()
            .any(|id| facts.unauthorized.iter().any(|event| event == id.as_str()))
    {
        return ("not_ready", Some(MEDIA_UNAUTHORIZED));
    }

    (readiness.state.as_str(), readiness.reason)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use kohbor_audio::CriticalMedia;
    use kohbor_events::EventId;
    use serde_json::Value;

    use super::{MediaFacts, available_critical, facts_from_table, media_status};
    use crate::audio::lanes::EngineShared;
    use crate::audio::resolve::{Clip, Entry, PrewarmTable};

    fn contract_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../contracts")
            .join(name)
    }

    fn critical_media(
        mapped: bool,
        verified: bool,
        prewarmed: bool,
        probe_ok: Option<bool>,
    ) -> CriticalMedia {
        CriticalMedia {
            event_id: EventId::HealthDanger.as_str().to_owned(),
            mapped,
            verified,
            prewarmed,
            probe_ok,
        }
    }

    /// The `health_danger` lab effect both built-in packs bind (contracts/critical-media-authorized.json).
    const AUTHORIZED_HEALTH_DANGER: &str =
        "55bdf7534ddaa75ba84e673899fdb8a793ccd49ded779b3506839613972f0b56";

    fn hash(hex: &str) -> [u8; 32] {
        super::parse_hex32(hex).expect("valid hex")
    }

    fn ready_clip(visual_url: Option<&str>) -> Clip {
        ready_clip_with(visual_url, Some(hash(AUTHORIZED_HEALTH_DANGER)))
    }

    fn ready_clip_with(visual_url: Option<&str>, audio_sha256: Option<[u8; 32]>) -> Clip {
        Clip {
            pcm: Arc::from([0_i16]),
            bound_tier: None,
            audio_sha256,
            audio_ms: 1,
            visual_tail_ms: 0,
            visual_url: visual_url.map(Arc::<str>::from),
        }
    }

    fn table(entries: Vec<(EventId, Option<u8>, Entry)>) -> PrewarmTable {
        PrewarmTable::new(1, Some(Arc::<str>::from("ins_0000000001")), entries)
    }

    fn all_good_facts() -> MediaFacts {
        MediaFacts {
            unauthorized: Vec::new(),
            store_ok: true,
            critical: vec![critical_media(true, true, true, Some(true))],
        }
    }

    fn generated_audio_only_facts() -> MediaFacts {
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip(None)),
        )]);
        facts_from_table(&table, &|_| Some(false), true)
    }

    fn engine_shared(
        heartbeat_ms: u64,
        muted: bool,
        device_available: bool,
        degraded: bool,
        critical_overflow: u64,
    ) -> EngineShared {
        let shared = EngineShared::new();
        shared.heartbeat_ms.store(heartbeat_ms, Ordering::Relaxed);
        shared.muted.store(muted, Ordering::Relaxed);
        shared
            .device_available
            .store(device_available, Ordering::Relaxed);
        shared.degraded.store(degraded, Ordering::Relaxed);
        shared
            .critical_overflow
            .store(critical_overflow, Ordering::Relaxed);
        shared
    }

    fn assert_media_status_case(
        facts: &MediaFacts,
        shared: &EngineShared,
        now_ms: u64,
        expected: (&'static str, Option<&'static str>),
        case: &str,
    ) {
        let actual = media_status(facts, shared, now_ms);
        assert_eq!(actual, expected, "{case}: exact media status");

        let schema_text = std::fs::read_to_string(contract_path("runtime-status.schema.json"))
            .expect("runtime-status schema is readable");
        let schema: Value =
            serde_json::from_str(&schema_text).expect("runtime-status schema is valid JSON");
        let media = &schema["properties"]["media"]["properties"];
        let states = media["state"]["enum"]
            .as_array()
            .expect("media state enum exists");
        let reasons = media["reason"]["anyOf"][0]["enum"]
            .as_array()
            .expect("media reason enum exists");
        assert!(
            states.iter().any(|value| value.as_str() == Some(actual.0)),
            "{case}: returned state is in runtime-status media enum"
        );
        assert!(
            actual.1.is_none_or(|reason| {
                reasons.iter().any(|value| value.as_str() == Some(reason))
            }),
            "{case}: returned reason is in runtime-status media enum"
        );
    }

    macro_rules! event_name_cases {
        ($($case:ident: $variant:ident => $expected:literal),+ $(,)?) => {
            $(
                #[test]
                fn $case() {
                    let id = EventId::$variant;
                    assert_eq!(
                        (super::ALL_EVENTS.contains(&id), id.as_str()),
                        (true, $expected),
                        "ALL_EVENTS includes the expected detector variant"
                    );
                }
            )+
        };
    }

    event_name_cases! {
        all_events_has_multi_kill: MultiKill => "multi_kill",
        all_events_has_streak: Streak => "streak",
        all_events_has_first_blood: FirstBlood => "first_blood",
        all_events_has_hero_kill: HeroKill => "hero_kill",
        all_events_has_hero_death: HeroDeath => "hero_death",
        all_events_has_level_milestone: LevelMilestone => "level_milestone",
        all_events_has_health_low: HealthLow => "health_low",
        all_events_has_mana_low: ManaLow => "mana_low",
        all_events_has_match_ended: MatchEnded => "match_ended",
        all_events_has_match_started: MatchStarted => "match_started",
        all_events_has_hero_respawn: HeroRespawn => "hero_respawn",
        all_events_has_health_danger: HealthDanger => "health_danger",
        all_events_has_clutch_kill: ClutchKill => "clutch_kill",
        all_events_has_posthumous_kill: PosthumousKill => "posthumous_kill",
        all_events_has_comeback_kill: ComebackKill => "comeback_kill",
    }

    #[test]
    fn all_events_has_no_duplicates_and_matches_every_variant_name_in_order() {
        let names: Vec<_> = super::ALL_EVENTS.iter().map(|id| id.as_str()).collect();
        let unique_count = names
            .iter()
            .enumerate()
            .filter(|(index, name)| !names[..*index].contains(name))
            .count();
        assert_eq!(
            unique_count,
            names.len(),
            "ALL_EVENTS contains no duplicates"
        );
        assert_eq!(
            names,
            [
                "multi_kill",
                "streak",
                "first_blood",
                "hero_kill",
                "hero_death",
                "level_milestone",
                "health_low",
                "mana_low",
                "match_ended",
                "match_started",
                "hero_respawn",
                "health_danger",
                "clutch_kill",
                "posthumous_kill",
                "comeback_kill",
                "ultimate_fired",
                "ultimate_kill",
            ],
            "ALL_EVENTS covers every detector variant name in declaration order"
        );
    }

    #[test]
    fn current_critical_inventory_and_detector_unavailability_match_the_host() {
        assert_eq!(
            available_critical(),
            vec![EventId::HealthDanger],
            "HealthDanger is today's only available critical event"
        );
        assert_eq!(
            crate::intake::EVENT_UNAVAILABLE,
            &[EventId::FirstBlood],
            "first_blood is the only EVENT_UNAVAILABLE entry"
        );
        assert!(
            !EventId::FirstBlood.is_critical(),
            "first_blood is not a critical event"
        );
        assert_eq!(
            super::EVENTS_PENDING_LIVE_CAPTURE,
            &[
                EventId::ClutchKill,
                EventId::PosthumousKill,
                EventId::ComebackKill
            ],
            "special detectors remain unavailable until a live positive is captured"
        );
    }

    #[test]
    fn catalog_critical_media_inventory_cross_check_includes_expected_detector_gap() {
        let catalog_text = std::fs::read_to_string(contract_path("event-catalog.json"))
            .expect("event catalog is readable");
        let catalog: Value =
            serde_json::from_str(&catalog_text).expect("event catalog is valid JSON");
        let events = catalog["events"].as_array().expect("catalog events exist");
        let available = available_critical();

        for event in events {
            let id = event["id"].as_str().expect("catalog event id exists");
            let source = event["source"].as_str().expect("catalog source exists");
            let required = event["critical_media_required"]
                .as_bool()
                .expect("catalog critical media flag exists");
            let in_inventory = available.iter().any(|candidate| candidate.as_str() == id);
            let unavailable = crate::intake::EVENT_UNAVAILABLE
                .iter()
                .any(|candidate| candidate.as_str() == id);

            if required && source == "gsi" {
                assert!(
                    in_inventory || unavailable,
                    "critical GSI catalog event {id} is inventoried or explicitly unavailable"
                );
            }
            if in_inventory {
                assert!(
                    required,
                    "available critical inventory event {id} requires critical media in catalog"
                );
            }
        }

        for id in &available {
            let event = events
                .iter()
                .find(|event| event["id"].as_str() == Some(id.as_str()));
            assert!(
                event.is_some(),
                "inventory event {} exists in catalog",
                id.as_str()
            );
            assert_eq!(
                event.expect("inventory event found")["critical_media_required"],
                true,
                "inventory event {} has critical_media_required=true",
                id.as_str()
            );
        }

        // Expected gap: these native risk events are critical in the catalog but
        // have no EventId/detector in this host and are therefore outside its inventory.
        for id in ["risk_alert", "risk_revision"] {
            let event = events.iter().find(|event| event["id"].as_str() == Some(id));
            assert!(event.is_some(), "expected-gap catalog event {id} exists");
            assert!(
                !super::ALL_EVENTS
                    .iter()
                    .any(|candidate| candidate.as_str() == id),
                "expected-gap event {id} has no host EventId/detector"
            );
            assert!(
                !available.iter().any(|candidate| candidate.as_str() == id),
                "expected-gap event {id} is not in the host readiness inventory"
            );
        }
    }

    #[test]
    fn authorized_contract_lists_only_the_health_danger_effect() {
        let list = super::authorized_list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, "health_danger");
        assert_eq!(list[0].1, hash(AUTHORIZED_HEALTH_DANGER));
        // risk_alert has no recorded hash and risk_revision is unmapped: neither is authorized.
        assert!(
            !list
                .iter()
                .any(|(id, _)| id == "risk_alert" || id == "risk_revision")
        );
    }

    #[test]
    fn authorized_clip_is_ready() {
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip(None)),
        )]);
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert!(facts.unauthorized.is_empty());
        let shared = engine_shared(10_000, false, true, false, 0);
        assert_eq!(media_status(&facts, &shared, 10_000), ("ready", None));
    }

    #[test]
    fn verified_but_unlisted_clip_is_not_ready() {
        let other = hash("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff");
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip_with(None, Some(other))),
        )]);
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert_eq!(
            facts.critical,
            vec![critical_media(true, true, true, Some(true))],
            "the binding itself is mapped, verified and prewarmed"
        );
        assert_eq!(facts.unauthorized, vec!["health_danger".to_owned()]);
        let shared = engine_shared(10_000, false, true, false, 0);
        assert_eq!(
            media_status(&facts, &shared, 10_000),
            ("not_ready", Some(super::MEDIA_UNAUTHORIZED))
        );
    }

    #[test]
    fn unknown_audio_hash_is_not_authorized() {
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip_with(None, None)),
        )]);
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert_eq!(facts.unauthorized, vec!["health_danger".to_owned()]);
    }

    #[test]
    fn mute_and_device_reasons_still_win_over_authorization() {
        let other = hash("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff");
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip_with(None, Some(other))),
        )]);
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert_eq!(
            media_status(&facts, &engine_shared(10_000, true, true, false, 0), 10_000),
            ("unavailable", Some("AUDIO_MUTED"))
        );
    }

    #[test]
    fn empty_table_produces_an_unmapped_critical_fact() {
        let table = PrewarmTable::empty();
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert_eq!(
            facts.critical,
            vec![critical_media(false, false, false, None)],
            "empty table leaves the available critical event unmapped"
        );
    }

    #[test]
    fn ready_audio_only_clip_needs_no_probe_even_when_probe_would_fail() {
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip(None)),
        )]);
        let facts = facts_from_table(&table, &|_| Some(false), true);
        assert_eq!(
            facts.critical,
            vec![critical_media(true, true, true, Some(true))],
            "ready audio-only clip is mapped, verified, prewarmed, and probe-safe"
        );
    }

    #[test]
    fn ready_visual_clip_with_successful_probe_has_ready_facts() {
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip(Some("kohbor-media://localhost/v1/visual"))),
        )]);
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert_eq!(
            facts.critical,
            vec![critical_media(true, true, true, Some(true))],
            "ready visual clip records its successful renderer probe"
        );
    }

    #[test]
    fn ready_visual_clip_with_pending_probe_stays_unknown() {
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip(Some("kohbor-media://localhost/v1/visual"))),
        )]);
        let facts = facts_from_table(&table, &|_| None, true);
        assert_eq!(
            facts.critical,
            vec![critical_media(true, true, true, None)],
            "missing probe result is preserved as pending or timed out"
        );
    }

    #[test]
    fn ready_visual_clip_with_failed_probe_records_failure() {
        let table = table(vec![(
            EventId::HealthDanger,
            None,
            Entry::Ready(ready_clip(Some("kohbor-media://localhost/v1/visual"))),
        )]);
        let facts = facts_from_table(&table, &|_| Some(false), true);
        assert_eq!(
            facts.critical,
            vec![critical_media(true, true, true, Some(false))],
            "failed visual probe is preserved"
        );
    }

    #[test]
    fn invalid_tierless_entry_is_mapped_but_unverified() {
        let table = table(vec![(EventId::HealthDanger, None, Entry::Invalid)]);
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert_eq!(
            facts.critical,
            vec![critical_media(true, false, false, None)],
            "invalid tier-less entry exists but is not verified or prewarmed"
        );
    }

    #[test]
    fn tiered_only_entry_does_not_map_the_tierless_readiness_key() {
        // Readiness deliberately uses lookup(id, None); a tiered-only row does not
        // satisfy the host's tier-less critical mapping.
        let table = table(vec![(
            EventId::HealthDanger,
            Some(2),
            Entry::Ready(ready_clip(None)),
        )]);
        let facts = facts_from_table(&table, &|_| Some(true), true);
        assert_eq!(
            facts.critical,
            vec![critical_media(false, false, false, None)],
            "tiered-only HealthDanger entry remains unmapped for tier-less readiness"
        );
    }

    macro_rules! media_status_cases {
        ($(
            $case:ident => ($facts:expr, $shared:expr, $now_ms:expr)
                => ($state:literal, $reason:expr)
        ),+ $(,)?) => {
            $(
                #[test]
                fn $case() {
                    let facts = $facts;
                    let shared = $shared;
                    assert_media_status_case(
                        &facts,
                        &shared,
                        $now_ms,
                        ($state, $reason),
                        stringify!($case),
                    );
                }
            )+
        };
    }

    media_status_cases! {
        today_empty_table_is_exactly_not_ready_unmapped => (
            facts_from_table(&PrewarmTable::empty(), &|_| None, true),
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_UNMAPPED")),
        muted_beats_perfect_media => (
            all_good_facts(), engine_shared(10_000, true, true, false, 0), 10_000
        ) => ("unavailable", Some("AUDIO_MUTED")),
        no_device_is_capability_unavailable => (
            all_good_facts(), engine_shared(10_000, false, false, false, 0), 10_000
        ) => ("unavailable", Some("CAPABILITY_UNAVAILABLE")),
        mute_beats_device_unavailable => (
            all_good_facts(), engine_shared(10_000, true, false, false, 0), 10_000
        ) => ("unavailable", Some("AUDIO_MUTED")),
        heartbeat_age_2000_is_fresh => (
            facts_from_table(&PrewarmTable::empty(), &|_| None, true),
            engine_shared(10_000, false, true, false, 0),
            12_000
        ) => ("not_ready", Some("MEDIA_UNMAPPED")),
        heartbeat_age_2001_is_stale => (
            all_good_facts(), engine_shared(10_000, false, true, false, 0), 12_001
        ) => ("unavailable", Some("CAPABILITY_UNAVAILABLE")),
        zero_heartbeat_at_5000_is_stale => (
            all_good_facts(), engine_shared(0, false, true, false, 0), 5_000
        ) => ("unavailable", Some("CAPABILITY_UNAVAILABLE")),
        degraded_engine_is_unavailable => (
            all_good_facts(), engine_shared(10_000, false, true, true, 0), 10_000
        ) => ("unavailable", Some("CAPABILITY_UNAVAILABLE")),
        critical_overflow_is_unavailable => (
            all_good_facts(), engine_shared(10_000, false, true, false, 1), 10_000
        ) => ("unavailable", Some("CAPABILITY_UNAVAILABLE")),
        failed_store_with_device_is_media_invalid => (
            MediaFacts { unauthorized: Vec::new(), store_ok: false, critical: all_good_facts().critical },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_INVALID")),
        failed_store_preserves_muted_reason => (
            MediaFacts { unauthorized: Vec::new(), store_ok: false, critical: all_good_facts().critical },
            engine_shared(10_000, true, true, false, 0),
            10_000
        ) => ("unavailable", Some("AUDIO_MUTED")),
        failed_store_preserves_missing_device_reason => (
            MediaFacts { unauthorized: Vec::new(), store_ok: false, critical: all_good_facts().critical },
            engine_shared(10_000, false, false, false, 0),
            10_000
        ) => ("unavailable", Some("CAPABILITY_UNAVAILABLE")),
        visual_probe_pending_is_not_ready => (
            MediaFacts { unauthorized: Vec::new(), store_ok: true, critical: vec![critical_media(true, true, true, None)] },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_PROBE_FAILED")),
        visual_probe_failure_is_not_ready => (
            MediaFacts { unauthorized: Vec::new(), store_ok: true, critical: vec![critical_media(true, true, true, Some(false))] },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_PROBE_FAILED")),
        missing_inventory_facts_are_not_vacuously_ready => (
            MediaFacts { unauthorized: Vec::new(), store_ok: true, critical: Vec::new() },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_UNMAPPED")),
        wrong_event_fact_does_not_shorten_inventory => (
            MediaFacts { unauthorized: Vec::new(), store_ok: true, critical: vec![CriticalMedia {
                event_id: "risk_revision".to_owned(), mapped: true, verified: true,
                prewarmed: true, probe_ok: Some(true),
            }] },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_UNMAPPED")),
        first_duplicate_fact_wins_and_later_ready_duplicate_is_ignored => (
            MediaFacts { unauthorized: Vec::new(), store_ok: true, critical: vec![
                critical_media(false, false, false, None),
                critical_media(true, true, true, Some(true)),
            ] },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_UNMAPPED")),
        noninventory_extra_fact_is_ignored => (
            MediaFacts { unauthorized: Vec::new(), store_ok: true, critical: vec![
                critical_media(false, false, false, None),
                CriticalMedia {
                    event_id: "risk_alert".to_owned(), mapped: true, verified: true,
                    prewarmed: true, probe_ok: Some(true),
                },
            ] },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_UNMAPPED")),
        invalid_inventory_fact_is_media_invalid => (
            MediaFacts { unauthorized: Vec::new(), store_ok: true, critical: vec![critical_media(true, false, false, None)] },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_INVALID")),
        store_failure_overrides_unmapped_when_audio_is_unmuted_and_available => (
            MediaFacts { unauthorized: Vec::new(), store_ok: false, critical: vec![critical_media(false, false, false, None)] },
            engine_shared(10_000, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_INVALID")),
        future_heartbeat_saturates_to_fresh_age => (
            facts_from_table(&PrewarmTable::empty(), &|_| None, true),
            engine_shared(10_001, false, true, false, 0),
            10_000
        ) => ("not_ready", Some("MEDIA_UNMAPPED")),
    }

    #[test]
    fn generated_audio_only_clip_can_report_ready_only_as_synthetic_test_evidence() {
        // Sole ready test: a generated-clip synthetic test, not authorized critical media.
        let facts = generated_audio_only_facts();
        let shared = engine_shared(10_000, false, true, false, 0);
        assert_media_status_case(&facts, &shared, 10_000, ("ready", None), "generated clip");
    }
}
