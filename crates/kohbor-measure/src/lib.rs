//! P-HEALTH measurement core (MEASURE-001, MEASURE-002, MEASURE-003; DEC-MEASURE-HEALTH-20261221).
//!
//! Pure logic only. The host (Tauri) owns the HTTP call, the file that stores [`Persisted`],
//! the game phase and the clock, and passes them in. Nothing here reads a clock, a file or the network.
//! The closed field list lives in `docs/data/measure-health-events.json`; the tests read that file.

mod copy;
mod engine;
mod retention;
mod spec;

pub use copy::{consent_copy, ConsentCopy};
pub use engine::{
    random_installation_id, Control, ControlKind, DroppedBecause, FinishOutcome, GamePhase,
    GrantError, Limits, Measure, Persisted, RecordOutcome, SendError, SentRecord, Ticket,
    TicketKind, BACKOFF_BASE_SECS, BACKOFF_CAP_SECS, MAX_QUEUE_AGE_SECS, MAX_QUEUE_EVENTS,
    SENT_LOG_CAP,
};
pub use retention::RetentionCheck;
pub use spec::{
    build_payload, utc_minute, validate_control_body, validate_payload, Channel, Context,
    CrashCode, CrashModule, DropReason, FailureArea, FailureReason, GpuTier, GpuVendor, HealthData,
    HealthEvent, RamBucket, ScreenBucket, Stat, CONSENT_VERSION, PURPOSE,
};
