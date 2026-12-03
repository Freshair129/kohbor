//! VOICE-003 turn state machine. Lifecycle source: docs/diagrams/source/DGM-009-voice-lifecycle.mmd.

use crate::Millis;

/// VOICE-003 statement: minimum hold 250 ms.
pub const MIN_HOLD_MS: Millis = 250;
/// VOICE-003 statement: maximum 15 s.
pub const MAX_HOLD_MS: Millis = 15_000;

/// Identifies one turn; every asynchronous callback must carry the one it was started under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Generation(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Preparing,
    Listening,
    Decoding,
    Answering,
    Speaking,
}

/// Closed reasons a turn ends. Carries no audio, transcript or answer text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    Completed,
    ShortInput,
    Superseded,
    CriticalPreempt,
    AnnouncerPreempt,
    UserCancel,
    MicOff,
    ReleasedWhilePreparing,
    DeviceMissing,
    PermissionDenied,
    OpenTimeout,
    ModelMissing,
    RejectedInput,
}

/// Why a press did not start a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    /// Local opt-in is absent: no turn, no generation.
    MicDisabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No work: repeat held press, unmatched release, stale callback, or nothing to do.
    Ignored,
    Rejected(Rejection),
    /// A new turn began. `superseded` is the prior turn that was cancelled by this press.
    Started {
        generation: Generation,
        superseded: Option<Generation>,
    },
    Advanced {
        generation: Generation,
        phase: Phase,
    },
    /// The turn ended; the caller must release transient resources. The machine is Idle again.
    Ended {
        generation: Generation,
        reason: EndReason,
    },
}

#[derive(Clone, Copy, Debug)]
struct Active {
    generation: Generation,
    phase: Phase,
    pressed_at: Millis,
    held: bool,
}

#[derive(Debug, Default)]
pub struct TurnMachine {
    next_generation: u64,
    active: Option<Active>,
}

impl TurnMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn phase(&self) -> Option<Phase> {
        self.active.map(|a| a.phase)
    }

    pub fn generation(&self) -> Option<Generation> {
        self.active.map(|a| a.generation)
    }

    fn begin(&mut self, now: Millis, superseded: Option<Generation>) -> Outcome {
        self.next_generation += 1;
        let generation = Generation(self.next_generation);
        self.active = Some(Active {
            generation,
            phase: Phase::Preparing,
            pressed_at: now,
            held: true,
        });
        Outcome::Started {
            generation,
            superseded,
        }
    }

    fn end(&mut self, reason: EndReason) -> Outcome {
        match self.active.take() {
            Some(a) => Outcome::Ended {
                generation: a.generation,
                reason,
            },
            None => Outcome::Ignored,
        }
    }

    /// The active turn, only if the callback's generation is the current one and in `phase`.
    fn fenced(&mut self, generation: Generation, phase: Phase) -> Option<&mut Active> {
        self.active
            .as_mut()
            .filter(|a| a.generation == generation && a.phase == phase)
    }

    fn advance(&mut self, generation: Generation, from: Phase, to: Phase) -> Outcome {
        match self.fenced(generation, from) {
            Some(a) => {
                a.phase = to;
                Outcome::Advanced {
                    generation,
                    phase: to,
                }
            }
            None => Outcome::Ignored,
        }
    }

    /// A valid held-PTT press.
    pub fn press(&mut self, now: Millis, opted_in: bool) -> Outcome {
        match self.active {
            Some(a) if a.held => Outcome::Ignored,
            _ if !opted_in => Outcome::Rejected(Rejection::MicDisabled),
            Some(a)
                if matches!(
                    a.phase,
                    Phase::Decoding | Phase::Answering | Phase::Speaking
                ) =>
            {
                self.begin(now, Some(a.generation))
            }
            Some(_) => Outcome::Ignored,
            None => self.begin(now, None),
        }
    }

    pub fn release(&mut self, now: Millis) -> Outcome {
        let Some(a) = self.active.as_mut().filter(|a| a.held) else {
            return Outcome::Ignored;
        };
        a.held = false;
        let hold = now.saturating_sub(a.pressed_at);
        match a.phase {
            Phase::Preparing if hold < MIN_HOLD_MS => self.end(EndReason::ShortInput),
            Phase::Preparing => self.end(EndReason::ReleasedWhilePreparing),
            Phase::Listening if hold < MIN_HOLD_MS => self.end(EndReason::ShortInput),
            Phase::Listening => {
                a.phase = Phase::Decoding;
                Outcome::Advanced {
                    generation: a.generation,
                    phase: Phase::Decoding,
                }
            }
            _ => Outcome::Ignored,
        }
    }

    /// Enforces the 15 s capture cap.
    pub fn tick(&mut self, now: Millis) -> Outcome {
        match self.active.as_mut() {
            Some(a)
                if a.phase == Phase::Listening
                    && a.held
                    && now.saturating_sub(a.pressed_at) >= MAX_HOLD_MS =>
            {
                a.phase = Phase::Decoding;
                Outcome::Advanced {
                    generation: a.generation,
                    phase: Phase::Decoding,
                }
            }
            _ => Outcome::Ignored,
        }
    }

    /// Device and local components ready (Preparing to Listening).
    pub fn ready(&mut self, generation: Generation) -> Outcome {
        self.advance(generation, Phase::Preparing, Phase::Listening)
    }

    /// Preparation or capture failed with a closed reason.
    pub fn fail(&mut self, generation: Generation, reason: EndReason) -> Outcome {
        if self.active.is_some_and(|a| a.generation == generation) {
            self.end(reason)
        } else {
            Outcome::Ignored
        }
    }

    pub fn transcript_admitted(&mut self, generation: Generation) -> Outcome {
        self.advance(generation, Phase::Decoding, Phase::Answering)
    }

    pub fn answer_admitted(&mut self, generation: Generation) -> Outcome {
        self.advance(generation, Phase::Answering, Phase::Speaking)
    }

    pub fn completed(&mut self, generation: Generation) -> Outcome {
        match self.fenced(generation, Phase::Speaking) {
            Some(_) => self.end(EndReason::Completed),
            None => Outcome::Ignored,
        }
    }

    /// Unfenced cancellation of whatever is active (critical or announcer preempt, mic off, user cancel).
    pub fn cancel(&mut self, reason: EndReason) -> Outcome {
        self.end(reason)
    }
}
