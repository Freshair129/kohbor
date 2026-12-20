//! Required-sign-in gate: pure decision logic and the validity record (slice S1).
//!
//! Authority: DEC-MON-ACCOUNT-REQUIRED-20261211. The owner authorised slices S1 and S2 only, behind
//! a feature flag that is OFF by default (`required-signin` Cargo feature). While the flag is off
//! nothing in this module is consulted by the shipped flow: no file is read or written, no status
//! field is added and no output is gated.
//!
//! The decision is a pure function of its inputs (clock, probe result, match flag, stored record),
//! so every edge of the state machine is tested with a fake clock and no network. The function does
//! no I/O and never waits on the account service; the intake path never calls this module
//! (CORE-001 / CORE-003 wording: account work is never awaited by intake, overlay or alerts).

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

/// Offline validity V, in days, measured from the last successful online verification.
///
/// PROVISIONAL (D11): the owner has not stated a number. 30 days is the proposal in the Fable
/// account audit and the build plan, used here only so the gate has a named, single value. Change
/// this constant (and nothing else) when the owner decides. It is also the longest time a revoked
/// account can keep working offline.
pub(crate) const OFFLINE_VALIDITY_DAYS: u64 = 30;

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
/// V in seconds. Kept separate from the day count so tests can pass a different value.
pub(crate) const OFFLINE_VALIDITY_SECS: u64 = OFFLINE_VALIDITY_DAYS * SECONDS_PER_DAY;

/// Name of the DPAPI-protected validity record. A sidecar next to the refresh token file: the token
/// file keeps its current format, so a build without this slice (or with the flag off) reads the
/// same files as before and rollback is safe.
pub(crate) const GATE_RECORD_FILE: &str = "account-gate.dpapi";

/// Compile-time flag. The required-sign-in gate exists only when built with `--features
/// required-signin`; the default build keeps the shipped optional-sign-in behaviour.
pub(crate) const fn gate_enabled() -> bool {
    cfg!(feature = "required-signin")
}

/// What the last online check against the account service said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Probe {
    /// No online check has been tried since launch.
    NotAttempted,
    /// A refresh or sign-in succeeded.
    Verified,
    /// The service answered 400 or 401: the session is revoked or invalid.
    Rejected,
    /// Timeout, transport error or 5xx: unknown, not a rejection.
    Unreachable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GateState {
    /// Verified online, or inside the validity period of the last verification and online.
    Open,
    /// Offline, inside the validity period of the last verification.
    OpenOffline,
    /// No stored session. The user must sign in (needs the network).
    SignInRequired,
    /// A stored session whose validity ran out, or whose last verification is unknown.
    VerifyRequired,
    /// The service rejected the stored session.
    SessionRevoked,
}

impl GateState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            GateState::Open => "open",
            GateState::OpenOffline => "open_offline",
            GateState::SignInRequired => "sign_in_required",
            GateState::VerifyRequired => "verify_required",
            GateState::SessionRevoked => "session_revoked",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct GateInput {
    /// A refresh token is stored (or held in memory).
    pub(crate) has_token: bool,
    /// Unix seconds of the last successful online verification, if known.
    pub(crate) last_verified_at: Option<u64>,
    /// Highest wall-clock time ever seen (unix seconds). The effective clock never goes below it,
    /// so winding the system clock back cannot extend validity.
    pub(crate) high_water_at: u64,
    pub(crate) now: u64,
    pub(crate) probe: Probe,
    /// The native live-match rule (Draft, Pregame, Live, PostGame).
    pub(crate) match_active: bool,
    pub(crate) validity_secs: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GateOutcome {
    pub(crate) state: GateState,
    /// Outputs may run. True for an open state, and also while a lock is deferred by a live match.
    pub(crate) open: bool,
    /// The state wants to lock, but a live match defers the lock until the match is over.
    pub(crate) lock_pending: bool,
    /// Whole days left in the validity period, rounded up. Only for the offline-valid state.
    pub(crate) days_left: Option<u64>,
    /// The next step needs the network (sign-in, or verification of an expired session).
    pub(crate) network_needed: bool,
}

/// Decide the gate. Pure: no I/O, no waiting.
///
/// Rules (all from the build plan, section 1 and 2):
/// - A verified probe opens the gate.
/// - A rejected probe is a revoked session.
/// - With no verified probe, the stored last-verified time decides: inside V is open offline, past
///   V (or unknown) needs verification. V is inclusive: open at exactly V, locked at V + 1 second.
/// - No stored session means sign-in is required.
/// - A state that would lock is deferred while a match is live: outputs keep running
///   (`open` true, `lock_pending` true) and the lock lands after the match ends.
pub(crate) fn evaluate_gate(input: &GateInput) -> GateOutcome {
    let effective_now = input.now.max(input.high_water_at);
    let (state, days_left, network_needed) = if !input.has_token {
        if input.probe == Probe::Rejected {
            (GateState::SessionRevoked, None, true)
        } else {
            (GateState::SignInRequired, None, true)
        }
    } else {
        match input.probe {
            Probe::Verified => (GateState::Open, None, false),
            Probe::Rejected => (GateState::SessionRevoked, None, true),
            Probe::NotAttempted | Probe::Unreachable => match input.last_verified_at {
                None => (GateState::VerifyRequired, None, true),
                // A last-verified time ahead of the highest clock ever seen cannot come from this
                // code (verification raises the high-water mark with it): treat it as unknown.
                Some(verified) if verified > effective_now => {
                    (GateState::VerifyRequired, None, true)
                }
                Some(verified) => {
                    let elapsed = effective_now - verified;
                    if elapsed <= input.validity_secs {
                        let left = input.validity_secs - elapsed;
                        (
                            GateState::OpenOffline,
                            Some(left.div_ceil(SECONDS_PER_DAY)),
                            false,
                        )
                    } else {
                        (GateState::VerifyRequired, None, true)
                    }
                }
            },
        }
    };
    let locks = matches!(
        state,
        GateState::SignInRequired | GateState::VerifyRequired | GateState::SessionRevoked
    );
    GateOutcome {
        state,
        open: !locks || input.match_active,
        lock_pending: locks && input.match_active,
        days_left,
        network_needed,
    }
}

/// The persisted validity record. Holds no secret: only two times.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GateRecord {
    #[serde(rename = "v")]
    version: u8,
    pub(crate) last_verified_at: Option<u64>,
    pub(crate) high_water_at: u64,
}

impl Default for GateRecord {
    fn default() -> Self {
        Self {
            version: 1,
            last_verified_at: None,
            high_water_at: 0,
        }
    }
}

// Times are not secrets, but the plan keeps them out of any Debug string so a log line cannot
// reveal when an account was last verified.
impl fmt::Debug for GateRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GateRecord")
            .field(
                "last_verified_at",
                &self.last_verified_at.map(|_| "[REDACTED]"),
            )
            .field("high_water_at", &"[REDACTED]")
            .finish()
    }
}

impl GateRecord {
    /// A successful online verification at `now`.
    pub(crate) fn verified(&mut self, now: u64) {
        let now = now.max(self.high_water_at);
        self.last_verified_at = Some(now);
        self.high_water_at = now;
    }

    /// Advance the clock high-water mark. Returns true when it changed.
    pub(crate) fn observe(&mut self, now: u64) -> bool {
        if now > self.high_water_at {
            self.high_water_at = now;
            true
        } else {
            false
        }
    }

    pub(crate) fn to_bytes(self) -> Vec<u8> {
        serde_json::to_vec(&self).unwrap_or_default()
    }

    /// Parse a stored record. Anything unreadable or of an unknown version is treated as no record
    /// (unknown last verification), which is the strict side: the gate then asks for verification.
    pub(crate) fn from_bytes(bytes: &[u8]) -> Self {
        match serde_json::from_slice::<GateRecord>(bytes) {
            Ok(record) if record.version == 1 => record,
            _ => Self::default(),
        }
    }
}

/// DPAPI-protected file holding the [`GateRecord`].
pub(crate) struct GateStore {
    path: PathBuf,
}

impl GateStore {
    pub(crate) fn new(app_data_dir: &Path) -> Self {
        Self {
            path: app_data_dir.join(GATE_RECORD_FILE),
        }
    }

    /// Missing, unreadable or foreign-version file gives the default (unknown) record.
    pub(crate) fn load(&self) -> GateRecord {
        match std::fs::metadata(&self.path) {
            Ok(_) => crate::secrets::load_or_create(&self.path, || None)
                .map(|bytes| GateRecord::from_bytes(&bytes))
                .unwrap_or_default(),
            Err(_) => GateRecord::default(),
        }
    }

    pub(crate) fn save(&self, record: GateRecord) -> bool {
        if let Some(parent) = self.path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return false;
            }
        }
        crate::secrets::store(&self.path, &record.to_bytes()).is_some()
    }

    pub(crate) fn remove(&self) {
        if let Err(error) = std::fs::remove_file(&self.path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                crate::log_warn!(
                    "account",
                    "gate_record_remove_failed",
                    "account validity record could not be removed",
                    code = "ACCOUNT_GATE_RECORD_REMOVE_FAILED"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: u64 = 30 * 86_400;
    const T0: u64 = 1_800_000_000;

    fn input(probe: Probe) -> GateInput {
        GateInput {
            has_token: true,
            last_verified_at: Some(T0),
            high_water_at: T0,
            now: T0,
            probe,
            match_active: false,
            validity_secs: V,
        }
    }

    #[test]
    fn the_flag_is_off_in_a_default_build() {
        if !cfg!(feature = "required-signin") {
            assert!(!gate_enabled());
        }
    }

    #[test]
    fn validity_is_the_single_provisional_thirty_day_constant() {
        assert_eq!(OFFLINE_VALIDITY_DAYS, 30);
        assert_eq!(OFFLINE_VALIDITY_SECS, 30 * 24 * 3600);
    }

    #[test]
    fn first_launch_without_a_stored_session_requires_sign_in_online_or_offline() {
        for probe in [Probe::NotAttempted, Probe::Unreachable, Probe::Verified] {
            let outcome = evaluate_gate(&GateInput {
                has_token: false,
                last_verified_at: None,
                high_water_at: 0,
                ..input(probe)
            });
            assert_eq!(outcome.state, GateState::SignInRequired);
            assert!(!outcome.open);
            assert!(outcome.network_needed);
        }
    }

    #[test]
    fn returning_online_opens_the_gate() {
        let outcome = evaluate_gate(&GateInput {
            now: T0 + 5 * 86_400,
            ..input(Probe::Verified)
        });
        assert_eq!(outcome.state, GateState::Open);
        assert!(outcome.open && !outcome.lock_pending && !outcome.network_needed);
    }

    #[test]
    fn offline_is_open_one_second_before_the_period_and_at_it_and_locked_one_second_after() {
        for (offset, state, open) in [
            (V - 1, GateState::OpenOffline, true),
            (V, GateState::OpenOffline, true),
            (V + 1, GateState::VerifyRequired, false),
        ] {
            for probe in [Probe::NotAttempted, Probe::Unreachable] {
                let outcome = evaluate_gate(&GateInput {
                    now: T0 + offset,
                    high_water_at: T0 + offset,
                    ..input(probe)
                });
                assert_eq!(outcome.state, state, "offset {offset} probe {probe:?}");
                assert_eq!(outcome.open, open);
            }
        }
    }

    #[test]
    fn days_left_rounds_up_and_is_zero_only_at_the_exact_end() {
        let at = |offset: u64| {
            evaluate_gate(&GateInput {
                now: T0 + offset,
                high_water_at: T0 + offset,
                ..input(Probe::Unreachable)
            })
            .days_left
        };
        assert_eq!(at(0), Some(30));
        assert_eq!(at(1), Some(30));
        assert_eq!(at(86_400), Some(29));
        assert_eq!(at(V - 1), Some(1));
        assert_eq!(at(V), Some(0));
        assert_eq!(at(V + 1), None);
    }

    #[test]
    fn winding_the_clock_back_cannot_extend_validity() {
        // The record saw T0 + V + 10, then the system clock is set back to T0 + 1.
        let outcome = evaluate_gate(&GateInput {
            now: T0 + 1,
            high_water_at: T0 + V + 10,
            ..input(Probe::Unreachable)
        });
        assert_eq!(outcome.state, GateState::VerifyRequired);
        assert!(!outcome.open);
    }

    #[test]
    fn a_last_verified_time_in_the_future_is_treated_as_unknown() {
        let outcome = evaluate_gate(&GateInput {
            last_verified_at: Some(T0 + 10 * V),
            now: T0,
            high_water_at: T0,
            ..input(Probe::Unreachable)
        });
        // Ahead of every clock reading ever seen: tampered or corrupt, so it is treated as unknown.
        assert_eq!(outcome.state, GateState::VerifyRequired);
        assert!(!outcome.open);
    }

    #[test]
    fn unknown_last_verification_needs_verification_when_offline_and_opens_when_online() {
        let offline = evaluate_gate(&GateInput {
            last_verified_at: None,
            ..input(Probe::Unreachable)
        });
        assert_eq!(offline.state, GateState::VerifyRequired);
        let online = evaluate_gate(&GateInput {
            last_verified_at: None,
            ..input(Probe::Verified)
        });
        assert_eq!(online.state, GateState::Open);
    }

    #[test]
    fn a_rejected_refresh_is_a_revoked_session_with_or_without_the_token_left() {
        for has_token in [true, false] {
            let outcome = evaluate_gate(&GateInput {
                has_token,
                ..input(Probe::Rejected)
            });
            assert_eq!(outcome.state, GateState::SessionRevoked);
            assert!(!outcome.open);
        }
    }

    #[test]
    fn a_server_error_or_timeout_is_not_a_rejection() {
        let outcome = evaluate_gate(&input(Probe::Unreachable));
        assert_eq!(outcome.state, GateState::OpenOffline);
    }

    #[test]
    fn a_live_match_defers_every_lock_and_never_blocks_an_open_state() {
        for (probe, has_token, now_offset) in [
            (Probe::Unreachable, true, V + 100), // expired validity
            (Probe::Rejected, true, 0),          // revoked
            (Probe::Rejected, false, 0),         // revoked, token already removed
            (Probe::NotAttempted, false, 0),     // no session
        ] {
            let outcome = evaluate_gate(&GateInput {
                has_token,
                match_active: true,
                now: T0 + now_offset,
                high_water_at: T0 + now_offset,
                ..input(probe)
            });
            assert!(
                outcome.open,
                "outputs keep running during a match: {probe:?}"
            );
            assert!(outcome.lock_pending, "the lock is pending: {probe:?}");
        }
        let open = evaluate_gate(&GateInput {
            match_active: true,
            ..input(Probe::Verified)
        });
        assert!(open.open && !open.lock_pending);
    }

    #[test]
    fn the_lock_lands_when_the_match_ends() {
        let during = evaluate_gate(&GateInput {
            match_active: true,
            now: T0 + V + 1,
            high_water_at: T0 + V + 1,
            ..input(Probe::Unreachable)
        });
        let after = evaluate_gate(&GateInput {
            match_active: false,
            now: T0 + V + 1,
            high_water_at: T0 + V + 1,
            ..input(Probe::Unreachable)
        });
        assert!(during.open && during.lock_pending);
        assert!(!after.open && !after.lock_pending);
        assert_eq!(after.state, GateState::VerifyRequired);
    }

    #[test]
    fn record_round_trips_and_garbage_or_a_foreign_version_reads_as_unknown() {
        let mut record = GateRecord::default();
        record.verified(T0);
        assert_eq!(GateRecord::from_bytes(&record.to_bytes()), record);
        assert_eq!(GateRecord::from_bytes(b"not json"), GateRecord::default());
        assert_eq!(GateRecord::from_bytes(b""), GateRecord::default());
        assert_eq!(
            GateRecord::from_bytes(br#"{"v":2,"last_verified_at":5,"high_water_at":5}"#),
            GateRecord::default()
        );
    }

    #[test]
    fn verifying_never_moves_the_clock_mark_backwards_and_observe_only_advances() {
        let mut record = GateRecord::default();
        record.verified(T0 + 100);
        record.verified(T0); // clock went back
        assert_eq!(record.last_verified_at, Some(T0 + 100));
        assert!(!record.observe(T0));
        assert!(record.observe(T0 + 200));
        assert_eq!(record.high_water_at, T0 + 200);
    }

    #[test]
    fn debug_output_shows_no_time() {
        let mut record = GateRecord::default();
        record.verified(1_800_000_123);
        let text = format!("{record:?}");
        assert!(!text.contains("1800000123"), "{text}");
        assert!(text.contains("REDACTED"));
    }

    #[test]
    fn intake_overlay_and_alert_sources_never_reference_the_account_modules() {
        // CORE-001 / CORE-003: account work is never awaited by intake or output paths. Those
        // modules read only the atomic `gate_open` flag, added in a later slice, never this module.
        for (name, source) in [
            ("intake.rs", include_str!("intake.rs")),
            ("overlay.rs", include_str!("overlay.rs")),
            ("hud.rs", include_str!("hud.rs")),
            ("draft_bar.rs", include_str!("draft_bar.rs")),
        ] {
            assert!(
                !source.contains("account_gate"),
                "{name} references account_gate"
            );
            assert!(
                !source.contains("account_supabase"),
                "{name} references account_supabase"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_store_round_trips_through_dpapi_and_a_missing_file_is_unknown() {
        let dir = std::env::temp_dir().join(format!("kohbor-gate-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = GateStore::new(&dir);
        assert_eq!(store.load(), GateRecord::default());
        let mut record = GateRecord::default();
        record.verified(T0);
        assert!(store.save(record));
        assert_eq!(store.load(), record);
        store.remove();
        assert_eq!(store.load(), GateRecord::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
