//! Wiring of `IntentAnswer` into the voice host (slice S4b), with the bundled hero alias table
//! and carry tag table loaded (slice S5). Everything the spoken commands need from the app
//! arrives through one `TimerBridge` of closures, so this module has no Tauri type and can be
//! tested without a window.
//!
//! What a spoken report is: a user report. It starts an estimated timer and is never an
//! observation, never an input to hero identification, risk or vision.
//!
//! The two tables are embedded in the binary (`include_str!` in `kohbor-voice`); nothing is read
//! from disk at run time. The owner decided on 2026-12-15 to load both:
//! - The hero alias table is unreviewed and team-written (no alias is copied from the game's
//!   localization), and it is used as it is: there is no reviewed gate on aliases. A collision
//!   alias (`es`, `ss`, `void`) stays on every matching hero, so the reply asks which was meant.
//! - The carry tag table is reviewed (15 carry heroes); "carry" resolves only when exactly one
//!   known enemy is one.
//! - Replies name a hero by the table's `display_name` (`TableHeroNames`): the team's first Thai
//!   spelling as written, else the English display name with its spaces, else the hero id without
//!   its `npc_dota_hero_` prefix with underscores read as spaces. It is kept apart from the
//!   normalized aliases (which have no spaces and are lower-case) so a text-to-speech voice reads
//!   words, and it takes no part in matching. These names are unreviewed too.
//!
//! If an embedded table is malformed (a test fails on that), the host does not stop: it logs one
//! closed message and degrades that table to the closed seam. `NoAliases` means a hero name is
//! not understood and the question goes to the inner provider as before; `NoCarryTags` means
//! "carry" stays unresolved and the reply asks for the hero's name.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use kohbor_voice::answer::AnswerProvider;
use kohbor_voice::carry_tags::StaticCarryTags;
use kohbor_voice::hero_aliases::StaticHeroAliases;
use kohbor_voice::intent::{AliasTable, HeroId, Role, RoleTags};

use super::intent_answer::{
    EnemyRoster, GameClock, HeroNames, IntentAnswer, IntentAnswerParts, StartError, TimerKindReq,
    TimerRemaining, TimerResetter, TimerStarter, WallClock,
};
use crate::enemy_timers::TimerKind;

/// Reads the roster: one entry per enemy slot, `None` where the hero is not known.
pub(crate) type RosterFn = Arc<dyn Fn() -> Result<Vec<Option<String>>, &'static str> + Send + Sync>;
/// Starts a reported timer from the key-down second; returns the duration it started.
pub(crate) type StartFn = Arc<dyn Fn(u8, TimerKindReq, i64) -> Result<u32, String> + Send + Sync>;
/// Resets one timer.
pub(crate) type ResetFn = Arc<dyn Fn(u8, TimerKindReq) -> Result<(), String> + Send + Sync>;
/// The admitted game-clock second right now, or `None` when it is not known.
pub(crate) type GameSecondFn = Arc<dyn Fn() -> Option<i64> + Send + Sync>;
pub(crate) type RemainingFn = Arc<dyn Fn(u8, TimerKindReq) -> Option<u32> + Send + Sync>;

/// Everything the spoken commands read or change in the app.
#[derive(Clone)]
pub(crate) struct TimerBridge {
    pub(crate) roster: RosterFn,
    pub(crate) start: StartFn,
    pub(crate) reset: ResetFn,
    pub(crate) game_s: GameSecondFn,
    pub(crate) remaining: RemainingFn,
}

/// The enemy timer kind a spoken kind stands for.
pub(crate) fn timer_kind(kind: TimerKindReq) -> TimerKind {
    match kind {
        TimerKindReq::Ult => TimerKind::Ult,
        TimerKindReq::Bkb => TimerKind::Bkb,
    }
}

/// Map the strip's refusal text to the closed set the voice layer speaks. Anything not named
/// maps to `Unavailable`, never to a slot error.
pub(crate) fn map_timer_error(error: &str) -> StartError {
    match error {
        "GAME_CLOCK_UNAVAILABLE" | "LIVE_GSI_UNAVAILABLE" => StartError::GameClockUnavailable,
        "COOLDOWN_UNKNOWN" | "BUILD_UNAVAILABLE" | "COOLDOWNS_UNAVAILABLE_FOR_BUILD" => {
            StartError::CooldownUnknown
        }
        "TIMER_RUNNING" => StartError::TimerRunning,
        "TIMER_CAP_REACHED" => StartError::TimerCapReached,
        "INVALID_ENEMY_SLOT" | "SLOT_HERO_UNKNOWN" => StartError::InvalidEnemySlot,
        _ => StartError::Unavailable,
    }
}

/// Slot-to-hero pairs for the heroes actually known as enemies; unknown stays unknown.
pub(crate) fn known_enemies_from_snapshot(
    snapshot: Result<Vec<Option<String>>, &'static str>,
) -> Vec<(u8, String)> {
    let Ok(slots) = snapshot else {
        return Vec::new();
    };
    slots
        .into_iter()
        .enumerate()
        .filter_map(|(index, hero)| {
            let hero = hero.filter(|hero_id| !hero_id.trim().is_empty())?;
            Some((u8::try_from(index).ok()?, hero))
        })
        .collect()
}

/// The game second at the moment the push-to-talk key went down. `record_press` runs on every
/// press edge and replaces the previous stamp, even with `None`, so a stale second is never
/// reused for a later turn.
pub(crate) struct KeyDownClock {
    read: GameSecondFn,
    stamp: Mutex<Option<i64>>,
}

impl KeyDownClock {
    pub(crate) fn new(read: GameSecondFn) -> Self {
        Self {
            read,
            stamp: Mutex::new(None),
        }
    }

    pub(crate) fn record_press(&self) {
        let second = (self.read)();
        *self
            .stamp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = second;
    }

    pub(crate) fn key_down_game_s(&self) -> Option<i64> {
        *self
            .stamp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl GameClock for Arc<KeyDownClock> {
    fn key_down_game_s(&self) -> Option<i64> {
        KeyDownClock::key_down_game_s(self)
    }
}

struct BridgeRoster(RosterFn);

impl EnemyRoster for BridgeRoster {
    fn known_enemies(&self) -> Vec<(u8, String)> {
        known_enemies_from_snapshot((self.0)())
    }
}

struct BridgeStarter(StartFn);

impl TimerStarter for BridgeStarter {
    fn start_reported(
        &self,
        slot: u8,
        kind: TimerKindReq,
        key_down_game_s: i64,
    ) -> Result<u32, StartError> {
        (self.0)(slot, kind, key_down_game_s).map_err(|error| map_timer_error(&error))
    }
}

struct BridgeResetter(ResetFn);

impl TimerResetter for BridgeResetter {
    fn reset(&self, slot: u8, kind: TimerKindReq) -> Result<(), StartError> {
        (self.0)(slot, kind).map_err(|error| map_timer_error(&error))
    }
}

struct BridgeRemaining(RemainingFn);

impl TimerRemaining for BridgeRemaining {
    fn remaining_s(&self, slot: u8, kind: TimerKindReq) -> Option<u32> {
        (self.0)(slot, kind)
    }
}

/// No alias table: no hero name is understood (the degraded form, see the module note).
pub(crate) struct NoAliases;

impl AliasTable for NoAliases {
    fn aliases(&self) -> Vec<(String, HeroId)> {
        Vec::new()
    }
}

/// No carry tags: "carry" never resolves to a hero (the degraded form, see the module note).
pub(crate) struct NoCarryTags;

impl RoleTags for NoCarryTags {
    fn has_role(&self, _hero_id: &str, _role: Role) -> bool {
        false
    }
}

/// Hero names for replies, taken from the alias table's `display_name` (see the module note).
/// With an empty table every hero is named by its id without the prefix, underscores as spaces.
pub(crate) struct TableHeroNames(StaticHeroAliases);

impl TableHeroNames {
    pub(crate) fn new(table: StaticHeroAliases) -> Self {
        Self(table)
    }
}

impl HeroNames for TableHeroNames {
    fn display_name(&self, hero_id: &str) -> Option<String> {
        Some(self.0.display_name(hero_id))
    }
}

/// Which embedded table could not be used and was closed instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TableDegradation {
    pub(crate) aliases: bool,
    pub(crate) carry: bool,
}

/// The two tables as loaded; a table that failed to parse is `None` and its seam stays closed.
pub(crate) struct LoadedTables {
    aliases: Option<StaticHeroAliases>,
    carry: Option<StaticCarryTags>,
}

impl LoadedTables {
    pub(crate) fn degraded(&self) -> TableDegradation {
        TableDegradation {
            aliases: self.aliases.is_none(),
            carry: self.carry.is_none(),
        }
    }
}

/// Parse both tables from their JSON text. A table that fails to parse is closed, never a panic.
pub(crate) fn load_tables(alias_json: &str, carry_json: &str) -> LoadedTables {
    LoadedTables {
        aliases: StaticHeroAliases::from_json(alias_json).ok(),
        carry: StaticCarryTags::from_json(carry_json).ok(),
    }
}

/// Log one closed message per closed table (no detail from the text, no file path).
fn log_degraded(degraded: TableDegradation) {
    for (closed, table) in [
        (degraded.aliases, "hero_aliases"),
        (degraded.carry, "carry_tags"),
    ] {
        if closed {
            crate::log_warn!(
                "voice",
                "intent_table_degraded",
                "A bundled voice table is unusable; its seam stays closed",
                table = table
            );
        }
    }
}

/// The tables embedded in the binary. A malformed one is logged and left closed.
pub(crate) fn bundled_tables() -> LoadedTables {
    let tables = load_tables(
        StaticHeroAliases::BUNDLED_JSON,
        StaticCarryTags::BUNDLED_JSON,
    );
    log_degraded(tables.degraded());
    tables
}

/// Milliseconds since the host started, for the undo window.
pub(crate) struct MonotonicWall(pub(crate) Instant);

impl WallClock for MonotonicWall {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.0.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// A boxed answer provider that is itself an `AnswerProvider`, so the chain can end in one type
/// whether or not the spoken commands are wired.
pub(crate) struct BoxedAnswer(pub(crate) Box<dyn AnswerProvider + Send>);

impl AnswerProvider for BoxedAnswer {
    fn answer(
        &mut self,
        question: &kohbor_voice::stt::Transcript,
        abort: &dyn Fn() -> bool,
    ) -> kohbor_voice::answer::AnswerReply {
        self.0.answer(question, abort)
    }
}

/// The parts with every seam explicit; tests and the production builder both go through here.
pub(crate) fn intent_answer_with(
    inner: Box<dyn AnswerProvider + Send>,
    bridge: &TimerBridge,
    key_down: Arc<KeyDownClock>,
    aliases: Box<dyn AliasTable + Send>,
    role_tags: Box<dyn RoleTags + Send>,
    names: Box<dyn HeroNames + Send>,
    wall: Box<dyn WallClock + Send>,
) -> IntentAnswer {
    IntentAnswer::new(IntentAnswerParts {
        inner,
        aliases,
        role_tags,
        roster: Box::new(BridgeRoster(Arc::clone(&bridge.roster))),
        starter: Box::new(BridgeStarter(Arc::clone(&bridge.start))),
        resetter: Box::new(BridgeResetter(Arc::clone(&bridge.reset))),
        game_clock: Box::new(key_down),
        names,
        wall,
        remaining: Box::new(BridgeRemaining(Arc::clone(&bridge.remaining))),
    })
}

/// The chain built from loaded tables; a table that failed to load leaves its seam closed.
pub(crate) fn intent_answer_from_tables(
    inner: Box<dyn AnswerProvider + Send>,
    bridge: &TimerBridge,
    key_down: Arc<KeyDownClock>,
    tables: LoadedTables,
    wall: Box<dyn WallClock + Send>,
) -> IntentAnswer {
    let LoadedTables { aliases, carry } = tables;
    let names = TableHeroNames::new(aliases.clone().unwrap_or_default());
    let aliases: Box<dyn AliasTable + Send> = match aliases {
        Some(table) => Box::new(table),
        None => Box::new(NoAliases),
    };
    let role_tags: Box<dyn RoleTags + Send> = match carry {
        Some(table) => Box::new(table),
        None => Box::new(NoCarryTags),
    };
    intent_answer_with(
        inner,
        bridge,
        key_down,
        aliases,
        role_tags,
        Box::new(names),
        wall,
    )
}

/// The production build: both embedded tables are loaded.
pub(crate) fn production_intent_answer(
    inner: Box<dyn AnswerProvider + Send>,
    bridge: &TimerBridge,
    key_down: Arc<KeyDownClock>,
    origin: Instant,
) -> IntentAnswer {
    intent_answer_from_tables(
        inner,
        bridge,
        key_down,
        bundled_tables(),
        Box::new(MonotonicWall(origin)),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        bundled_tables, intent_answer_from_tables, intent_answer_with, known_enemies_from_snapshot,
        load_tables, map_timer_error, production_intent_answer, timer_kind, KeyDownClock,
        NoAliases, NoCarryTags, TableDegradation, TableHeroNames, TimerBridge,
    };
    use crate::enemy_timers::TimerKind;
    use crate::voice::intent_answer::{
        HeroNames, StartError, TimerKindReq, TimerRemaining, TimerResetter, TimerStarter, WallClock,
    };
    use kohbor_voice::answer::{AnswerProvider, AnswerReply, AnswerState, AnswerText};
    use kohbor_voice::carry_tags::StaticCarryTags;
    use kohbor_voice::hero_aliases::StaticHeroAliases;
    use kohbor_voice::intent::{normalize, AliasTable, HeroId, Role, RoleTags};
    use kohbor_voice::stt::Transcript;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    const PHANTOM: &str = "npc_dota_hero_phantom_assassin";
    const STORM: &str = "npc_dota_hero_storm_spirit";
    const SNIPER: &str = "npc_dota_hero_sniper";
    const LINA: &str = "npc_dota_hero_lina";

    /// A names seam that knows nothing: the reply says the hero id.
    struct IdNames;

    impl HeroNames for IdNames {
        fn display_name(&self, _hero_id: &str) -> Option<String> {
            None
        }
    }

    #[derive(Default)]
    struct Calls {
        starts: Vec<(u8, TimerKindReq, i64)>,
        resets: Vec<(u8, TimerKindReq)>,
        start_result: Option<Result<u32, String>>,
        reset_result: Option<Result<(), String>>,
        remaining: Vec<(u8, TimerKindReq)>,
        remaining_result: Option<u32>,
    }

    type RosterReading = Result<Vec<Option<String>>, &'static str>;

    struct Fixture {
        bridge: TimerBridge,
        calls: Arc<Mutex<Calls>>,
        game_s: Arc<Mutex<Option<i64>>>,
        roster: Arc<Mutex<RosterReading>>,
    }

    fn fixture(roster: Vec<Option<&str>>) -> Fixture {
        let calls = Arc::new(Mutex::new(Calls::default()));
        let game_s = Arc::new(Mutex::new(Some(140_i64)));
        let roster = Arc::new(Mutex::new(Ok(roster
            .into_iter()
            .map(|hero| hero.map(str::to_owned))
            .collect::<Vec<_>>())));
        let (start_calls, reset_calls, remaining_calls, clock, roster_read) = (
            calls.clone(),
            calls.clone(),
            calls.clone(),
            game_s.clone(),
            roster.clone(),
        );
        let bridge = TimerBridge {
            roster: Arc::new(move || roster_read.lock().unwrap().clone()),
            start: Arc::new(move |slot, kind, key_down| {
                let mut calls = start_calls.lock().unwrap();
                calls.starts.push((slot, kind, key_down));
                calls.start_result.clone().unwrap_or(Ok(95))
            }),
            reset: Arc::new(move |slot, kind| {
                let mut calls = reset_calls.lock().unwrap();
                calls.resets.push((slot, kind));
                calls.reset_result.clone().unwrap_or(Ok(()))
            }),
            game_s: Arc::new(move || *clock.lock().unwrap()),
            remaining: Arc::new(move |slot, kind| {
                let mut calls = remaining_calls.lock().unwrap();
                calls.remaining.push((slot, kind));
                calls.remaining_result
            }),
        };
        Fixture {
            bridge,
            calls,
            game_s,
            roster,
        }
    }

    struct FakeInner {
        texts: Arc<Mutex<Vec<String>>>,
    }

    impl AnswerProvider for FakeInner {
        fn answer(&mut self, question: &Transcript, _abort: &dyn Fn() -> bool) -> AnswerReply {
            self.texts.lock().unwrap().push(question.text().to_owned());
            AnswerReply::State(AnswerState::Unavailable)
        }
    }

    struct FakeAliases;

    impl AliasTable for FakeAliases {
        fn aliases(&self) -> Vec<(String, HeroId)> {
            vec![
                (normalize("pa"), PHANTOM.to_owned()),
                (normalize("storm spirit"), STORM.to_owned()),
            ]
        }
    }

    struct SetWall(Arc<Mutex<u64>>);

    impl WallClock for SetWall {
        fn now_ms(&self) -> u64 {
            *self.0.lock().unwrap()
        }
    }

    fn ask(provider: &mut impl AnswerProvider, text: &str) -> AnswerReply {
        provider.answer(&Transcript::new(text.to_owned()), &|| false)
    }

    fn sentence(reply: &AnswerReply) -> String {
        match reply {
            AnswerReply::Answer(answer) => {
                assert_eq!(answer.language(), "th");
                assert_eq!(answer.clauses().len(), 1);
                answer.clauses()[0].clone()
            }
            AnswerReply::State(state) => panic!("expected an answer, got {state:?}"),
        }
    }

    fn started_timer_reply(reply: &AnswerReply, expected_readback: &str) {
        match reply {
            AnswerReply::Answer(answer) => {
                assert_eq!(answer.language(), "th");
                assert_eq!(
                    answer.clauses().to_vec(),
                    vec![expected_readback.to_owned(), "พูด ยกเลิก ถ้าผิด".to_owned(),]
                );
            }
            AnswerReply::State(state) => panic!("expected an answer, got {state:?}"),
        }
    }

    // ---- pure mapping -------------------------------------------------------------------

    #[test]
    fn spoken_kinds_map_to_the_strip_kinds() {
        assert_eq!(timer_kind(TimerKindReq::Ult), TimerKind::Ult);
        assert_eq!(timer_kind(TimerKindReq::Bkb), TimerKind::Bkb);
    }

    #[test]
    fn strip_refusals_map_to_the_closed_voice_errors() {
        for (text, expected) in [
            ("GAME_CLOCK_UNAVAILABLE", StartError::GameClockUnavailable),
            ("LIVE_GSI_UNAVAILABLE", StartError::GameClockUnavailable),
            ("COOLDOWN_UNKNOWN", StartError::CooldownUnknown),
            ("BUILD_UNAVAILABLE", StartError::CooldownUnknown),
            (
                "COOLDOWNS_UNAVAILABLE_FOR_BUILD",
                StartError::CooldownUnknown,
            ),
            ("TIMER_RUNNING", StartError::TimerRunning),
            ("TIMER_CAP_REACHED", StartError::TimerCapReached),
            ("INVALID_ENEMY_SLOT", StartError::InvalidEnemySlot),
            ("SLOT_HERO_UNKNOWN", StartError::InvalidEnemySlot),
        ] {
            assert_eq!(map_timer_error(text), expected, "{text}");
        }
    }

    #[test]
    fn any_other_refusal_is_unavailable_and_never_blames_the_slot() {
        for text in ["SCOREBOARD_OPEN", "ROSTER_UNKNOWN", "SOMETHING_NEW", ""] {
            assert_eq!(map_timer_error(text), StartError::Unavailable, "{text:?}");
        }
    }

    #[test]
    fn only_known_enemy_heroes_reach_the_roster_in_slot_order() {
        let snapshot = Ok(vec![
            Some(PHANTOM.to_owned()),
            None,
            Some(STORM.to_owned()),
            Some(String::new()),
            None,
        ]);
        assert_eq!(
            known_enemies_from_snapshot(snapshot),
            vec![(0, PHANTOM.to_owned()), (2, STORM.to_owned())],
            "unknown and blank slots stay unknown"
        );
    }

    #[test]
    fn an_unreadable_roster_means_no_enemy_is_known() {
        assert!(known_enemies_from_snapshot(Err("ROSTER_UNKNOWN")).is_empty());
        assert!(known_enemies_from_snapshot(Ok(vec![None; 5])).is_empty());
    }

    // ---- key-down stamp -----------------------------------------------------------------

    #[test]
    fn there_is_no_key_down_second_before_any_press() {
        let f = fixture(vec![]);
        let clock = KeyDownClock::new(f.bridge.game_s.clone());
        assert_eq!(clock.key_down_game_s(), None);
    }

    #[test]
    fn a_press_stamps_the_second_and_later_clock_moves_do_not_change_it() {
        let f = fixture(vec![]);
        let clock = KeyDownClock::new(f.bridge.game_s.clone());
        clock.record_press();
        *f.game_s.lock().unwrap() = Some(150);
        assert_eq!(clock.key_down_game_s(), Some(140));
        *f.game_s.lock().unwrap() = Some(199);
        assert_eq!(clock.key_down_game_s(), Some(140));
        clock.record_press();
        assert_eq!(clock.key_down_game_s(), Some(199));
    }

    #[test]
    fn a_press_with_an_unknown_clock_clears_the_previous_stamp() {
        let f = fixture(vec![]);
        let clock = KeyDownClock::new(f.bridge.game_s.clone());
        clock.record_press();
        assert_eq!(clock.key_down_game_s(), Some(140));
        *f.game_s.lock().unwrap() = None;
        clock.record_press();
        assert_eq!(
            clock.key_down_game_s(),
            None,
            "a stale second must never stand in for an unknown one"
        );
    }

    // ---- closed seams -------------------------------------------------------------------

    #[test]
    fn the_closed_seams_stay_closed_for_a_degraded_table() {
        assert!(NoAliases.aliases().is_empty());
        for hero in [PHANTOM, STORM, SNIPER] {
            assert!(!NoCarryTags.has_role(hero, Role::Carry), "{hero}");
        }
    }

    // ---- bridge adapters ----------------------------------------------------------------

    #[test]
    fn the_starter_passes_slot_kind_and_key_down_second_and_returns_the_duration() {
        let f = fixture(vec![]);
        f.calls.lock().unwrap().start_result = Some(Ok(60));
        let starter = super::BridgeStarter(f.bridge.start.clone());
        assert_eq!(starter.start_reported(3, TimerKindReq::Ult, 123), Ok(60));
        assert_eq!(
            f.calls.lock().unwrap().starts,
            vec![(3, TimerKindReq::Ult, 123)]
        );
    }

    #[test]
    fn the_starter_maps_a_refusal_to_a_voice_error() {
        let f = fixture(vec![]);
        f.calls.lock().unwrap().start_result = Some(Err("TIMER_RUNNING".to_owned()));
        let starter = super::BridgeStarter(f.bridge.start.clone());
        assert_eq!(
            starter.start_reported(0, TimerKindReq::Bkb, 10),
            Err(StartError::TimerRunning)
        );
    }

    #[test]
    fn remaining_adapter_passes_slot_and_kind_and_returns_the_bridge_value() {
        let f = fixture(vec![]);
        f.calls.lock().unwrap().remaining_result = Some(42);
        let remaining = super::BridgeRemaining(f.bridge.remaining.clone());
        assert_eq!(remaining.remaining_s(4, TimerKindReq::Ult), Some(42));
        assert_eq!(
            f.calls.lock().unwrap().remaining,
            vec![(4, TimerKindReq::Ult)]
        );
    }

    #[test]
    fn the_resetter_passes_the_slot_and_kind_and_maps_a_refusal() {
        let f = fixture(vec![]);
        let resetter = super::BridgeResetter(f.bridge.reset.clone());
        assert_eq!(resetter.reset(2, TimerKindReq::Bkb), Ok(()));
        f.calls.lock().unwrap().reset_result = Some(Err("SLOT_HERO_UNKNOWN".to_owned()));
        assert_eq!(
            resetter.reset(2, TimerKindReq::Ult),
            Err(StartError::InvalidEnemySlot)
        );
        assert_eq!(
            f.calls.lock().unwrap().resets,
            vec![(2, TimerKindReq::Bkb), (2, TimerKindReq::Ult)]
        );
    }

    #[test]
    fn the_roster_adapter_reads_the_bridge_once_per_call() {
        use crate::voice::intent_answer::EnemyRoster;
        let f = fixture(vec![Some(PHANTOM), None, Some(STORM)]);
        let roster = super::BridgeRoster(f.bridge.roster.clone());
        assert_eq!(
            roster.known_enemies(),
            vec![(0, PHANTOM.to_owned()), (2, STORM.to_owned())]
        );
        *f.roster.lock().unwrap() = Err("ROSTER_UNKNOWN");
        assert!(roster.known_enemies().is_empty());
    }

    // ---- through IntentAnswer -----------------------------------------------------------

    struct Built {
        provider: crate::voice::intent_answer::IntentAnswer,
        inner_texts: Arc<Mutex<Vec<String>>>,
        wall: Arc<Mutex<u64>>,
        key_down: Arc<KeyDownClock>,
        f: Fixture,
    }

    fn built(roster: Vec<Option<&str>>, with_aliases: bool) -> Built {
        let f = fixture(roster);
        let inner_texts = Arc::new(Mutex::new(Vec::new()));
        let wall = Arc::new(Mutex::new(1_000_u64));
        let key_down = Arc::new(KeyDownClock::new(f.bridge.game_s.clone()));
        let provider = if with_aliases {
            intent_answer_with(
                Box::new(FakeInner {
                    texts: inner_texts.clone(),
                }),
                &f.bridge,
                key_down.clone(),
                Box::new(FakeAliases),
                Box::new(NoCarryTags),
                Box::new(IdNames),
                Box::new(SetWall(wall.clone())),
            )
        } else {
            intent_answer_with(
                Box::new(FakeInner {
                    texts: inner_texts.clone(),
                }),
                &f.bridge,
                key_down.clone(),
                Box::new(NoAliases),
                Box::new(NoCarryTags),
                Box::new(IdNames),
                Box::new(SetWall(wall.clone())),
            )
        };
        Built {
            provider,
            inner_texts,
            wall,
            key_down,
            f,
        }
    }

    #[test]
    fn a_spoken_report_starts_the_timer_from_the_key_down_second_and_can_be_undone() {
        let mut b = built(vec![None, None, Some(PHANTOM)], true);
        b.key_down.record_press();
        *b.f.game_s.lock().unwrap() = Some(190);
        b.f.calls.lock().unwrap().start_result = Some(Ok(95));

        let reply = ask(&mut b.provider, "PA ฝั่งนู้น BKB แล้ว");

        started_timer_reply(&reply, &format!("{PHANTOM} BKB ประมาณ 95 วิ"));
        assert_eq!(
            b.f.calls.lock().unwrap().starts,
            vec![(2, TimerKindReq::Bkb, 140)],
            "the report starts at the key-down second, not at answer time"
        );
        *b.wall.lock().unwrap() = 3_000;
        let cancel = ask(&mut b.provider, "ยกเลิก");
        assert_eq!(sentence(&cancel), "ยกเลิกแล้ว");
        assert_eq!(
            b.f.calls.lock().unwrap().resets,
            vec![(2, TimerKindReq::Bkb)]
        );
        assert!(b.inner_texts.lock().unwrap().is_empty());
    }

    #[test]
    fn without_a_key_down_second_nothing_is_started() {
        let mut b = built(vec![Some(PHANTOM)], true);
        *b.f.game_s.lock().unwrap() = None;
        b.key_down.record_press();

        let reply = ask(&mut b.provider, "PA ฝั่งนู้น BKB แล้ว");

        assert_eq!(sentence(&reply), "ยังไม่รู้เวลาในเกม จับเวลาไม่ได้");
        assert!(b.f.calls.lock().unwrap().starts.is_empty());
    }

    #[test]
    fn a_hero_that_is_not_a_known_enemy_is_not_started() {
        let mut b = built(vec![Some(STORM)], true);
        b.key_down.record_press();

        let reply = ask(&mut b.provider, "PA ฝั่งนู้น BKB แล้ว");

        assert_eq!(sentence(&reply), format!("ไม่เห็น {PHANTOM} ฝั่งศัตรู"));
        assert!(b.f.calls.lock().unwrap().starts.is_empty());
    }

    #[test]
    fn carry_stays_unresolved_and_asks_for_a_name_when_no_carry_table_is_loaded() {
        let mut b = built(vec![Some(PHANTOM), Some(STORM)], false);
        b.key_down.record_press();

        let reply = ask(&mut b.provider, "carry ฝั่งนู้น BKB แล้ว");

        assert_eq!(sentence(&reply), "แครี่ตัวไหน พูดชื่อ");
        assert!(b.f.calls.lock().unwrap().starts.is_empty());
        assert!(b.inner_texts.lock().unwrap().is_empty());
    }

    #[test]
    fn without_an_alias_table_a_hero_name_goes_to_the_inner_provider() {
        let mut b = built(vec![Some(PHANTOM)], false);
        b.key_down.record_press();

        let _ = ask(&mut b.provider, "PA ฝั่งนู้น BKB แล้ว");

        assert!(b.f.calls.lock().unwrap().starts.is_empty());
        assert_eq!(
            b.inner_texts.lock().unwrap().clone(),
            vec!["PA ฝั่งนู้น BKB แล้ว".to_owned()],
            "the inner provider sees the original text exactly once"
        );
    }

    #[test]
    fn an_ordinary_question_is_left_to_the_inner_provider_untouched() {
        let mut b = built(vec![Some(PHANTOM)], false);

        let reply = ask(&mut b.provider, "สวัสดีครับ วันนี้เป็นไงบ้าง");

        assert!(matches!(
            reply,
            AnswerReply::State(AnswerState::Unavailable)
        ));
        assert_eq!(
            b.inner_texts.lock().unwrap().clone(),
            vec!["สวัสดีครับ วันนี้เป็นไงบ้าง".to_owned()]
        );
        assert!(b.f.calls.lock().unwrap().starts.is_empty());
        assert!(b.f.calls.lock().unwrap().resets.is_empty());
        let _ = AnswerText::new("th".to_owned(), vec![]);
    }

    // ---- the bundled tables through the production builder -------------------------------

    struct Production {
        provider: crate::voice::intent_answer::IntentAnswer,
        inner_texts: Arc<Mutex<Vec<String>>>,
        key_down: Arc<KeyDownClock>,
        f: Fixture,
    }

    fn production(roster: Vec<Option<&str>>, tables: super::LoadedTables) -> Production {
        let f = fixture(roster);
        let inner_texts = Arc::new(Mutex::new(Vec::new()));
        let key_down = Arc::new(KeyDownClock::new(f.bridge.game_s.clone()));
        key_down.record_press();
        let provider = intent_answer_from_tables(
            Box::new(FakeInner {
                texts: inner_texts.clone(),
            }),
            &f.bridge,
            key_down.clone(),
            tables,
            Box::new(SetWall(Arc::new(Mutex::new(1_000)))),
        );
        Production {
            provider,
            inner_texts,
            key_down,
            f,
        }
    }

    fn name_of(hero_id: &str) -> String {
        StaticHeroAliases::bundled().display_name(hero_id)
    }

    fn is_thai(text: &str) -> bool {
        text.chars()
            .any(|ch| ('\u{0E00}'..='\u{0E7F}').contains(&ch))
    }

    #[test]
    fn the_embedded_tables_load_without_degradation() {
        let tables = bundled_tables();
        assert_eq!(tables.degraded(), TableDegradation::default());
        assert!(!tables.degraded().aliases && !tables.degraded().carry);
        assert!(StaticHeroAliases::try_bundled().is_ok());
        assert!(StaticCarryTags::try_bundled().is_ok());
    }

    #[test]
    fn a_corrupt_alias_table_degrades_to_no_aliases_and_keeps_the_carry_table() {
        let corrupt =
            StaticHeroAliases::BUNDLED_JSON.replacen("kohbor.voice-hero-aliases/2", "x", 1);
        let tables = load_tables(&corrupt, StaticCarryTags::BUNDLED_JSON);
        assert_eq!(
            tables.degraded(),
            TableDegradation {
                aliases: true,
                carry: false
            }
        );
        let mut p = production(vec![Some(PHANTOM)], tables);
        let _ = ask(&mut p.provider, "PA ฝั่งนู้น BKB แล้ว");
        assert!(p.f.calls.lock().unwrap().starts.is_empty());
        assert_eq!(
            p.inner_texts.lock().unwrap().len(),
            1,
            "falls through to the inner provider"
        );
    }

    #[test]
    fn a_corrupt_carry_table_degrades_to_no_carry_tags_and_keeps_the_aliases() {
        let corrupt = &StaticCarryTags::BUNDLED_JSON[..StaticCarryTags::BUNDLED_JSON.len() / 2];
        let tables = load_tables(StaticHeroAliases::BUNDLED_JSON, corrupt);
        assert_eq!(
            tables.degraded(),
            TableDegradation {
                aliases: false,
                carry: true
            }
        );
        let mut p = production(vec![Some(PHANTOM), Some(STORM)], tables);
        let carry = ask(&mut p.provider, "carry ฝั่งนู้น BKB แล้ว");
        assert_eq!(sentence(&carry), "แครี่ตัวไหน พูดชื่อ");
        let named = ask(&mut p.provider, "PA ฝั่งนู้น BKB แล้ว");
        started_timer_reply(&named, &format!("{} BKB ประมาณ 95 วิ", name_of(PHANTOM)));
        assert_eq!(p.f.calls.lock().unwrap().starts.len(), 1);
    }

    #[test]
    fn two_corrupt_tables_degrade_both_and_never_panic() {
        for (aliases, carry) in [("", ""), ("{", "}"), ("not json", "\u{0}")] {
            let tables = load_tables(aliases, carry);
            assert_eq!(
                tables.degraded(),
                TableDegradation {
                    aliases: true,
                    carry: true
                }
            );
            let mut p = production(vec![Some(PHANTOM)], tables);
            let _ = ask(&mut p.provider, "carry ฝั่งนู้น BKB แล้ว");
            assert!(p.f.calls.lock().unwrap().starts.is_empty());
        }
    }

    #[test]
    fn hero_names_are_the_first_thai_spelling_then_spoken_english_with_spaces_then_the_id() {
        let names = TableHeroNames::new(StaticHeroAliases::bundled());
        for hero in [PHANTOM, STORM, SNIPER, LINA] {
            let name = names.display_name(hero).expect("a name for every hero");
            assert!(is_thai(&name), "{hero}: {name}");
            assert_eq!(name, name_of(hero));
        }
        // A hero with no Thai spelling is named in words, not as the joined matching alias.
        assert_eq!(
            names.display_name("npc_dota_hero_death_prophet"),
            Some("Death Prophet".to_owned())
        );
        assert_eq!(
            names.display_name("npc_dota_hero_base"),
            Some("base".to_owned())
        );
        assert_eq!(
            names.display_name("npc_dota_hero_target_dummy"),
            Some("target dummy".to_owned())
        );
        assert_eq!(
            names.display_name("npc_dota_hero_not_a_hero"),
            Some("not a hero".to_owned())
        );
        let empty = TableHeroNames::new(StaticHeroAliases::default());
        assert_eq!(
            empty.display_name(PHANTOM),
            Some("phantom assassin".to_owned())
        );
    }

    #[test]
    fn the_names_seam_can_be_replaced() {
        struct Fixed;
        impl HeroNames for Fixed {
            fn display_name(&self, _hero_id: &str) -> Option<String> {
                Some("ชื่อทดสอบ".to_owned())
            }
        }
        let f = fixture(vec![Some(PHANTOM)]);
        let key_down = Arc::new(KeyDownClock::new(f.bridge.game_s.clone()));
        key_down.record_press();
        let mut provider = intent_answer_with(
            Box::new(FakeInner {
                texts: Arc::new(Mutex::new(Vec::new())),
            }),
            &f.bridge,
            key_down,
            Box::new(FakeAliases),
            Box::new(NoCarryTags),
            Box::new(Fixed),
            Box::new(SetWall(Arc::new(Mutex::new(0)))),
        );
        started_timer_reply(
            &ask(&mut provider, "PA ฝั่งนู้น BKB แล้ว"),
            "ชื่อทดสอบ BKB ประมาณ 95 วิ",
        );
    }

    #[test]
    fn a_hero_name_with_bkb_now_reaches_the_timer_starter_as_a_user_report() {
        let mut p = production(vec![None, None, Some(PHANTOM)], bundled_tables());
        *p.f.game_s.lock().unwrap() = Some(190);
        p.f.calls.lock().unwrap().start_result = Some(Ok(95));

        let reply = ask(&mut p.provider, "PA ฝั่งนู้น BKB แล้ว");

        started_timer_reply(&reply, &format!("{} BKB ประมาณ 95 วิ", name_of(PHANTOM)));
        assert_eq!(
            p.f.calls.lock().unwrap().starts,
            vec![(2, TimerKindReq::Bkb, 140)],
            "slot 2, BKB, from the key-down second"
        );
        assert!(p.inner_texts.lock().unwrap().is_empty());
        let _ = &p.key_down;
    }

    #[test]
    fn a_hero_without_a_thai_spelling_is_spoken_in_words_not_as_the_joined_alias() {
        const DEATH_PROPHET: &str = "npc_dota_hero_death_prophet";
        let mut p = production(vec![Some(PHANTOM), Some(DEATH_PROPHET)], bundled_tables());

        let reply = ask(&mut p.provider, "death prophet ฝั่งนู้น BKB แล้ว");

        started_timer_reply(&reply, "Death Prophet BKB ประมาณ 95 วิ");
        assert_eq!(
            p.f.calls.lock().unwrap().starts,
            vec![(1, TimerKindReq::Bkb, 140)],
            "matching still goes through the normalized alias"
        );
    }

    #[test]
    fn a_thai_hero_name_with_ult_reaches_the_timer_starter() {
        let mut p = production(vec![Some(PHANTOM), Some(STORM)], bundled_tables());

        let reply = ask(&mut p.provider, "สตอร์มสปิริต ฝั่งนู้น อัลติแล้ว");

        started_timer_reply(&reply, &format!("{} อัลติ ประมาณ 95 วิ", name_of(STORM)));
        assert_eq!(
            p.f.calls.lock().unwrap().starts,
            vec![(1, TimerKindReq::Ult, 140)]
        );
        assert!(p.inner_texts.lock().unwrap().is_empty());
    }

    #[test]
    fn carry_with_exactly_one_known_enemy_carry_resolves_to_that_slot() {
        let mut p = production(
            vec![Some(STORM), Some(PHANTOM), Some(LINA)],
            bundled_tables(),
        );

        let reply = ask(&mut p.provider, "carry ฝั่งนู้น BKB แล้ว");

        started_timer_reply(&reply, &format!("{} BKB ประมาณ 95 วิ", name_of(PHANTOM)));
        assert_eq!(
            p.f.calls.lock().unwrap().starts,
            vec![(1, TimerKindReq::Bkb, 140)]
        );
    }

    #[test]
    fn carry_with_two_known_enemy_carries_asks_back_and_starts_nothing() {
        let mut p = production(vec![Some(SNIPER), Some(PHANTOM)], bundled_tables());

        let reply = ask(&mut p.provider, "carry ฝั่งนู้น BKB แล้ว");

        assert_eq!(
            sentence(&reply),
            format!("{} หรือ {}", name_of(PHANTOM), name_of(SNIPER)),
            "candidates in sorted hero-id order, spoken by display name"
        );
        assert!(p.f.calls.lock().unwrap().starts.is_empty());
        assert!(p.inner_texts.lock().unwrap().is_empty());
    }

    #[test]
    fn carry_with_no_known_enemy_carry_asks_for_a_name() {
        for roster in [vec![Some(STORM), Some(LINA)], vec![None, None], vec![]] {
            let mut p = production(roster, bundled_tables());
            let reply = ask(&mut p.provider, "carry ฝั่งนู้น BKB แล้ว");
            assert_eq!(sentence(&reply), "แครี่ตัวไหน พูดชื่อ");
            assert!(p.f.calls.lock().unwrap().starts.is_empty());
        }
    }

    #[test]
    fn a_collision_alias_asks_back_with_both_heroes_and_starts_nothing() {
        for (alias, first, second) in [
            (
                "es",
                "npc_dota_hero_earth_spirit",
                "npc_dota_hero_earthshaker",
            ),
            ("ss", "npc_dota_hero_shadow_shaman", STORM),
            (
                "void",
                "npc_dota_hero_faceless_void",
                "npc_dota_hero_void_spirit",
            ),
        ] {
            let mut p = production(vec![Some(first), Some(second)], bundled_tables());
            let reply = ask(&mut p.provider, &format!("{alias} ฝั่งนู้น อัลติแล้ว"));
            assert_eq!(
                sentence(&reply),
                format!("{} หรือ {}", name_of(first), name_of(second)),
                "{alias}"
            );
            assert!(p.f.calls.lock().unwrap().starts.is_empty(), "{alias}");
            assert!(p.inner_texts.lock().unwrap().is_empty(), "{alias}");
        }
    }

    #[test]
    fn production_builder_loads_the_embedded_tables() {
        let f = fixture(vec![Some(PHANTOM)]);
        let key_down = Arc::new(KeyDownClock::new(f.bridge.game_s.clone()));
        key_down.record_press();
        let mut provider = production_intent_answer(
            Box::new(FakeInner {
                texts: Arc::new(Mutex::new(Vec::new())),
            }),
            &f.bridge,
            key_down,
            Instant::now(),
        );
        let reply = ask(&mut provider, "PA ฝั่งนู้น BKB แล้ว");
        started_timer_reply(&reply, &format!("{} BKB ประมาณ 95 วิ", name_of(PHANTOM)));
        assert_eq!(f.calls.lock().unwrap().starts.len(), 1);
    }

    #[test]
    fn running_timer_readback_includes_seconds_from_the_wired_bridge() {
        let f = fixture(vec![Some(PHANTOM)]);
        {
            let mut calls = f.calls.lock().unwrap();
            calls.start_result = Some(Err("TIMER_RUNNING".to_owned()));
            calls.remaining_result = Some(42);
        }
        let key_down = Arc::new(KeyDownClock::new(f.bridge.game_s.clone()));
        key_down.record_press();
        let mut provider = intent_answer_with(
            Box::new(FakeInner {
                texts: Arc::new(Mutex::new(Vec::new())),
            }),
            &f.bridge,
            key_down,
            Box::new(FakeAliases),
            Box::new(NoCarryTags),
            Box::new(IdNames),
            Box::new(SetWall(Arc::new(Mutex::new(0)))),
        );
        assert_eq!(
            sentence(&ask(&mut provider, "PA ฝั่งนู้น BKB แล้ว")),
            "npc_dota_hero_phantom_assassin BKB จับอยู่แล้ว เหลือ 42 วิ"
        );
        assert_eq!(
            f.calls.lock().unwrap().remaining,
            vec![(0, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn the_production_source_reads_no_file_and_names_no_localization_or_rights_text() {
        let src = include_str!("intent_wire.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap();
        for bad in [
            "std::fs",
            "File::open",
            "read_to_string",
            "dota_thai",
            "dota_english",
        ] {
            let hits = prod
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .filter(|line| line.contains(bad))
                .count();
            assert_eq!(hits, 0, "{bad}");
        }
    }

    #[test]
    fn the_wall_clock_counts_up_from_the_host_start() {
        let wall = super::MonotonicWall(Instant::now());
        let first = wall.now_ms();
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(
            wall.now_ms() >= first + 20,
            "the undo window needs a clock that advances"
        );
    }
}
