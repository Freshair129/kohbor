use super::worker::{SttModel, VoiceEvent};
use kohbor_voice::pipeline::FailureStage;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) const ORB_VOICE_EVENT: &str = "orb://voice";

#[allow(dead_code)] // used by VOICE-ORB-RING-A2 implementation
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RingState {
    Listening,
    Working,
    Speaking,
    Failed,
    Cold,
}

#[allow(dead_code)] // used by VOICE-ORB-RING-A2 implementation
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct RingSignal {
    pub state: RingState,
    pub turn: u64,
    pub player_started: bool,
}

#[allow(dead_code)] // used by VOICE-ORB-RING-A2 implementation
pub(crate) type RingSink = Box<dyn Fn(Option<RingSignal>) + Send + Sync>;

#[allow(dead_code)] // used by VOICE-ORB-RING-A2 implementation
pub(crate) struct RingTracker {
    inner: Mutex<Inner>,
    next_ticket: AtomicU64,
}

type SharedSink = Arc<dyn Fn(Option<RingSignal>) + Send + Sync>;

enum Operation {
    Observe(VoiceEvent),
    SetSink(SharedSink),
}

struct Inner {
    turn: u64,
    /// A turn has begun (a press was accepted) and has not ended; terminal events outside one change nothing.
    active: bool,
    stt_model: SttModel,
    tts_model: SttModel,
    last_emission: Option<Option<RingSignal>>,
    sink: Option<SharedSink>,
    dispatching: bool,
    next_ticket: u64,
    pending: BTreeMap<u64, Operation>,
}

impl Inner {
    fn new() -> Self {
        Self {
            turn: 0,
            active: false,
            stt_model: SttModel::Cold,
            tts_model: SttModel::Cold,
            // Nothing is shown at the start, so a clear is never the first emission.
            last_emission: Some(None),
            sink: None,
            dispatching: false,
            next_ticket: 0,
            pending: BTreeMap::new(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[allow(dead_code)] // used by VOICE-ORB-RING-A2 implementation
impl RingTracker {
    pub(crate) fn new() -> Self {
        Self {
            inner: Mutex::new(Inner::new()),
            next_ticket: AtomicU64::new(0),
        }
    }

    pub(crate) fn set_sink(&self, sink: RingSink) {
        let ticket = self.next_ticket.fetch_add(1, Ordering::Relaxed);
        let sink: SharedSink = Arc::from(sink);
        self.enqueue(ticket, Operation::SetSink(sink));
    }

    pub(crate) fn observe(&self, event: &VoiceEvent) {
        let ticket = self.next_ticket.fetch_add(1, Ordering::Relaxed);
        self.enqueue(ticket, Operation::Observe(*event));
    }

    fn enqueue(&self, ticket: u64, operation: Operation) {
        let drain = {
            let mut inner = lock(&self.inner);
            inner.pending.insert(ticket, operation);
            if inner.dispatching {
                false
            } else {
                inner.dispatching = true;
                true
            }
        };
        if drain {
            self.drain_pending();
        }
    }

    fn drain_pending(&self) {
        loop {
            let emission = {
                let mut inner = lock(&self.inner);
                let ticket = inner.next_ticket;
                let Some(operation) = inner.pending.remove(&ticket) else {
                    inner.dispatching = false;
                    return;
                };
                inner.next_ticket = inner.next_ticket.wrapping_add(1);
                apply_operation(&mut inner, operation)
            };
            if let Some((sink, signal)) = emission {
                // A panicking sink must not strand the queue: `dispatching` stays correct and later events still drain.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sink(signal)));
            }
        }
    }
}

fn signal(inner: &Inner, state: RingState) -> RingSignal {
    RingSignal {
        state,
        turn: inner.turn,
        player_started: true,
    }
}

fn apply_operation(
    inner: &mut Inner,
    operation: Operation,
) -> Option<(SharedSink, Option<RingSignal>)> {
    let emission = match operation {
        Operation::SetSink(sink) => {
            inner.sink = Some(sink);
            return None;
        }
        Operation::Observe(event) => match event {
            VoiceEvent::MicConsentOff => return None,
            VoiceEvent::Preparing => {
                inner.turn = inner.turn.saturating_add(1);
                inner.active = true;
                if inner.stt_model != SttModel::Ready || inner.tts_model != SttModel::Ready {
                    Some(Some(signal(inner, RingState::Cold)))
                } else {
                    return None;
                }
            }
            VoiceEvent::Listening => Some(Some(signal(inner, RingState::Listening))),
            VoiceEvent::Transcribing | VoiceEvent::Answering => {
                Some(Some(signal(inner, RingState::Working)))
            }
            VoiceEvent::Speaking => Some(Some(signal(inner, RingState::Speaking))),
            VoiceEvent::Completed => {
                if !inner.active {
                    return None;
                }
                inner.active = false;
                inner.stt_model = SttModel::Ready;
                inner.tts_model = SttModel::Ready;
                Some(None)
            }
            VoiceEvent::SttModel(model) => {
                inner.stt_model = model;
                return None;
            }
            VoiceEvent::TtsModel(model) => {
                inner.tts_model = model;
                return None;
            }
            VoiceEvent::Cancelled(_) | VoiceEvent::Stopped => {
                inner.active = false;
                Some(None)
            }
            VoiceEvent::Failed { stage, .. } => {
                if !inner.active {
                    return None;
                }
                inner.active = false;
                match stage {
                    FailureStage::Stt => inner.stt_model = SttModel::Cold,
                    FailureStage::Tts => inner.tts_model = SttModel::Cold,
                    _ => {}
                }
                Some(Some(signal(inner, RingState::Failed)))
            }
        },
    };

    let emission = emission?;
    if inner.last_emission == Some(emission) {
        return None;
    }
    inner.last_emission = Some(emission);
    inner.sink.as_ref().map(|sink| (Arc::clone(sink), emission))
}

#[cfg(test)]
#[path = "ring_tests.rs"]
mod tests;
