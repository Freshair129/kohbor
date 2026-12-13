//! Pure recorder availability and pending-save state machines.
//!
//! The caller supplies all timestamps. Queue capacity and timeout are conservative
//! implementation choices; expiry is inclusive at the timeout boundary.
//!
//! The total transition table is:
//!
//! | Current state | Input | Next state |
//! | --- | --- | --- |
//! | Idle | UserStarted | Connecting |
//! | Idle | Any other input | Idle |
//! | Connecting | Connected | Ready |
//! | Connecting or Ready | TransportFailed | Unavailable(NotRunning) |
//! | Connecting or Ready | Closed with no code or outside 4000..=4999 | Unavailable(NotRunning) |
//! | Connecting or Ready | Closed 4009 or AuthRejected | Unavailable(AuthLost) |
//! | Connecting or Ready | Other close code in 4000..=4999 or ProtocolFailed | Unavailable(ProtocolError) |
//! | Connecting or Ready | ObsRestarted | Unavailable(Restarted) |
//! | Connecting or Ready | DiskLow | Unavailable(DiskPressure) |
//! | Connecting or Ready | UserStopped | Idle |
//! | Connecting or Ready | Any remaining input | Current state |
//! | Unavailable(reason) | UserStarted | Connecting |
//! | Unavailable(reason) | UserStopped | Unavailable(reason) |
//! | Unavailable(reason) | Any remaining input | Unavailable(reason) |
//!
//! Transitions from Connecting or Ready into Idle or Unavailable drain pending saves as Failed.
//! Recovered is a self-loop in every state and never starts a connection.

use std::collections::VecDeque;

use crate::SaveOutcome;

use super::obs_guard::TransportError;

/// Maximum number of pending replay-buffer saves (implementation choice).
pub const MAX_PENDING_SAVES: usize = 4;
/// Pending-save timeout in milliseconds (implementation choice).
pub const SAVE_TIMEOUT_MS: u64 = 30_000;

/// Why recorder operations are currently unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    /// OBS is not running or the local transport disconnected.
    NotRunning,
    /// OBS rejected or lost authentication.
    AuthLost,
    /// Local disk space is too low for recorder operation.
    DiskPressure,
    /// OBS restarted during an active session.
    Restarted,
    /// A malformed or unsupported peer message was observed (implementation choice).
    ProtocolError,
}

/// Recorder status shown independently from local alerts and telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderStatus {
    /// The user has not started the recorder.
    Idle,
    /// An explicit user action is establishing the local OBS session.
    Connecting,
    /// The OBS handshake completed successfully.
    Ready,
    /// Recorder operations are unavailable for the stated reason.
    Unavailable(UnavailableReason),
}

/// Input to the pure recorder health state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthInput {
    /// The user explicitly requested recorder startup or retry.
    UserStarted,
    /// OBS completed the handshake.
    Connected,
    /// The injected transport failed.
    TransportFailed(TransportError),
    /// OBS closed the WebSocket with an optional close code.
    Closed { code: Option<u16> },
    /// OBS rejected authentication.
    AuthRejected,
    /// OBS restarted during the recorder session.
    ObsRestarted,
    /// Local disk pressure prevents reliable saving.
    DiskLow,
    /// A recovery signal was observed; it never reconnects by itself.
    Recovered,
    /// The user explicitly stopped recorder operation.
    UserStopped,
    /// The peer message was malformed or unsupported.
    ProtocolFailed,
}

/// A queued save awaiting an OBS result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSave {
    /// Stable caller-assigned save identifier.
    pub save_id: u64,
    /// Event whose replay window is being saved (1..=128 ASCII bytes from [A-Za-z0-9._:-]).
    pub event_id: String,
    /// Caller-supplied monotonic request time in milliseconds.
    pub requested_at_ms: u64,
}

/// Result returned when a pending save expires or is failed by a health transition.
pub type SaveCompletion = (PendingSave, SaveOutcome);

/// Pending queue rejection reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    /// Queue has reached MAX_PENDING_SAVES.
    Full,
    /// Recorder is not ready to accept another save.
    RecorderUnavailable,
    /// A save with the same save_id is already pending.
    Duplicate,
    /// The event ID must contain 1..=128 ASCII bytes from [A-Za-z0-9._:-].
    InvalidEventId,
    /// The caller supplied a requested timestamp later than now_ms.
    FutureTimestamp,
}

/// A state transition and any saves failed while entering Idle or Unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    /// Status before the input was applied.
    pub from: RecorderStatus,
    /// Status after the input was applied.
    pub to: RecorderStatus,
    /// Caller-supplied transition time in milliseconds.
    pub at_ms: u64,
    /// Pending saves drained as Failed on entry to Idle or an unavailable status.
    pub failed_saves: Vec<SaveCompletion>,
}

/// Recorder health state and its bounded pending-save queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecorderHealth {
    status: RecorderStatus,
    pending: VecDeque<PendingSave>,
}

impl Default for RecorderHealth {
    fn default() -> Self {
        Self {
            status: RecorderStatus::Idle,
            pending: VecDeque::new(),
        }
    }
}

impl RecorderHealth {
    /// Creates an idle recorder health state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies one input according to the documented total transition table.
    ///
    /// Active states (Connecting and Ready) degrade on transport, close,
    /// authentication, restart, disk or protocol failures. Idle ignores those
    /// signals. Unavailable remains unavailable except when explicitly restarted
    /// (UserStarted). UserStopped changes Connecting or Ready to Idle and leaves
    /// Unavailable unchanged. Recovered never triggers an automatic reconnect.
    /// Connected changes only Connecting to Ready.
    pub fn apply(&mut self, input: HealthInput, now_ms: u64) -> Transition {
        let from = self.status;
        let to = match (from, input) {
            (RecorderStatus::Idle, HealthInput::UserStarted)
            | (RecorderStatus::Unavailable(_), HealthInput::UserStarted) => {
                RecorderStatus::Connecting
            }
            (RecorderStatus::Connecting, HealthInput::Connected) => RecorderStatus::Ready,
            (
                RecorderStatus::Connecting | RecorderStatus::Ready,
                HealthInput::TransportFailed(_),
            ) => RecorderStatus::Unavailable(UnavailableReason::NotRunning),
            (RecorderStatus::Connecting | RecorderStatus::Ready, HealthInput::Closed { code }) => {
                RecorderStatus::Unavailable(match code {
                    Some(4009) => UnavailableReason::AuthLost,
                    Some(4000..=4999) => UnavailableReason::ProtocolError,
                    None | Some(_) => UnavailableReason::NotRunning,
                })
            }
            (RecorderStatus::Connecting | RecorderStatus::Ready, HealthInput::AuthRejected) => {
                RecorderStatus::Unavailable(UnavailableReason::AuthLost)
            }
            (RecorderStatus::Connecting | RecorderStatus::Ready, HealthInput::ObsRestarted) => {
                RecorderStatus::Unavailable(UnavailableReason::Restarted)
            }
            (RecorderStatus::Connecting | RecorderStatus::Ready, HealthInput::DiskLow) => {
                RecorderStatus::Unavailable(UnavailableReason::DiskPressure)
            }
            (RecorderStatus::Connecting | RecorderStatus::Ready, HealthInput::ProtocolFailed) => {
                RecorderStatus::Unavailable(UnavailableReason::ProtocolError)
            }
            (
                RecorderStatus::Idle | RecorderStatus::Connecting | RecorderStatus::Ready,
                HealthInput::UserStopped,
            ) => RecorderStatus::Idle,
            (status, _) => status,
        };

        self.status = to;
        let mut failed_saves = Vec::new();
        if matches!(to, RecorderStatus::Idle | RecorderStatus::Unavailable(_)) {
            while let Some(save) = self.pending.pop_front() {
                failed_saves.push((save, SaveOutcome::Failed));
            }
        }

        Transition {
            from,
            to,
            at_ms: now_ms,
            failed_saves,
        }
    }

    /// Returns the current recorder status.
    pub fn status(&self) -> RecorderStatus {
        self.status
    }

    /// Returns the number of queued saves.
    pub fn pending_saves(&self) -> usize {
        self.pending.len()
    }

    /// Adds a save unless it is invalid, in the future, duplicated, full or not ready.
    /// Both timestamps come from the caller; this method uses no system clock.
    pub fn enqueue(&mut self, save: PendingSave, now_ms: u64) -> Result<(), QueueError> {
        self.validate_enqueue(&save, now_ms)?;
        self.pending.push_back(save);
        Ok(())
    }

    pub(crate) fn validate_enqueue(
        &self,
        save: &PendingSave,
        now_ms: u64,
    ) -> Result<(), QueueError> {
        if self.status != RecorderStatus::Ready {
            return Err(QueueError::RecorderUnavailable);
        }
        if !valid_event_id(&save.event_id) {
            return Err(QueueError::InvalidEventId);
        }
        if save.requested_at_ms > now_ms {
            return Err(QueueError::FutureTimestamp);
        }
        if self
            .pending
            .iter()
            .any(|queued| queued.save_id == save.save_id)
        {
            return Err(QueueError::Duplicate);
        }
        if self.pending.len() >= MAX_PENDING_SAVES {
            return Err(QueueError::Full);
        }
        Ok(())
    }

    /// Removes and reports every save at least SAVE_TIMEOUT_MS old.
    /// A future timestamp has age zero if the caller's clock moved backwards.
    /// The caller owns the monotonic-clock contract; the queue remains bounded.
    pub fn expire(&mut self, now_ms: u64) -> Vec<SaveCompletion> {
        let mut expired = Vec::new();
        let mut retained = VecDeque::with_capacity(self.pending.len());
        while let Some(save) = self.pending.pop_front() {
            let age_ms = now_ms.saturating_sub(save.requested_at_ms);
            if age_ms >= SAVE_TIMEOUT_MS {
                expired.push((save, SaveOutcome::TimedOut));
            } else {
                retained.push_back(save);
            }
        }
        self.pending = retained;
        expired
    }

    /// Removes a completed save by ID.
    pub fn complete(&mut self, save_id: u64) -> Option<PendingSave> {
        let position = self
            .pending
            .iter()
            .position(|save| save.save_id == save_id)?;
        self.pending.remove(position)
    }
}

fn valid_event_id(event_id: &str) -> bool {
    (1..=128).contains(&event_id.len())
        && event_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}
