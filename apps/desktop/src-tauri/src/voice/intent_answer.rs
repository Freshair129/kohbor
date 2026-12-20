use kohbor_voice::answer::{AnswerProvider, AnswerReply};
use kohbor_voice::intent::{
    parse_intent, resolve_hero_name, AliasTable, AskBackReason, HeroNameOutcome, Intent,
    IntentContext, Outcome, PendingCommand, RoleTags, TimerItem,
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

pub(crate) const UNDO_HINT_STARTS: u32 = 3;
pub(crate) const ASK_BACK_WINDOW_MS: u64 = 8_000;

pub(crate) trait TimerRemaining: Send {
    /// Seconds left on the running timer of this slot and kind.
    /// `None` when it is not running or not known.
    fn remaining_s(&self, slot: u8, kind: TimerKindReq) -> Option<u32>;
}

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
    pub(crate) remaining: Box<dyn TimerRemaining + Send>,
}

#[derive(Clone, Copy)]
pub(crate) struct LastAction {
    slot: u8,
    kind: TimerKindReq,
    at_ms: u64,
}

#[derive(Clone, Copy)]
struct PendingAskBack {
    kind: TimerKindReq,
    key_down_game_s: Option<i64>,
    at_ms: u64,
}

enum TurnRoute {
    Parsed(Outcome),
    PendingName {
        pending: PendingAskBack,
        resolution: HeroNameOutcome,
    },
}

pub(crate) struct IntentAnswer {
    parts: IntentAnswerParts,
    last_action: Option<LastAction>,
    pending_ask_back: Option<PendingAskBack>,
    successful_starts: u32,
}

impl IntentAnswer {
    pub(crate) fn new(parts: IntentAnswerParts) -> Self {
        Self {
            parts,
            last_action: None,
            pending_ask_back: None,
            successful_starts: 0,
        }
    }
}

impl AnswerProvider for IntentAnswer {
    fn answer(&mut self, question: &Transcript, abort: &dyn Fn() -> bool) -> AnswerReply {
        let text = question.text();
        if text.trim().is_empty() {
            return answer_sentence("ไม่ได้ยิน".to_owned());
        }

        let pending_ask_back = self.pending_ask_back.take();
        let mut enemies = self.parts.roster.known_enemies();
        enemies.sort_by_key(|(slot, _)| *slot);
        let known_enemies = enemies
            .iter()
            .map(|(_, hero_id)| hero_id.clone())
            .collect::<Vec<_>>();
        let route = {
            let context = IntentContext {
                aliases: self.parts.aliases.as_ref(),
                role_tags: self.parts.role_tags.as_ref(),
                known_enemies: &known_enemies,
            };
            match parse_intent(text, &context) {
                Outcome::NotUnderstood => match pending_ask_back {
                    Some(pending) => {
                        let now_ms = self.parts.wall.now_ms();
                        match now_ms.checked_sub(pending.at_ms) {
                            Some(age_ms) if age_ms <= ASK_BACK_WINDOW_MS => {
                                TurnRoute::PendingName {
                                    pending,
                                    resolution: resolve_hero_name(text, &context),
                                }
                            }
                            _ => TurnRoute::Parsed(Outcome::NotUnderstood),
                        }
                    }
                    None => TurnRoute::Parsed(Outcome::NotUnderstood),
                },
                outcome => TurnRoute::Parsed(outcome),
            }
        };

        match route {
            TurnRoute::PendingName {
                pending,
                resolution,
            } => self.answer_pending_name(pending, resolution, &enemies, question, abort),
            TurnRoute::Parsed(outcome) => self.answer_outcome(outcome, &enemies, question, abort),
        }
    }
}

impl IntentAnswer {
    fn answer_outcome(
        &mut self,
        outcome: Outcome,
        enemies: &[(u8, String)],
        question: &Transcript,
        abort: &dyn Fn() -> bool,
    ) -> AnswerReply {
        match outcome {
            Outcome::Intent(Intent::StartEnemyItemTimer { item, hero_id, .. }) => {
                let kind = match item {
                    TimerItem::Bkb => TimerKindReq::Bkb,
                };
                self.start_timer(enemies, &hero_id, kind)
            }
            Outcome::Intent(Intent::StartEnemyUltTimer { hero_id, .. }) => {
                self.start_timer(enemies, &hero_id, TimerKindReq::Ult)
            }
            Outcome::Intent(Intent::Cancel) => self.cancel_last_action(),
            Outcome::AskBack {
                reason,
                candidates,
                command,
            } => {
                self.pending_ask_back = Some(PendingAskBack {
                    kind: timer_kind_for_command(command),
                    key_down_game_s: self.parts.game_clock.key_down_game_s(),
                    at_ms: self.parts.wall.now_ms(),
                });
                self.ask_back_sentence(reason, &candidates)
            }
            Outcome::NotAnEnemy { hero_id } => {
                answer_sentence(format!("ไม่เห็น {} ฝั่งศัตรู", self.display_name(&hero_id)))
            }
            Outcome::Intent(
                Intent::AskItemAdvice | Intent::AskSituation | Intent::AskManaForCombo,
            )
            | Outcome::NotUnderstood => self.parts.inner.answer(question, abort),
        }
    }

    fn answer_pending_name(
        &mut self,
        pending: PendingAskBack,
        resolution: HeroNameOutcome,
        enemies: &[(u8, String)],
        question: &Transcript,
        abort: &dyn Fn() -> bool,
    ) -> AnswerReply {
        match resolution {
            HeroNameOutcome::Enemy(hero_id) => {
                self.start_timer_at(enemies, &hero_id, pending.kind, pending.key_down_game_s)
            }
            HeroNameOutcome::NotAnEnemy(hero_id) => {
                answer_sentence(format!("ไม่เห็น {} ฝั่งศัตรู", self.display_name(&hero_id)))
            }
            HeroNameOutcome::Ambiguous(_) => answer_sentence("ลองพูดชื่อเต็ม".to_owned()),
            HeroNameOutcome::NotAHeroName => self.parts.inner.answer(question, abort),
        }
    }

    fn ask_back_sentence(&self, reason: AskBackReason, candidates: &[String]) -> AnswerReply {
        match reason {
            AskBackReason::AmbiguousHero | AskBackReason::AmbiguousCarry => {
                let names = candidates
                    .iter()
                    .map(|hero_id| self.display_name(hero_id))
                    .collect::<Vec<_>>()
                    .join(" หรือ ");
                answer_sentence(names)
            }
            AskBackReason::NoCarryKnown => answer_sentence("แครี่ตัวไหน พูดชื่อ".to_owned()),
        }
    }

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
        let key_down_game_s = self.parts.game_clock.key_down_game_s();
        self.start_timer_at(enemies, hero_id, kind, key_down_game_s)
    }

    fn start_timer_at(
        &mut self,
        enemies: &[(u8, String)],
        hero_id: &str,
        kind: TimerKindReq,
        key_down_game_s: Option<i64>,
    ) -> AnswerReply {
        let Some(slot) = enemies
            .iter()
            .find_map(|(slot, candidate)| (candidate == hero_id).then_some(*slot))
        else {
            return answer_sentence(format!("ไม่เห็น {} ฝั่งศัตรู", self.display_name(hero_id)));
        };

        let name = self.display_name(hero_id);
        let Some(key_down_game_s) = key_down_game_s else {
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
                self.successful_starts = self.successful_starts.saturating_add(1);
                let sentence = match kind {
                    TimerKindReq::Bkb => format!("{name} BKB ประมาณ {duration_s} วิ"),
                    TimerKindReq::Ult => format!("{name} อัลติ ประมาณ {duration_s} วิ"),
                };
                let mut clauses = vec![sentence];
                if self.successful_starts <= UNDO_HINT_STARTS {
                    clauses.push("พูด ยกเลิก ถ้าผิด".to_owned());
                }
                answer_clauses(clauses)
            }
            Err(StartError::TimerRunning) => answer_sentence(running_timer_sentence(
                kind,
                &name,
                self.parts.remaining.remaining_s(slot, kind),
            )),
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
    answer_clauses(vec![sentence])
}

fn answer_clauses(clauses: Vec<String>) -> AnswerReply {
    AnswerReply::Answer(kohbor_voice::answer::AnswerText::new(
        "th".to_owned(),
        clauses,
    ))
}

fn timer_kind_for_command(command: PendingCommand) -> TimerKindReq {
    match command {
        PendingCommand::ItemTimer(TimerItem::Bkb) => TimerKindReq::Bkb,
        PendingCommand::UltTimer => TimerKindReq::Ult,
    }
}

fn running_timer_sentence(kind: TimerKindReq, name: &str, remaining_s: Option<u32>) -> String {
    let timer = match kind {
        TimerKindReq::Bkb => "BKB",
        TimerKindReq::Ult => "อัลติ",
    };
    match remaining_s.filter(|seconds| *seconds > 0) {
        Some(seconds) => format!("{name} {timer} จับอยู่แล้ว เหลือ {seconds} วิ"),
        None => format!("{name} {timer} จับอยู่แล้ว"),
    }
}

fn start_error_sentence(error: StartError, kind: TimerKindReq, name: &str) -> String {
    match error {
        StartError::GameClockUnavailable => "ยังไม่รู้เวลาในเกม จับเวลาไม่ได้".to_owned(),
        StartError::CooldownUnknown => {
            format!("ยังไม่รู้คูลดาวน์ของ {name} จับเวลาไม่ได้")
        }
        StartError::TimerRunning => {
            let timer = match kind {
                TimerKindReq::Bkb => "BKB",
                TimerKindReq::Ult => "อัลติ",
            };
            format!("{name} {timer} จับอยู่แล้ว")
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
        TimerKindReq, TimerRemaining, TimerResetter, TimerStarter, WallClock, UNDO_WINDOW_MS,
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
                ("fakenamea", FAKE_A),
                ("fakenameb", FAKE_B),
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

    struct FakeRemaining {
        calls: Arc<Mutex<Vec<(u8, TimerKindReq)>>>,
        values: Arc<Mutex<VecDeque<Option<u32>>>>,
    }

    impl TimerRemaining for FakeRemaining {
        fn remaining_s(&self, slot: u8, kind: TimerKindReq) -> Option<u32> {
            self.calls.lock().unwrap().push((slot, kind));
            self.values.lock().unwrap().pop_front().flatten()
        }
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
        remaining_calls: Arc<Mutex<Vec<(u8, TimerKindReq)>>>,
        remaining_values: Arc<Mutex<VecDeque<Option<u32>>>>,
    }

    impl Harness {
        fn new(enemies: &[(u8, &str)]) -> Self {
            let inner = Arc::new(Mutex::new(InnerState::default()));
            let roster_reads = Arc::new(Mutex::new(0));
            let starter = Arc::new(Mutex::new(StarterState::default()));
            let resetter = Arc::new(Mutex::new(ResetterState::default()));
            let remaining_calls = Arc::new(Mutex::new(Vec::new()));
            let remaining_values = Arc::new(Mutex::new(VecDeque::new()));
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
                remaining: Box::new(FakeRemaining {
                    calls: remaining_calls.clone(),
                    values: remaining_values.clone(),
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
                remaining_calls,
                remaining_values,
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

    fn assert_started_timer_reply(reply: &AnswerReply, readback: &str) {
        assert_eq!(
            reply_view(reply),
            ReplyView::Answer(
                "th".to_owned(),
                vec![readback.to_owned(), "พูด ยกเลิก ถ้าผิด".to_owned()]
            )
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

        assert_started_timer_reply(&reply, "Storm Spirit อัลติ ประมาณ 117 วิ");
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

        assert_started_timer_reply(&reply, "Phantom Assassin BKB ประมาณ 93 วิ");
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
                "Storm Spirit อัลติ จับอยู่แล้ว",
            ),
            (
                "PA ฝั่งนู้น BKB แล้ว",
                StartError::TimerRunning,
                "Phantom Assassin BKB จับอยู่แล้ว",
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

        assert_started_timer_reply(&reply, "Phantom Assassin BKB ประมาณ 95 วิ");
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

        assert_thai_answer(&reply, "Twin A หรือ npc_dota_hero_fake_b");
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn ambiguous_carry_lists_every_candidate_in_sorted_order() {
        let mut harness = Harness::new(&[(2, STORM), (1, PHANTOM)]);
        harness.set_carries(&[STORM, PHANTOM]);

        let reply = harness.answer("carry ฝั่งนู้น BKB แล้ว");

        assert_thai_answer(&reply, "Phantom Assassin หรือ Storm Spirit");
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn no_known_carry_asks_the_player_to_name_a_hero() {
        let mut harness = Harness::new(&[(0, STORM)]);
        harness.set_carries(&[]);

        let reply = harness.answer("carry ฝั่งนู้น BKB แล้ว");

        assert_thai_answer(&reply, "แครี่ตัวไหน พูดชื่อ");
        assert!(harness.starter_calls().is_empty());
        assert!(harness.resetter_calls().is_empty());
        assert!(harness.inner_texts().is_empty());
    }

    #[test]
    fn cancel_within_the_undo_window_resets_the_last_timer_once() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.wall.set(0);
        harness.push_start_result(Ok(95));
        let started = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&started, "Phantom Assassin BKB ประมาณ 95 วิ");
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
        let started = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&started, "Phantom Assassin BKB ประมาณ 95 วิ");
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
        let started = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&started, "Phantom Assassin BKB ประมาณ 95 วิ");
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
        let started = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&started, "Phantom Assassin BKB ประมาณ 95 วิ");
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
        let started = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&started, "Phantom Assassin BKB ประมาณ 95 วิ");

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
        let started_ult = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");
        assert_started_timer_reply(&started_ult, "Storm Spirit อัลติ ประมาณ 95 วิ");
        harness.wall.set(200);
        let started_bkb = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&started_bkb, "Phantom Assassin BKB ประมาณ 95 วิ");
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
        let started = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");
        assert_started_timer_reply(&started, "Storm Spirit อัลติ ประมาณ 95 วิ");
        harness.wall.set(200);
        harness.push_start_result(Err(StartError::TimerRunning));
        let failed = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_thai_answer(&failed, "Phantom Assassin BKB จับอยู่แล้ว");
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

        assert_started_timer_reply(&reply, "Storm Spirit อัลติ ประมาณ 117 วิ");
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
            let started = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");
            assert_started_timer_reply(&started, "Storm Spirit อัลติ ประมาณ 95 วิ");
            let replies = [started, harness.answer("ออกอะไรดี"), harness.answer("ยกเลิก")]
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
        let started = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&started, "Phantom Assassin BKB ประมาณ 95 วิ");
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

    #[test]
    fn successful_bkb_and_ult_readbacks_use_the_contract_wording() {
        for (text, expected) in [
            ("PA ฝั่งนู้น BKB แล้ว", "Phantom Assassin BKB ประมาณ 95 วิ"),
            ("Storm Spirit ฝั่งนู้น อัลติแล้ว", "Storm Spirit อัลติ ประมาณ 95 วิ"),
        ] {
            let mut harness = Harness::new(&[(3, PHANTOM), (4, STORM)]);
            let reply = harness.answer(text);
            assert_started_timer_reply(&reply, expected);
        }
    }

    #[test]
    fn ambiguous_hero_and_carry_replies_are_only_the_candidate_names() {
        let mut hero = Harness::new(&[(1, FAKE_A), (2, FAKE_B)]);
        assert_thai_answer(
            &hero.answer("Twinblade ฝั่งนู้น BKB แล้ว"),
            "Twin A หรือ npc_dota_hero_fake_b",
        );
        let mut carry = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        carry.set_carries(&[PHANTOM, JUGGERNAUT]);
        assert_thai_answer(
            &carry.answer("carry ฝั่งนู้น BKB แล้ว"),
            "Juggernaut หรือ Phantom Assassin",
        );
        let mut three = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT), (3, SNIPER)]);
        three.set_carries(&[PHANTOM, JUGGERNAUT, SNIPER]);
        assert_thai_answer(
            &three.answer("carry ฝั่งนู้น BKB แล้ว"),
            "Juggernaut หรือ Phantom Assassin หรือ Sniper",
        );
    }

    #[test]
    fn undo_hint_is_attached_to_first_three_successful_starts_only() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        for _ in 0..3 {
            let reply = harness.answer("PA ฝั่งนู้น BKB แล้ว");
            assert_started_timer_reply(&reply, "Phantom Assassin BKB ประมาณ 95 วิ");
        }
        let fourth = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_thai_answer(&fourth, "Phantom Assassin BKB ประมาณ 95 วิ");
    }

    #[test]
    fn refused_start_does_not_consume_undo_hint_and_ask_back_completion_does() {
        let mut refused = Harness::new(&[(3, PHANTOM)]);
        refused.push_start_result(Err(StartError::Unavailable));
        let _ = refused.answer("PA ฝั่งนู้น BKB แล้ว");
        let successful_retry = refused.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&successful_retry, "Phantom Assassin BKB ประมาณ 95 วิ");

        let mut ask_back = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        ask_back.set_carries(&[PHANTOM, JUGGERNAUT]);
        let _ = ask_back.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            ask_back.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        let completed = ask_back.answer("PA");
        assert_started_timer_reply(&completed, "Phantom Assassin BKB ประมาณ 95 วิ");
    }

    #[test]
    fn refused_timer_reads_remaining_once_and_includes_known_seconds() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        harness.push_start_result(Err(StartError::TimerRunning));
        harness.remaining_values.lock().unwrap().push_back(Some(42));
        let reply = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_thai_answer(&reply, "Phantom Assassin BKB จับอยู่แล้ว เหลือ 42 วิ");
        assert_eq!(
            *harness.remaining_calls.lock().unwrap(),
            vec![(3, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn ult_timer_running_uses_remaining_seconds_for_the_ult_kind() {
        let mut harness = Harness::new(&[(4, STORM)]);
        harness.push_start_result(Err(StartError::TimerRunning));
        harness.remaining_values.lock().unwrap().push_back(Some(42));
        let reply = harness.answer("Storm Spirit ฝั่งนู้น อัลติแล้ว");
        assert_thai_answer(&reply, "Storm Spirit อัลติ จับอยู่แล้ว เหลือ 42 วิ");
        assert_eq!(
            *harness.remaining_calls.lock().unwrap(),
            vec![(4, TimerKindReq::Ult)]
        );
    }

    #[test]
    fn unknown_or_zero_remaining_omits_the_number() {
        for value in [None, Some(0)] {
            let mut harness = Harness::new(&[(3, PHANTOM)]);
            harness.push_start_result(Err(StartError::TimerRunning));
            harness.remaining_values.lock().unwrap().push_back(value);
            let reply = harness.answer("PA ฝั่งนู้น BKB แล้ว");
            assert_thai_answer(&reply, "Phantom Assassin BKB จับอยู่แล้ว");
            assert_eq!(
                *harness.remaining_calls.lock().unwrap(),
                vec![(3, TimerKindReq::Bkb)]
            );
        }
    }

    #[test]
    fn refusal_other_than_running_does_not_read_remaining() {
        for error in [
            StartError::GameClockUnavailable,
            StartError::CooldownUnknown,
            StartError::TimerCapReached,
            StartError::InvalidEnemySlot,
            StartError::Unavailable,
        ] {
            let mut harness = Harness::new(&[(3, PHANTOM)]);
            harness.push_start_result(Err(error));
            let _ = harness.answer("PA ฝั่งนู้น BKB แล้ว");
            assert!(
                harness.remaining_calls.lock().unwrap().is_empty(),
                "{error:?}"
            );
        }
    }

    #[test]
    fn successful_start_does_not_read_remaining() {
        let mut harness = Harness::new(&[(3, PHANTOM)]);
        let reply = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&reply, "Phantom Assassin BKB ประมาณ 95 วิ");
        assert!(harness.remaining_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn bare_hero_completes_pending_ask_back_using_the_first_press_second() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        harness.set_carries(&[PHANTOM, JUGGERNAUT]);
        let _ = harness.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            harness.starter_calls().is_empty(),
            "the ask-back turn must not start a timer"
        );
        harness.clock.set(Some(999));
        let reply = harness.answer("PA");
        assert_started_timer_reply(&reply, "Phantom Assassin BKB ประมาณ 95 วิ");
        assert_eq!(
            harness.starter_calls(),
            vec![start_call(1, TimerKindReq::Bkb, 123)]
        );
    }

    #[test]
    fn bare_hero_without_pending_ask_back_goes_to_inner_provider() {
        let mut harness = Harness::new(&[(1, PHANTOM)]);
        let _ = harness.answer("PA");
        assert_eq!(harness.inner_texts(), vec!["PA"]);
    }

    #[test]
    fn ask_back_completion_covers_hero_carry_and_no_carry_for_both_timer_kinds() {
        for (first, roster, second, kind, readback, slot) in [
            (
                "Twinblade ฝั่งนู้น BKB แล้ว",
                vec![(1, FAKE_A), (2, FAKE_B)],
                "FakeNameA",
                TimerKindReq::Bkb,
                "Twin A BKB ประมาณ 95 วิ",
                1,
            ),
            (
                "Twinblade ฝั่งนู้น อัลติแล้ว",
                vec![(1, FAKE_A), (2, FAKE_B)],
                "FakeNameA",
                TimerKindReq::Ult,
                "Twin A อัลติ ประมาณ 95 วิ",
                1,
            ),
            (
                "carry ฝั่งนู้น BKB แล้ว",
                vec![(1, PHANTOM), (2, JUGGERNAUT)],
                "PA",
                TimerKindReq::Bkb,
                "Phantom Assassin BKB ประมาณ 95 วิ",
                1,
            ),
            (
                "carry ฝั่งนู้น อัลติแล้ว",
                vec![(1, PHANTOM), (2, JUGGERNAUT)],
                "PA",
                TimerKindReq::Ult,
                "Phantom Assassin อัลติ ประมาณ 95 วิ",
                1,
            ),
            (
                "carry ฝั่งนู้น BKB แล้ว",
                vec![(1, STORM)],
                "Storm Spirit",
                TimerKindReq::Bkb,
                "Storm Spirit BKB ประมาณ 95 วิ",
                1,
            ),
            (
                "carry ฝั่งนู้น อัลติแล้ว",
                vec![(1, STORM)],
                "Storm Spirit",
                TimerKindReq::Ult,
                "Storm Spirit อัลติ ประมาณ 95 วิ",
                1,
            ),
        ] {
            let mut harness = Harness::new(&roster);
            if first.starts_with("carry") && roster.len() > 1 {
                harness.set_carries(&[PHANTOM, JUGGERNAUT]);
            }
            let _ = harness.answer(first);
            assert!(
                harness.starter_calls().is_empty(),
                "ask-back must not start: {first}"
            );
            let reply = harness.answer(second);
            assert_started_timer_reply(&reply, readback);
            assert_eq!(harness.starter_calls().len(), 1, "{first} -> {second}");
            assert_eq!(harness.starter_calls()[0].kind, kind, "{first} -> {second}");
            assert_eq!(harness.starter_calls()[0].slot, slot, "{first} -> {second}");
        }
    }

    #[test]
    fn pending_ask_back_with_unknown_first_key_down_does_not_start() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        harness.set_carries(&[PHANTOM, JUGGERNAUT]);
        harness.clock.set(None);
        let _ = harness.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            harness.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        let reply = harness.answer("PA");
        assert_thai_answer(&reply, "ยังไม่รู้เวลาในเกม จับเวลาไม่ได้");
        assert!(harness.starter_calls().is_empty());
    }

    #[test]
    fn pending_ask_back_window_includes_8000_ms_and_excludes_8001_ms() {
        for (age, should_start) in [(8_000, true), (8_001, false)] {
            let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
            harness.set_carries(&[PHANTOM, JUGGERNAUT]);
            harness.wall.set(10);
            let _ = harness.answer("carry ฝั่งนู้น BKB แล้ว");
            assert!(
                harness.starter_calls().is_empty(),
                "ask-back must not start a timer"
            );
            harness.wall.set(10 + age);
            let reply = harness.answer("PA");
            assert_eq!(
                harness.starter_calls().len(),
                if should_start { 1 } else { 0 },
                "age {age}"
            );
            assert_eq!(
                harness.inner_texts().len(),
                if should_start { 0 } else { 1 },
                "age {age}"
            );
            if should_start {
                assert_started_timer_reply(&reply, "Phantom Assassin BKB ประมาณ 95 วิ");
            }
        }
    }

    #[test]
    fn empty_turn_keeps_pending_command_and_non_name_clears_it() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        harness.set_carries(&[PHANTOM, JUGGERNAUT]);
        let _ = harness.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            harness.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        let _ = harness.answer("   ");
        let completed = harness.answer("PA");
        assert_started_timer_reply(&completed, "Phantom Assassin BKB ประมาณ 95 วิ");
        assert_eq!(harness.starter_calls().len(), 1);

        let mut cleared = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        cleared.set_carries(&[PHANTOM, JUGGERNAUT]);
        let _ = cleared.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            cleared.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        let _ = cleared.answer("hello");
        let _ = cleared.answer("PA");
        assert_eq!(cleared.starter_calls().len(), 0);
        assert_eq!(cleared.inner_texts(), vec!["hello", "PA"]);
    }

    #[test]
    fn empty_turn_does_not_restart_the_original_pending_window() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        harness.set_carries(&[PHANTOM, JUGGERNAUT]);
        harness.wall.set(10);
        let _ = harness.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            harness.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        let _ = harness.answer("");
        harness.wall.set(8_011);
        let _ = harness.answer("PA");
        assert!(harness.starter_calls().is_empty());
        assert_eq!(harness.inner_texts(), vec!["PA"]);
    }

    #[test]
    fn a_second_ambiguity_ends_with_name_full_prompt_and_clears_pending() {
        let mut harness = Harness::new(&[(1, FAKE_A), (2, FAKE_B)]);
        let _ = harness.answer("Twinblade ฝั่งนู้น BKB แล้ว");
        assert!(
            harness.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        assert_thai_answer(&harness.answer("Twinblade"), "ลองพูดชื่อเต็ม");
        let _ = harness.answer("PA");
        assert_eq!(harness.starter_calls().len(), 0);
        assert_eq!(harness.inner_texts(), vec!["PA"]);
    }

    #[test]
    fn not_enemy_answer_and_cancel_clear_pending_ask_back() {
        let mut not_enemy = Harness::new(&[(1, STORM), (2, JUGGERNAUT)]);
        not_enemy.set_carries(&[STORM, JUGGERNAUT]);
        let ask_back = not_enemy.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            not_enemy.starter_calls().is_empty(),
            "ambiguous carry must not start a timer"
        );
        assert_thai_answer(&ask_back, "Juggernaut หรือ Storm Spirit");
        assert_thai_answer(&not_enemy.answer("PA"), "ไม่เห็น Phantom Assassin ฝั่งศัตรู");
        let _ = not_enemy.answer("Storm Spirit");
        assert_eq!(not_enemy.starter_calls().len(), 0);

        let mut cancel = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        cancel.set_carries(&[PHANTOM, JUGGERNAUT]);
        let _ = cancel.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            cancel.starter_calls().is_empty(),
            "ambiguous carry must not start a timer"
        );
        assert_thai_answer(&cancel.answer("ยกเลิก"), "ไม่มีอะไรให้ยกเลิก");
        let _ = cancel.answer("PA");
        assert_eq!(cancel.starter_calls().len(), 0);
    }

    #[test]
    fn full_sentence_inside_pending_window_uses_current_key_down_second() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        harness.set_carries(&[PHANTOM, JUGGERNAUT]);
        let _ = harness.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            harness.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        harness.clock.set(Some(456));
        let reply = harness.answer("PA ฝั่งนู้น อัลติแล้ว");
        assert_started_timer_reply(&reply, "Phantom Assassin อัลติ ประมาณ 95 วิ");
        assert_eq!(
            harness.starter_calls(),
            vec![start_call(1, TimerKindReq::Ult, 456)]
        );
    }

    #[test]
    fn ask_back_preserves_an_earlier_undo_action_but_completed_name_becomes_last_action() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        harness.set_carries(&[PHANTOM, JUGGERNAUT]);
        let initial = harness.answer("PA ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&initial, "Phantom Assassin BKB ประมาณ 95 วิ");
        let _ = harness.answer("carry ฝั่งนู้น อัลติแล้ว");
        assert_eq!(
            harness.starter_calls().len(),
            1,
            "ask-back leaves the earlier action untouched"
        );
        assert_thai_answer(&harness.answer("ยกเลิก"), "ยกเลิกแล้ว");
        assert_eq!(
            harness.resetter_calls(),
            vec![reset_call(1, TimerKindReq::Bkb)]
        );

        let mut completed = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        completed.set_carries(&[PHANTOM, JUGGERNAUT]);
        let _ = completed.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            completed.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        let completed_start = completed.answer("PA");
        assert_started_timer_reply(&completed_start, "Phantom Assassin BKB ประมาณ 95 วิ");
        let _ = completed.answer("ยกเลิก");
        assert_eq!(
            completed.resetter_calls(),
            vec![reset_call(1, TimerKindReq::Bkb)]
        );
    }

    #[test]
    fn backwards_wall_clock_expires_pending_ask_back() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        harness.set_carries(&[PHANTOM, JUGGERNAUT]);
        harness.wall.set(500);
        let _ = harness.answer("carry ฝั่งนู้น BKB แล้ว");
        assert!(
            harness.starter_calls().is_empty(),
            "ask-back must not start a timer"
        );
        harness.wall.set(499);
        let _ = harness.answer("PA");
        assert!(harness.starter_calls().is_empty());
        assert_eq!(harness.inner_texts(), vec!["PA"]);
    }

    #[test]
    fn each_non_empty_turn_reads_one_roster_snapshot_and_empty_turn_reads_none() {
        let mut harness = Harness::new(&[(1, PHANTOM), (2, JUGGERNAUT)]);
        let _ = harness.answer("   ");
        assert_eq!(harness.roster_reads(), 0);
        let reply = harness.answer("carry ฝั่งนู้น BKB แล้ว");
        assert_started_timer_reply(&reply, "Phantom Assassin BKB ประมาณ 95 วิ");
        assert_eq!(harness.roster_reads(), 1);
        let _ = harness.answer("hello");
        assert_eq!(harness.roster_reads(), 2);
    }

    #[test]
    fn identical_inputs_and_fake_dependencies_produce_identical_replies() {
        let mut left = Harness::new(&[(3, PHANTOM)]);
        let mut right = Harness::new(&[(3, PHANTOM)]);
        assert_eq!(
            reply_view(&left.answer("PA ฝั่งนู้น BKB แล้ว")),
            reply_view(&right.answer("PA ฝั่งนู้น BKB แล้ว"))
        );
    }
}
