use kohbor_voice::answer::{AnswerProvider, AnswerReply};
use kohbor_voice::intent::{
    parse_intent, AliasTable, AskBackReason, Intent, IntentContext, Outcome, RoleTags, TimerItem,
};
use kohbor_voice::stt::Transcript;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimerKindReq {
    Ult,
    Bkb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartError {
    GameClockUnavailable,
    CooldownUnknown,
    TimerRunning,
    TimerCapReached,
    InvalidEnemySlot,
    /// The strip cannot take a report right now for a reason that is not one of the above
    /// (scoreboard open, roster unknown, ...); the sentence blames none of them.
    Unavailable,
}

pub(crate) trait EnemyRoster: Send {
    /// Read one slot-to-hero snapshot; unknown slots are absent from the returned vector.
    fn known_enemies(&self) -> Vec<(u8, String)>;
}

pub(crate) trait TimerStarter: Send {
    /// Start the report at key-down game time and return the duration actually used.
    fn start_reported(
        &self,
        slot: u8,
        kind: TimerKindReq,
        key_down_game_s: i64,
    ) -> Result<u32, StartError>;
}

pub(crate) trait TimerResetter: Send {
    fn reset(&self, slot: u8, kind: TimerKindReq) -> Result<(), StartError>;
}

pub(crate) trait GameClock: Send {
    /// The game-clock second at which the PTT key went down; the pipeline does not pass it to
    /// AnswerProvider, so S4b must record it at key-down and expose it here. `None` means unknown;
    /// S4b must answer that the clock is unavailable without calling `TimerStarter`.
    fn key_down_game_s(&self) -> Option<i64>;
}

pub(crate) trait HeroNames: Send {
    /// Return the name a spoken reply uses for a hero, or `None` so the caller can use the hero
    /// id as-is. The production names come from the embedded alias table, which is unreviewed and
    /// team-written, so a name is a best effort: nobody has reviewed its spelling or checked how a
    /// voice reads it.
    fn display_name(&self, hero_id: &str) -> Option<String>;
}

pub(crate) trait WallClock: Send {
    /// Return monotonic milliseconds for the undo window.
    fn now_ms(&self) -> u64;
}

pub(crate) const UNDO_WINDOW_MS: u64 = 8_000;

pub(crate) struct IntentAnswerParts {
    pub(crate) inner: Box<dyn AnswerProvider + Send>,
    pub(crate) aliases: Box<dyn AliasTable + Send>,
    pub(crate) role_tags: Box<dyn RoleTags + Send>,
    pub(crate) roster: Box<dyn EnemyRoster + Send>,
    pub(crate) starter: Box<dyn TimerStarter + Send>,
    pub(crate) resetter: Box<dyn TimerResetter + Send>,
    pub(crate) game_clock: Box<dyn GameClock + Send>,
    pub(crate) names: Box<dyn HeroNames + Send>,
    pub(crate) wall: Box<dyn WallClock + Send>,
}

#[derive(Clone, Copy)]
pub(crate) struct LastAction {
    slot: u8,
    kind: TimerKindReq,
    at_ms: u64,
}

pub(crate) struct IntentAnswer {
    parts: IntentAnswerParts,
    last_action: Option<LastAction>,
}

impl IntentAnswer {
    pub(crate) fn new(parts: IntentAnswerParts) -> Self {
        Self {
            parts,
            last_action: None,
        }
    }
}

impl AnswerProvider for IntentAnswer {
    fn answer(&mut self, question: &Transcript, abort: &dyn Fn() -> bool) -> AnswerReply {
        let text = question.text();
        if text.trim().is_empty() {
            return answer_sentence("ไม่ได้ยิน".to_owned());
        }

        let mut enemies = self.parts.roster.known_enemies();
        enemies.sort_by_key(|(slot, _)| *slot);
        let known_enemies = enemies
            .iter()
            .map(|(_, hero_id)| hero_id.clone())
            .collect::<Vec<_>>();
        let outcome = parse_intent(
            text,
            &IntentContext {
                aliases: self.parts.aliases.as_ref(),
                role_tags: self.parts.role_tags.as_ref(),
                known_enemies: &known_enemies,
            },
        );

        match outcome {
            Outcome::Intent(Intent::StartEnemyItemTimer { item, hero_id, .. }) => {
                let kind = match item {
                    TimerItem::Bkb => TimerKindReq::Bkb,
                };
                self.start_timer(&enemies, &hero_id, kind)
            }
            Outcome::Intent(Intent::StartEnemyUltTimer { hero_id, .. }) => {
                self.start_timer(&enemies, &hero_id, TimerKindReq::Ult)
            }
            Outcome::Intent(Intent::Cancel) => self.cancel_last_action(),
            Outcome::AskBack { reason, candidates } => match reason {
                AskBackReason::AmbiguousHero | AskBackReason::AmbiguousCarry => {
                    let names = candidates
                        .iter()
                        .map(|hero_id| self.display_name(hero_id))
                        .collect::<Vec<_>>()
                        .join(" หรือ ");
                    answer_sentence(format!("ไม่แน่ใจว่าหมายถึงตัวไหน {names} พูดชื่ออีกครั้ง"))
                }
                AskBackReason::NoCarryKnown => {
                    answer_sentence("ยังไม่รู้ว่าใครเป็นแครี่ พูดชื่อฮีโร่แทน".to_owned())
                }
            },
            Outcome::NotAnEnemy { hero_id } => {
                answer_sentence(format!("ไม่เห็น {} ฝั่งศัตรู", self.display_name(&hero_id)))
            }
            Outcome::Intent(
                Intent::AskItemAdvice | Intent::AskSituation | Intent::AskManaForCombo,
            )
            | Outcome::NotUnderstood => self.parts.inner.answer(question, abort),
        }
    }
}

impl IntentAnswer {
    fn display_name(&self, hero_id: &str) -> String {
        self.parts
            .names
            .display_name(hero_id)
            .unwrap_or_else(|| hero_id.to_owned())
    }

    fn start_timer(
        &mut self,
        enemies: &[(u8, String)],
        hero_id: &str,
        kind: TimerKindReq,
    ) -> AnswerReply {
        let Some(slot) = enemies
            .iter()
            .find_map(|(slot, candidate)| (candidate == hero_id).then_some(*slot))
        else {
            return answer_sentence(format!("ไม่เห็น {} ฝั่งศัตรู", self.display_name(hero_id)));
        };

        let name = self.display_name(hero_id);
        let Some(key_down_game_s) = self.parts.game_clock.key_down_game_s() else {
            return answer_sentence("ยังไม่รู้เวลาในเกม จับเวลาไม่ได้".to_owned());
        };

        match self
            .parts
            .starter
            .start_reported(slot, kind, key_down_game_s)
        {
            Ok(duration_s) => {
                self.last_action = Some(LastAction {
                    slot,
                    kind,
                    at_ms: self.parts.wall.now_ms(),
                });
                let sentence = match kind {
                    TimerKindReq::Bkb => {
                        format!("เริ่มจับเวลา BKB ของ {name} ประมาณ {duration_s} วินาที")
                    }
                    TimerKindReq::Ult => format!("เริ่มจับเวลาอัลติของ {name} ประมาณ {duration_s} วินาที"),
                };
                answer_sentence(sentence)
            }
            Err(error) => answer_sentence(start_error_sentence(error, kind, &name)),
        }
    }

    fn cancel_last_action(&mut self) -> AnswerReply {
        let Some(last_action) = self.last_action.take() else {
            return answer_sentence("ไม่มีอะไรให้ยกเลิก".to_owned());
        };

        // A clock that went backwards cannot say the action is recent: outside the window.
        let age_ms = match self.parts.wall.now_ms().checked_sub(last_action.at_ms) {
            Some(age_ms) => age_ms,
            None => return answer_sentence("ไม่มีอะไรให้ยกเลิก".to_owned()),
        };
        if age_ms > UNDO_WINDOW_MS {
            return answer_sentence("ไม่มีอะไรให้ยกเลิก".to_owned());
        }

        let sentence = match self
            .parts
            .resetter
            .reset(last_action.slot, last_action.kind)
        {
            Ok(()) => "ยกเลิกแล้ว",
            Err(_) => "ยกเลิกไม่ได้",
        };
        answer_sentence(sentence.to_owned())
    }
}

fn answer_sentence(sentence: String) -> AnswerReply {
    AnswerReply::Answer(kohbor_voice::answer::AnswerText::new(
        "th".to_owned(),
        vec![sentence],
    ))
}

fn start_error_sentence(error: StartError, kind: TimerKindReq, name: &str) -> String {
    match error {
        StartError::GameClockUnavailable => "ยังไม่รู้เวลาในเกม จับเวลาไม่ได้".to_owned(),
        StartError::CooldownUnknown => {
            format!("ยังไม่รู้คูลดาวน์ของ {name} จับเวลาไม่ได้")
        }
        StartError::TimerRunning => {
            // Thai text takes no space before ของ; the Latin BKB keeps one.
            let timer = match kind {
                TimerKindReq::Bkb => "BKB ",
                TimerKindReq::Ult => "อัลติ",
            };
            format!("{timer}ของ {name} กำลังจับเวลาอยู่แล้ว")
        }
        StartError::TimerCapReached => "จับเวลาเต็มแล้ว".to_owned(),
        StartError::InvalidEnemySlot => "หาช่องของศัตรูไม่เจอ".to_owned(),
        StartError::Unavailable => "ตอนนี้จับเวลาไม่ได้".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EnemyRoster, GameClock, HeroNames, IntentAnswer, IntentAnswerParts, StartError,
        TimerKindReq, TimerResetter, TimerStarter, WallClock, UNDO_WINDOW_MS,
    };
    use kohbor_voice::answer::{AnswerProvider, AnswerReply, AnswerState, AnswerText};
    use kohbor_voice::intent::{normalize, AliasTable, HeroId, Role, RoleTags};
    use kohbor_voice::stt::Transcript;
    use std::collections::{HashMap, VecDeque};
    use std::sync::{Arc, Mutex};

    const STORM: &str = "npc_dota_hero_storm_spirit";
    const PHANTOM: &str = "npc_dota_hero_phantom_assassin";
    const JUGGERNAUT: &str = "npc_dota_hero_juggernaut";
    const SNIPER: &str = "npc_dota_hero_sniper";
    const FAKE_A: &str = "npc_dota_hero_fake_a";
    const FAKE_B: &str = "npc_dota_hero_fake_b";

    struct FakeInner {
        shared: Arc<Mutex<InnerState>>,
    }

    #[derive(Default)]
    struct InnerState {
        texts: Vec<String>,
        replies: VecDeque<AnswerReply>,
    }

    impl AnswerProvider for FakeInner {
        fn answer(&mut self, question: &Transcript, _abort: &dyn Fn() -> bool) -> AnswerReply {
            let mut shared = self.shared.lock().unwrap();
            shared.texts.push(question.text().to_owned());
            shared
                .replies
                .pop_front()
                .unwrap_or(AnswerReply::State(AnswerState::Unavailable))
        }
    }

    struct FakeAliases {
        entries: Arc<Mutex<Vec<(String, HeroId)>>>,
    }

    impl FakeAliases {
        fn standard() -> Self {
            let entries = [
                ("storm spirit", STORM),
                ("phantom assassin", PHANTOM),
                ("pa", PHANTOM),
                ("juggernaut", JUGGERNAUT),
                ("sniper", SNIPER),
                ("twinblade", FAKE_A),
                ("twinblade", FAKE_B),
            ]
            .into_iter()
            .map(|(alias, hero_id)| (normalize(alias), hero_id.to_owned()))
            .collect();
            Self {
                entries: Arc::new(Mutex::new(entries)),
            }
        }
    }

    impl AliasTable for FakeAliases {
        fn aliases(&self) -> Vec<(String, HeroId)> {
            self.entries.lock().unwrap().clone()
        }
    }

    struct FakeRoleTags {
        carry_ids: Arc<Mutex<Vec<String>>>,
        checks: Arc<Mutex<Vec<(String, Role)>>>,
    }

    impl RoleTags for FakeRoleTags {
        fn has_role(&self, hero_id: &str, role: Role) -> bool {
            self.checks.lock().unwrap().push((hero_id.to_owned(), role));
            role == Role::Carry
                && self
                    .carry_ids
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|carry_id| carry_id == hero_id)
        }
    }

    struct FakeRoster {
        enemies: Arc<Mutex<Vec<(u8, String)>>>,
        reads: Arc<Mutex<usize>>,
    }

    impl EnemyRoster for FakeRoster {
        fn known_enemies(&self) -> Vec<(u8, String)> {
            *self.reads.lock().unwrap() += 1;
            self.enemies.lock().unwrap().clone()
        }
    }

    struct FakeStarter {
        shared: Arc<Mutex<StarterState>>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct StarterCall {
        slot: u8,
        kind: TimerKindReq,
        key_down_game_s: i64,
    }

    #[derive(Default)]
    struct StarterState {
        calls: Vec<StarterCall>,
        results: VecDeque<Result<u32, StartError>>,
    }

    impl TimerStarter for FakeStarter {
        fn start_reported(
            &self,
            slot: u8,
            kind: TimerKindReq,
            key_down_game_s: i64,
        ) -> Result<u32, StartError> {
            let mut shared = self.shared.lock().unwrap();
            shared.calls.push(StarterCall {
                slot,
                kind,
                key_down_game_s,
            });
            shared.results.pop_front().unwrap_or(Ok(95))
        }
    }

    struct FakeResetter {
        shared: Arc<Mutex<ResetterState>>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct ResetCall {
        slot: u8,
        kind: TimerKindReq,
    }

    #[derive(Default)]
    struct ResetterState {
        calls: Vec<ResetCall>,
        results: VecDeque<Result<(), StartError>>,
    }

    impl TimerResetter for FakeResetter {
        fn reset(&self, slot: u8, kind: TimerKindReq) -> Result<(), StartError> {
            let mut shared = self.shared.lock().unwrap();
            shared.calls.push(ResetCall { slot, kind });
            shared.results.pop_front().unwrap_or(Ok(()))
        }
    }

    struct FakeClock {
        second: Arc<Mutex<Option<i64>>>,
        after_read: Arc<Mutex<Option<Option<i64>>>>,
        reads: Arc<Mutex<usize>>,
    }

    impl FakeClock {
        fn set(&self, second: Option<i64>) {
            *self.second.lock().unwrap() = second;
        }

        fn set_after_next_read(&self, second: Option<i64>) {
            *self.after_read.lock().unwrap() = Some(second);
        }
    }

    impl GameClock for FakeClock {
        fn key_down_game_s(&self) -> Option<i64> {
            *self.reads.lock().unwrap() += 1;
            let second = *self.second.lock().unwrap();
            if let Some(next) = self.after_read.lock().unwrap().take() {
                *self.second.lock().unwrap() = next;
            }
            second
        }
    }

    struct FakeNames {
        names: Arc<Mutex<HashMap<String, String>>>,
    }

    impl HeroNames for FakeNames {
        fn display_name(&self, hero_id: &str) -> Option<String> {
            self.names.lock().unwrap().get(hero_id).cloned()
        }
    }

    struct FakeWall {
        now_ms: Arc<Mutex<u64>>,
        reads: Arc<Mutex<usize>>,
    }

    impl FakeWall {
        fn set(&self, now_ms: u64) {
            *self.now_ms.lock().unwrap() = now_ms;
        }
    }

    impl WallClock for FakeWall {
        fn now_ms(&self) -> u64 {
            *self.reads.lock().unwrap() += 1;
            *self.now_ms.lock().unwrap()
        }
    }

    struct Harness {
        provider: IntentAnswer,
        inner: Arc<Mutex<InnerState>>,
        roster_reads: Arc<Mutex<usize>>,
        starter: Arc<Mutex<StarterState>>,
        resetter: Arc<Mutex<ResetterState>>,
        carry_ids: Arc<Mutex<Vec<String>>>,
        role_checks: Arc<Mutex<Vec<(String, Role)>>>,
        clock: FakeClock,
        wall: FakeWall,
    }

    impl Harness {
        fn new(enemies: &[(u8, &str)]) -> Self {
            let inner = Arc::new(Mutex::new(InnerState::default()));
            let roster_reads = Arc::new(Mutex::new(0));
            let starter = Arc::new(Mutex::new(StarterState::default()));
            let resetter = Arc::new(Mutex::new(ResetterState::default()));
            let carry_ids = Arc::new(Mutex::new(vec![PHANTOM.to_owned()]));
            let role_checks = Arc::new(Mutex::new(Vec::new()));
            let clock = FakeClock {
                second: Arc::new(Mutex::new(Some(123))),
                after_read: Arc::new(Mutex::new(None)),
                reads: Arc::new(Mutex::new(0)),
            };
            let wall = FakeWall {
                now_ms: Arc::new(Mutex::new(100)),
                reads: Arc::new(Mutex::new(0)),
            };
            let names = [
                (STORM, "Storm Spirit"),
                (PHANTOM, "Phantom Assassin"),
                (JUGGERNAUT, "Juggernaut"),
                (SNIPER, "Sniper"),
                (FAKE_A, "Twin A"),
            ]
            .into_iter()
            .map(|(hero_id, name)| (hero_id.to_owned(), name.to_owned()))
            .collect();
            let provider = IntentAnswer::new(IntentAnswerParts {
                inner: Box::new(FakeInner {
                    shared: inner.clone(),
                }),
                aliases: Box::new(FakeAliases::standard()),
                role_tags: Box::new(FakeRoleTags {
                    carry_ids: carry_ids.clone(),
                    checks: role_checks.clone(),
                }),
                roster: Box::new(FakeRoster {
                    enemies: Arc::new(Mutex::new(
                        enemies
                            .iter()
                            .map(|(slot, hero_id)| (*slot, (*hero_id).to_owned()))
                            .collect(),
                    )),
                    reads: roster_reads.clone(),
                }),
                starter: Box::new(FakeStarter {
                    shared: starter.clone(),
                }),
                resetter: Box::new(FakeResetter {
                    shared: resetter.clone(),
                }),
                game_clock: Box::new(FakeClock {
                    second: clock.second.clone(),
                    after_read: clock.after_read.clone(),
                    reads: clock.reads.clone(),
                }),
                names: Box::new(FakeNames {
                    names: Arc::new(Mutex::new(names)),
                }),
                wall: Box::new(FakeWall {
                    now_ms: wall.now_ms.clone(),
                    reads: wall.reads.clone(),
                }),
            });
            Self {
                provider,
                inner,
                roster_reads,
                starter,
                resetter,
                carry_ids,
                role_checks,
                clock,
                wall,
            }
        }

        fn answer(&mut self, text: &str) -> AnswerReply {
            let transcript = Transcript::new(text.to_owned());
            self.provider.answer(&transcript, &|| false)
        }

        fn set_carries(&self, hero_ids: &[&str]) {
            *self.carry_ids.lock().unwrap() = hero_ids
                .iter()
                .map(|hero_id| (*hero_id).to_owned())
                .collect();
        }

        fn push_start_result(&self, result: Result<u32, StartError>) {
            self.starter.lock().unwrap().results.push_back(result);
        }

        fn push_reset_result(&self, result: Result<(), StartError>) {
            self.resetter.lock().unwrap().results.push_back(result);
        }

        fn push_inner_reply(&self, reply: AnswerReply) {
            self.inner.lock().unwrap().replies.push_back(reply);
        }

        fn inner_texts(&self) -> Vec<String> {
            self.inner.lock().unwrap().texts.clone()
        }

        fn starter_calls(&self) -> Vec<StarterCall> {
            self.starter.lock().unwrap().calls.clone()
        }

        fn resetter_calls(&self) -> Vec<ResetCall> {
            self.resetter.lock().unwrap().calls.clone()
        }

        fn roster_reads(&self) -> usize {
            *self.roster_reads.lock().unwrap()
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum ReplyView {
        Answer(String, Vec<String>),
        State(AnswerState),
    }

    fn reply_view(reply: &AnswerReply) -> ReplyView {
        match reply {
            AnswerReply::Answer(answer) => {
                ReplyView::Answer(answer.language().to_owned(), answer.clauses().to_vec())
            }
            AnswerReply::State(state) => ReplyView::State(*state),
        }
    }

    fn assert_thai_answer(reply: &AnswerReply, sentence: &str) {
        assert_eq!(
            reply_view(reply),
            ReplyView::Answer("th".to_owned(), vec![sentence.to_owned()])
        );
    }

    fn start_call(slot: u8, kind: TimerKindReq, game_s: i64) -> StarterCall {
        StarterCall {
            slot,
            kind,
            key_down_game_s: game_s,
        }
    }

    fn reset_call(slot: u8, kind: TimerKindReq) -> ResetCall {
        ResetCall { slot, kind }
    }

    #[test]
    fn empty_and_whitespace_transcripts_say_not_heard_without_delegation() {
        for text in ["", " \n\t  "] {
            let mut harness = Harness::new(&[]);
            let reply = harness.answer(text);
            assert_thai_answer(&reply, "ไม่ได้ยิน");
            assert!(harness.inner_texts().is_empty());
            assert!(harness.starter_calls().is_empty());
            assert_eq!(harness.roster_reads(), 0);
        }
    }

    #[test]
    fn named_ultimate_starts_once_and_reads_back_the_returned_duration() {
        let mut harness = Harness::new(&[(4, STORM)]);
        harness.push_start_result(Ok(117));

        let reply = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");

        assert_thai_answer(&reply, "เริ่มจับเวลาอัลติของ Storm Spirit ประมาณ 117 วินาที");
        assert_eq!(
            harness.starter_calls(),
            vec![start_call(4, TimerKindReq::Ult, 123)]
        );
        assert_eq!(harness.roster_reads(), 1);
        assert_eq!(*harness.wall.reads.lock().unwrap(), 1);
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn named_bkb_starts_the_bkb_timer_and_reads_back_the_returned_duration() {
        let mut harness = Harness::new(&[(4, STORM), (1, PHANTOM)]);
        harness.push_start_result(Ok(93));

        let reply = harness.answer("PA ฝั่งนู้น BKB แล้ว");

        assert_thai_answer(&reply, "เริ่มจับเวลา BKB ของ Phantom Assassin ประมาณ 93 วินาที");
        assert_eq!(
            harness.starter_calls(),
            vec![start_call(1, TimerKindReq::Bkb, 123)]
        );
        assert_eq!(harness.roster_reads(), 1);
    }

    #[test]
    fn a_named_hero_absent_from_the_roster_is_not_started() {
        let mut harness = Harness::new(&[(2, STORM)]);

        let reply = harness.answer("Phantom Assassin ฝั่งนู้น อัลติแล้ว");

        assert_thai_answer(&reply, "ไม่เห็น Phantom Assassin ฝั่งศัตรู");
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
        assert_eq!(harness.roster_reads(), 1);
    }

    #[test]
    fn missing_key_down_game_clock_does_not_call_the_starter() {
        let mut harness = Harness::new(&[(0, STORM)]);
        harness.clock.set(None);

        let reply = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");

        assert_thai_answer(&reply, "ยังไม่รู้เวลาในเกม จับเวลาไม่ได้");
        assert!(harness.starter_calls().is_empty());
        assert_eq!(*harness.clock.reads.lock().unwrap(), 1);
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn every_start_error_maps_to_its_fixed_sentence_and_is_not_retried() {
        let cases = [
            (
                "Storm Spirit ฝั่งนู้น อัลติแล้ว",
                StartError::GameClockUnavailable,
                "ยังไม่รู้เวลาในเกม จับเวลาไม่ได้",
            ),
            (
                "Storm Spirit ฝั่งนู้น อัลติแล้ว",
                StartError::CooldownUnknown,
                "ยังไม่รู้คูลดาวน์ของ Storm Spirit จับเวลาไม่ได้",
            ),
            (
                "Storm Spirit ฝั่งนู้น อัลติแล้ว",
                StartError::TimerRunning,
                "อัลติของ Storm Spirit กำลังจับเวลาอยู่แล้ว",
            ),
            (
                "PA ฝั่งนู้น BKB แล้ว",
                StartError::TimerRunning,
                "BKB ของ Phantom Assassin กำลังจับเวลาอยู่แล้ว",
            ),
            (
                "Storm Spirit ฝั่งนู้น อัลติแล้ว",
                StartError::TimerCapReached,
                "จับเวลาเต็มแล้ว",
            ),
            (
                "Storm Spirit ฝั่งนู้น อัลติแล้ว",
                StartError::InvalidEnemySlot,
                "หาช่องของศัตรูไม่เจอ",
            ),
        ];

        for (utterance, error, expected) in cases {
            let mut harness = Harness::new(&[(0, STORM), (1, PHANTOM)]);
            harness.push_start_result(Err(error));
            let reply = harness.answer(utterance);
            assert_thai_answer(&reply, expected);
            assert_eq!(harness.starter_calls().len(), 1);
            assert!(harness.inner_texts().is_empty());
            assert_eq!(*harness.wall.reads.lock().unwrap(), 0);
        }
    }

    #[test]
    fn carry_resolves_only_to_the_one_known_tagged_enemy_and_uses_its_slot() {
        let mut harness = Harness::new(&[(4, SNIPER), (2, PHANTOM), (0, STORM)]);
        harness.set_carries(&[PHANTOM]);
        harness.push_start_result(Ok(95));

        let reply = harness.answer("carry ฝั่งนู้น BKB แล้ว");

        assert_thai_answer(&reply, "เริ่มจับเวลา BKB ของ Phantom Assassin ประมาณ 95 วินาที");
        assert_eq!(
            harness.starter_calls(),
            vec![start_call(2, TimerKindReq::Bkb, 123)]
        );
        assert_eq!(harness.roster_reads(), 1);
        assert_eq!(
            *harness.role_checks.lock().unwrap(),
            vec![
                (PHANTOM.to_owned(), Role::Carry),
                (SNIPER.to_owned(), Role::Carry),
                (STORM.to_owned(), Role::Carry),
            ]
        );
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn ambiguous_hero_lists_sorted_names_and_uses_the_id_when_a_name_is_missing() {
        let mut harness = Harness::new(&[(0, FAKE_B), (1, FAKE_A)]);

        let reply = harness.answer("Twinblada ฝั่งนู้น อัลติแล้ว");

        assert_thai_answer(
            &reply,
            "ไม่แน่ใจว่าหมายถึงตัวไหน Twin A หรือ npc_dota_hero_fake_b พูดชื่ออีกครั้ง",
        );
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn ambiguous_carry_lists_every_candidate_in_sorted_order() {
        let mut harness = Harness::new(&[(2, STORM), (1, PHANTOM)]);
        harness.set_carries(&[STORM, PHANTOM]);

        let reply = harness.answer("carry ฝั่งนู้น BKB แล้ว");

        assert_thai_answer(
            &reply,
            "ไม่แน่ใจว่าหมายถึงตัวไหน Phantom Assassin หรือ Storm Spirit พูดชื่ออีกครั้ง",
        );
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn no_known_carry_asks_the_player_to_name_a_hero() {
        let mut harness = Harness::new(&[(0, STORM)]);
        harness.set_carries(&[]);

        let reply = harness.answer("carry ฝั่งนู้น BKB แล้ว");

        assert_thai_answer(&reply, "ยังไม่รู้ว่าใครเป็นแครี่ พูดชื่อฮีโร่แทน");
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn cancel_within_the_undo_window_resets_the_last_timer_once() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.wall.set(0);
        harness.push_start_result(Ok(95));
        let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        harness.wall.set(UNDO_WINDOW_MS - 1);

        let reply = harness.answer("ยกเลิก");

        assert_thai_answer(&reply, "ยกเลิกแล้ว");
        assert_eq!(
            harness.resetter_calls(),
            vec![reset_call(3, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn cancel_at_exactly_the_undo_window_boundary_is_allowed() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.wall.set(0);
        let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        harness.wall.set(UNDO_WINDOW_MS);

        let reply = harness.answer("ไม่ใช่");

        assert_thai_answer(&reply, "ยกเลิกแล้ว");
        assert_eq!(
            harness.resetter_calls(),
            vec![reset_call(3, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn cancel_after_the_undo_window_does_not_reset_a_stale_timer() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.wall.set(0);
        let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        harness.wall.set(UNDO_WINDOW_MS + 1);

        let reply = harness.answer("ยกเลิก");

        assert_thai_answer(&reply, "ไม่มีอะไรให้ยกเลิก");
        assert!(harness.resetter_calls().is_empty());
        assert_eq!(*harness.wall.reads.lock().unwrap(), 2);
    }

    #[test]
    fn cancel_without_a_previous_action_has_nothing_to_reset() {
        let mut harness = Harness::new(&[]);

        let reply = harness.answer("ยกเลิก");

        assert_thai_answer(&reply, "ไม่มีอะไรให้ยกเลิก");
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn failed_start_does_not_create_an_action_for_cancel() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.push_start_result(Err(StartError::CooldownUnknown));
        let failed = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_thai_answer(&failed, "ยังไม่รู้คูลดาวน์ของ Phantom Assassin จับเวลาไม่ได้");

        let reply = harness.answer("ยกเลิก");

        assert_thai_answer(&reply, "ไม่มีอะไรให้ยกเลิก");
        assert_eq!(harness.starter_calls().len(), 1);
        assert!(harness.resetter_calls().is_empty());
    }

    #[test]
    fn reset_failure_is_reported_and_still_clears_the_undo_action() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        harness.push_reset_result(Err(StartError::InvalidEnemySlot));

        let failed_reset = harness.answer("ยกเลิก");
        let second_cancel = harness.answer("ยกเลิก");

        assert_thai_answer(&failed_reset, "ยกเลิกไม่ได้");
        assert_thai_answer(&second_cancel, "ไม่มีอะไรให้ยกเลิก");
        assert_eq!(
            harness.resetter_calls(),
            vec![reset_call(3, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn a_second_cancel_after_success_does_not_reset_again() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");

        let first = harness.answer("ยกเลิก");
        let second = harness.answer("ยกเลิก");

        assert_thai_answer(&first, "ยกเลิกแล้ว");
        assert_thai_answer(&second, "ไม่มีอะไรให้ยกเลิก");
        assert_eq!(
            harness.resetter_calls(),
            vec![reset_call(3, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn a_new_successful_start_replaces_the_previous_undo_action() {
        let mut harness = Harness::new(&[(0, STORM), (4, PHANTOM)]);
        harness.wall.set(100);
        let _ = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");
        harness.wall.set(200);
        let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        harness.wall.set(200 + UNDO_WINDOW_MS);

        let reply = harness.answer("ยกเลิก");

        assert_thai_answer(&reply, "ยกเลิกแล้ว");
        assert_eq!(
            harness.resetter_calls(),
            vec![reset_call(4, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn a_failed_start_leaves_the_previous_undo_action_unchanged() {
        let mut harness = Harness::new(&[(0, STORM), (4, PHANTOM)]);
        harness.wall.set(100);
        let _ = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");
        harness.wall.set(200);
        harness.push_start_result(Err(StartError::TimerRunning));
        let failed = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_thai_answer(&failed, "BKB ของ Phantom Assassin กำลังจับเวลาอยู่แล้ว");
        harness.wall.set(100 + UNDO_WINDOW_MS);

        let reply = harness.answer("ยกเลิก");

        assert_thai_answer(&reply, "ยกเลิกแล้ว");
        assert_eq!(
            harness.starter_calls(),
            vec![
                start_call(0, TimerKindReq::Ult, 123),
                start_call(4, TimerKindReq::Bkb, 123),
            ]
        );
        assert_eq!(
            harness.resetter_calls(),
            vec![reset_call(0, TimerKindReq::Ult)]
        );
        // One wall read for the successful start and one for the cancel; the failed start reads none.
        assert_eq!(*harness.wall.reads.lock().unwrap(), 2);
    }

    #[test]
    fn starter_receives_the_key_down_second_even_if_the_clock_changes_after_read() {
        let mut harness = Harness::new(&[(0, STORM)]);
        harness.clock.set(Some(123));
        harness.clock.set_after_next_read(Some(999));
        harness.push_start_result(Ok(117));

        let reply = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");

        assert_thai_answer(&reply, "เริ่มจับเวลาอัลติของ Storm Spirit ประมาณ 117 วินาที");
        assert_eq!(
            harness.starter_calls(),
            vec![start_call(0, TimerKindReq::Ult, 123)]
        );
        assert_eq!(*harness.clock.second.lock().unwrap(), Some(999));
        assert_eq!(*harness.clock.reads.lock().unwrap(), 1);
    }

    #[test]
    fn read_only_intents_delegate_once_and_return_the_inner_reply_unchanged() {
        let cases = [
            (
                "  ออกอะไรดี  ",
                AnswerReply::Answer(AnswerText::new(
                    "en".to_owned(),
                    vec!["inner answer".to_owned(), "second clause".to_owned()],
                )),
            ),
            (
                "วิเคราะห์สถานการณ์",
                AnswerReply::Answer(AnswerText::new(
                    "th".to_owned(),
                    vec!["คำตอบจาก inner".to_owned()],
                )),
            ),
            ("มานาพอคอมโบไหม", AnswerReply::State(AnswerState::Timeout)),
        ];

        for (utterance, scripted_reply) in cases {
            let mut harness = Harness::new(&[]);
            let expected = reply_view(&scripted_reply);
            harness.push_inner_reply(scripted_reply);

            let reply = harness.answer(utterance);

            assert_eq!(reply_view(&reply), expected);
            assert_eq!(harness.inner_texts(), vec![utterance.to_owned()]);
            assert!(harness.starter_calls().is_empty());
            assert!(harness.resetter_calls().is_empty());
            assert_eq!(harness.roster_reads(), 1);
        }
    }

    #[test]
    fn not_understood_delegates_once_with_the_original_untrimmed_text() {
        let mut harness = Harness::new(&[]);
        harness.push_inner_reply(AnswerReply::State(AnswerState::MissingModel));
        let utterance = "  คำถามที่ไม่อยู่ในไวยากรณ์  ";

        let reply = harness.answer(utterance);

        assert_eq!(
            reply_view(&reply),
            ReplyView::State(AnswerState::MissingModel)
        );
        assert_eq!(harness.inner_texts(), vec![utterance.to_owned()]);
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert_eq!(harness.roster_reads(), 1);
    }

    #[test]
    fn identical_input_sequences_with_identical_fakes_return_identical_replies() {
        fn run_sequence() -> (Vec<ReplyView>, Vec<StarterCall>, Vec<ResetCall>) {
            let mut harness = Harness::new(&[(0, STORM)]);
            harness.push_inner_reply(AnswerReply::Answer(AnswerText::new(
                "th".to_owned(),
                vec!["คำตอบเหมือนกัน".to_owned()],
            )));
            let replies = [
                harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว"),
                harness.answer("ออกอะไรดี"),
                harness.answer("ยกเลิก"),
            ]
            .iter()
            .map(reply_view)
            .collect();
            (replies, harness.starter_calls(), harness.resetter_calls())
        }

        assert_eq!(run_sequence(), run_sequence());
    }

    #[test]
    fn local_voice_answer_has_no_risk_vision_io_or_logging_dependency() {
        let source = include_str!("intent_answer.rs");
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("intent answer module has a test marker");
        for forbidden in [
            concat!("risk_", "admission"),
            concat!("kohbor_", "vision"),
            concat!("kohbor_", "risk"),
            concat!("kohbor_", "gsi"),
            concat!("std::", "fs"),
            concat!("std::", "net"),
            "reqwest",
            concat!("println", "!"),
            concat!("eprintln", "!"),
            concat!("log", "_"),
            "tracing",
        ] {
            assert!(
                !production.contains(forbidden),
                "intent answer production source must not reference {forbidden}"
            );
        }
        let risk_admission = include_str!("../risk_admission.rs");
        assert!(
            !risk_admission.contains(concat!("intent_", "answer")),
            "risk admission must not depend on the voice intent answer"
        );
        let risk_test_cue = include_str!("../risk_test_cue.rs");
        assert!(
            !risk_test_cue.contains(concat!("intent_", "answer")),
            "risk test cue must not depend on the voice intent answer"
        );
    }

    #[test]
    fn cancel_with_a_wall_clock_that_went_backwards_is_outside_the_window() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.wall.set(10_000);
        let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        harness.wall.set(9_000);

        let reply = harness.answer("ยกเลิก");

        assert_thai_answer(&reply, "ไม่มีอะไรให้ยกเลิก");
        assert!(
            harness.resetter_calls().is_empty(),
            "a clock that moved backwards must not count as inside the undo window"
        );
        let again = harness.answer("ยกเลิก");
        assert_thai_answer(&again, "ไม่มีอะไรให้ยกเลิก");
        assert!(harness.resetter_calls().is_empty());
    }

    #[test]
    fn an_unavailable_timer_says_so_and_leaves_nothing_to_cancel() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.push_start_result(Err(StartError::Unavailable));

        let reply = harness.answer("PA ฝั่งนู้น BKB แล้ว");

        assert_thai_answer(&reply, "ตอนนี้จับเวลาไม่ได้");
        let cancel = harness.answer("ยกเลิก");
        assert_thai_answer(&cancel, "ไม่มีอะไรให้ยกเลิก");
        assert!(harness.resetter_calls().is_empty());
    }
}
