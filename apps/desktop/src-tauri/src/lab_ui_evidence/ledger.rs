//! Cache for total folder bytes and per-run byte counts. A caller's folder scan is authoritative.

use super::ids::RunId;
use super::model::{
    CountedBy, LedgerRecord, LedgerRunRecord, LedgerStopReason, LedgerStopRecord, Nullable,
};
use std::fmt;
use std::io;
use std::path::Path;

pub(crate) const DEFAULT_TOTAL_CAP_BYTES: u64 = 1_000_000_000;
pub(crate) const DEFAULT_RUN_CAP_BYTES: u64 = 400_000_000;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CapLedger {
    record: LedgerRecord,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CapDecision {
    Allowed,
    RunCap,
    TotalCap,
    AlreadyStopped,
}

impl CapLedger {
    pub(crate) fn new(counted_at_utc: String, scanned_total: u64) -> Self {
        Self {
            record: LedgerRecord {
                schema_version: 1,
                total_cap_bytes: DEFAULT_TOTAL_CAP_BYTES,
                total_bytes: scanned_total,
                counted_by: CountedBy::FolderScan,
                counted_at_utc,
                stopped: Nullable::none(),
                runs: Vec::new(),
            },
        }
    }

    pub(crate) fn from_record(record: LedgerRecord) -> Result<Self, LedgerError> {
        if record.schema_version != 1 || record.total_cap_bytes == 0 {
            return Err(LedgerError::InvalidRecord);
        }
        Ok(Self { record })
    }

    pub(crate) fn record(&self) -> &LedgerRecord {
        &self.record
    }

    /// Replace the cached folder total with the latest scan result. A below-cap scan clears a
    /// previous stop so a later run may resume without deleting any files.
    pub(crate) fn reconcile(&mut self, scan_total: u64) {
        self.record.total_bytes = scan_total;
        self.record.counted_by = CountedBy::FolderScan;
        if scan_total < self.record.total_cap_bytes {
            self.record.stopped = Nullable::none();
        }
    }

    pub(crate) fn reconcile_at(&mut self, scan_total: u64, counted_at_utc: String) {
        self.reconcile(scan_total);
        self.record.counted_at_utc = counted_at_utc;
    }

    /// Check the worst-case write bound before any file is opened. Equality is allowed: the set
    /// may bring the folder exactly to its cap, after which all future writes stop.
    pub(crate) fn check_before_write(
        &mut self,
        run_id: &RunId,
        run_cap_bytes: u64,
        run_bytes: u64,
        worst_case_bytes: u64,
        at_utc: String,
    ) -> CapDecision {
        if self.record.stopped.as_ref().is_some() {
            return CapDecision::AlreadyStopped;
        }
        if run_bytes >= run_cap_bytes || run_bytes.saturating_add(worst_case_bytes) > run_cap_bytes
        {
            return CapDecision::RunCap;
        }
        if self.record.total_bytes.saturating_add(worst_case_bytes) > self.record.total_cap_bytes
            || self.record.total_bytes >= self.record.total_cap_bytes
        {
            self.record.stopped = Nullable::some(LedgerStopRecord {
                reason: LedgerStopReason::CapReached,
                at_utc,
                run_id: run_id.clone(),
            });
            return CapDecision::TotalCap;
        }
        CapDecision::Allowed
    }

    /// Add actual bytes only after a successful write; no remove or rollback path exists here.
    pub(crate) fn record_saved(
        &mut self,
        run_id: &RunId,
        actual_bytes: u64,
        counted_at_utc: String,
    ) -> Result<(), LedgerError> {
        if self.record.total_bytes.saturating_add(actual_bytes) > self.record.total_cap_bytes {
            return Err(LedgerError::WriteExceedsCheckedBound);
        }
        self.record.total_bytes = self.record.total_bytes.saturating_add(actual_bytes);
        self.record.counted_by = CountedBy::RunningTotal;
        self.record.counted_at_utc = counted_at_utc.clone();
        if let Some(run) = self
            .record
            .runs
            .iter_mut()
            .find(|run| &run.run_id == run_id)
        {
            run.sets = run.sets.saturating_add(1);
            run.bytes = run.bytes.saturating_add(actual_bytes);
            run.closed = Nullable::none();
        } else {
            self.record.runs.push(LedgerRunRecord {
                run_id: run_id.clone(),
                sets: 1,
                bytes: actual_bytes,
                closed: Nullable::none(),
            });
        }
        if self.record.total_bytes >= self.record.total_cap_bytes {
            self.record.stopped = Nullable::some(LedgerStopRecord {
                reason: LedgerStopReason::CapReached,
                at_utc: counted_at_utc,
                run_id: run_id.clone(),
            });
        }
        Ok(())
    }

    pub(crate) fn close_run(&mut self, run_id: &RunId) {
        if let Some(run) = self
            .record
            .runs
            .iter_mut()
            .find(|run| &run.run_id == run_id)
        {
            run.closed = Nullable::some(true);
        }
    }

    pub(crate) fn write_atomically(&self, path: &Path) -> Result<(), LedgerError> {
        let bytes = serde_json::to_vec_pretty(&self.record).map_err(LedgerError::Serialize)?;
        crate::atomic::write(path, &bytes).map_err(LedgerError::Io)
    }
}

#[derive(Debug)]
pub(crate) enum LedgerError {
    InvalidRecord,
    WriteExceedsCheckedBound,
    Serialize(serde_json::Error),
    Io(io::Error),
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRecord => f.write_str("invalid cap ledger record"),
            Self::WriteExceedsCheckedBound => {
                f.write_str("actual bytes exceed the cap checked before writing")
            }
            Self::Serialize(error) => write!(f, "cap ledger serialization failed: {error}"),
            Self::Io(error) => write!(f, "cap ledger atomic write failed: {error}"),
        }
    }
}

impl std::error::Error for LedgerError {}
