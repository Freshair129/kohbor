//! Wiring of `IntentAnswer` into the voice host (slice S4b). Everything the spoken commands
//! need from the app arrives through one `TimerBridge` of closures, so this module has no Tauri
//! type and can be tested without a window.
//!
//! What a spoken report is: a user report. It starts an estimated timer and is never an
//! observation, never an input to hero identification, risk or vision.
//!
//! Seams left open on purpose (owner decisions, not defaults):
//! - `NoAliases`: no hero alias table is loaded (the Valve-derived table is unreviewed and its
//!   rights review is the owner's), so a hero name in a command is not understood and the
//!   question goes to the inner provider as before.
//! - `NoCarryTags`: no carry tag table is loaded, so "carry" stays unresolved and the reply asks
//!   for the hero's name.
//! - `HeroIdNames`: no Thai display-name source exists in Rust, so replies say the hero id.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use kohbor_voice::answer::AnswerProvider;
use kohbor_voice::intent::{AliasTable, HeroId, Role, RoleTags};

use super::intent_answer::{
    EnemyRoster, GameClock, HeroNames, IntentAnswer, IntentAnswerParts, StartError, TimerKindReq,
    TimerResetter, TimerStarter, WallClock,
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

/// Everything the spoken commands read or change in the app.
#[derive(Clone)]
pub(crate) struct TimerBridge {
    pub(crate) roster: RosterFn,
    pub(crate) start: StartFn,
    pub(crate) reset: ResetFn,
    pub(crate) game_s: GameSecondFn,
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

/// No alias table: no hero name is understood (see the module note).
pub(crate) struct NoAliases;

impl AliasTable for NoAliases {
    fn aliases(&self) -> Vec<(String, HeroId)> {
        Vec::new()
    }
}

/// No carry tags: "carry" never resolves to a hero (see the module note).
pub(crate) struct NoCarryTags;

impl RoleTags for NoCarryTags {
    fn has_role(&self, _hero_id: &str, _role: Role) -> bool {
        false
    }
}

/// No display-name source: the caller says the hero id.
pub(crate) struct HeroIdNames;

impl HeroNames for HeroIdNames {
    fn display_name(&self, _hero_id: &str) -> Option<String> {
        None
    }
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
        names: Box::new(HeroIdNames),
        wall,
    })
}

/// The production build: the unreviewed seams stay closed.
pub(crate) fn production_intent_answer(
    inner: Box<dyn AnswerProvider + Send>,
    bridge: &TimerBridge,
    key_down: Arc<KeyDownClock>,
    origin: Instant,
) -> IntentAnswer {
    intent_answer_with(
        inner,
        bridge,
        key_down,
        Box::new(NoAliases),
        Box::new(NoCarryTags),
        Box::new(MonotonicWall(origin)),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        intent_answer_with, known_enemies_from_snapshot, map_timer_error, production_intent_answer,
        timer_kind, HeroIdNames, KeyDownClock, NoAliases, NoCarryTags, TimerBridge,
    };
    use crate::enemy_timers::TimerKind;
    use crate::voice::intent_answer::{
        HeroNames, StartError, TimerKindReq, TimerResetter, TimerStarter, WallClock,
    };
    use kohbor_voice::answer::{AnswerProvider, AnswerReply, AnswerState, AnswerText};
    use kohbor_voice::intent::{normalize, AliasTable, HeroId, Role, RoleTags};
    use kohbor_voice::stt::Transcript;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    const PHANTOM: &str = "npc_dota_hero_phantom_assassin";
    const STORM: &str = "npc_dota_hero_storm_spirit";

    #[derive(Default)]
    struct Calls {
        starts: Vec<(u8, TimerKindReq, i64)>,
        resets: Vec<(u8, TimerKindReq)>,
        start_result: Option<Result<u32, String>>,
        reset_result: Option<Result<(), String>>,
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
        let (start_calls, reset_calls, clock, roster_read) =
            (calls.clone(), calls.clone(), game_s.clone(), roster.clone());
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
    fn the_unreviewed_seams_stay_closed() {
        assert!(NoAliases.aliases().is_empty());
        for hero in [PHANTOM, STORM, "npc_dota_hero_sniper"] {
            assert!(!NoCarryTags.has_role(hero, Role::Carry), "{hero}");
            assert_eq!(HeroIdNames.display_name(hero), None, "{hero}");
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
                Box::new(SetWall(wall.clone())),
            )
        } else {
            production_intent_answer(
                Box::new(FakeInner {
                    texts: inner_texts.clone(),
                }),
                &f.bridge,
                key_down.clone(),
                Instant::now(),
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

        assert_eq!(
            sentence(&reply),
            format!("เริ่มจับเวลา BKB ของ {PHANTOM} ประมาณ 95 วินาที"),
            "no display-name source: the reply says the hero id"
        );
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
    fn carry_stays_unresolved_and_asks_for_a_name() {
        let mut b = built(vec![Some(PHANTOM), Some(STORM)], false);
        b.key_down.record_press();

        let reply = ask(&mut b.provider, "carry ฝั่งนู้น BKB แล้ว");

        assert_eq!(sentence(&reply), "ยังไม่รู้ว่าใครเป็นแครี่ พูดชื่อฮีโร่แทน");
        assert!(b.f.calls.lock().unwrap().starts.is_empty());
        assert!(b.inner_texts.lock().unwrap().is_empty());
    }

    #[test]
    fn until_an_alias_table_is_loaded_a_hero_name_goes_to_the_inner_provider() {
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
