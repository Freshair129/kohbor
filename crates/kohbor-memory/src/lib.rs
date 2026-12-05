//! Pure local player-memory store: durable forget cutoff (MEM-003) and atomic
//! versioned snapshot (MEM-002). No network, no model, no clock reads: the
//! caller supplies the cutoff value. See NOTES.md for open questions.
//!
//! Cutoff unit: a `u64` logical/epoch value comparable with archive source
//! timestamps. A source is admitted only when its timestamp is strictly after
//! the cutoff, so same-granularity timestamps are excluded conservatively.

mod aggregate;
mod atomic;
mod clear;
mod summary;

pub use aggregate::{Aggregate, AggregateError, EvidenceKind, EvidenceRef, Metric};
pub use clear::{
    clear_memory, delete_history, ClearOutcome, DeleteHistoryConfirmation, HistoryStore,
};
pub use summary::{build_summary, SessionState, SummaryPoint, MAX_POINTS};

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const CUTOFF_FILE: &str = "forget-cutoff.json";
const SNAPSHOT_FILE: &str = "memory-snapshot.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CutoffState {
    /// No cutoff file: memory was never forgotten.
    Absent,
    Value(u64),
    /// Unreadable marker: fails closed, nothing is admitted.
    Corrupt,
}

impl CutoffState {
    /// True when a source with this timestamp may be learned from.
    pub fn admits(&self, source_ts: u64) -> bool {
        match self {
            CutoffState::Absent => true,
            CutoffState::Value(c) => source_ts > *c,
            CutoffState::Corrupt => false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum MemoryError {
    CutoffCorrupt,
    Io(String),
}

impl From<std::io::Error> for MemoryError {
    fn from(e: std::io::Error) -> Self {
        MemoryError::Io(e.to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub schema_version: u32,
    pub source_fingerprint: String,
    /// Cutoff in force when the snapshot was built (None: no cutoff existed).
    pub cutoff_at_build: Option<u64>,
    /// Opaque aggregates; `null` members stay `null` (unknown stays unknown).
    pub payload: serde_json::Value,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unavailable {
    Missing,
    Corrupt,
    SchemaMismatch,
    FingerprintMismatch,
    BehindCutoff,
    CutoffCorrupt,
}

#[derive(Debug, PartialEq)]
pub enum SnapshotRead {
    Valid(Snapshot),
    Unavailable(Unavailable),
}

#[derive(Serialize, Deserialize)]
struct CutoffFile {
    cutoff: u64,
}

#[derive(Serialize, Deserialize)]
struct SnapshotFile {
    schema_version: u32,
    source_fingerprint: String,
    cutoff_at_build: Option<u64>,
    payload: serde_json::Value,
}

pub struct MemoryStore {
    dir: PathBuf,
}

impl MemoryStore {
    pub const SCHEMA_VERSION: u32 = 1;

    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    fn cutoff_path(&self) -> PathBuf {
        self.dir.join(CUTOFF_FILE)
    }

    fn snapshot_path(&self) -> PathBuf {
        self.dir.join(SNAPSHOT_FILE)
    }

    pub fn cutoff(&self) -> CutoffState {
        match fs::read(self.cutoff_path()) {
            Ok(bytes) => match serde_json::from_slice::<CutoffFile>(&bytes) {
                Ok(f) => CutoffState::Value(f.cutoff),
                Err(_) => CutoffState::Corrupt,
            },
            Err(e) if e.kind() == ErrorKind::NotFound => CutoffState::Absent,
            // Present but unreadable: fail closed.
            Err(_) => CutoffState::Corrupt,
        }
    }

    /// Durably advance the cutoff to `max(existing, requested)`, then delete
    /// the derived snapshot. Returns the cutoff now in force. A corrupt cutoff
    /// is neither repaired nor overwritten.
    pub fn forget(&self, requested: u64) -> Result<u64, MemoryError> {
        let effective = match self.cutoff() {
            CutoffState::Corrupt => return Err(MemoryError::CutoffCorrupt),
            CutoffState::Absent => requested,
            CutoffState::Value(c) => c.max(requested),
        };
        fs::create_dir_all(&self.dir)?;
        let bytes = serde_json::to_vec(&CutoffFile { cutoff: effective }).expect("serialize");
        atomic::write(&self.cutoff_path(), &bytes)?;
        // Cutoff is durable; only now discard derived data.
        let snap = self.snapshot_path();
        for p in [atomic::tmp_path(&snap), snap] {
            match fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(effective)
    }

    /// Atomically replace the snapshot. Refused while the cutoff is corrupt.
    pub fn write_snapshot(
        &self,
        source_fingerprint: &str,
        payload: serde_json::Value,
    ) -> Result<(), MemoryError> {
        let cutoff_at_build = match self.cutoff() {
            CutoffState::Corrupt => return Err(MemoryError::CutoffCorrupt),
            CutoffState::Absent => None,
            CutoffState::Value(c) => Some(c),
        };
        fs::create_dir_all(&self.dir)?;
        let file = SnapshotFile {
            schema_version: Self::SCHEMA_VERSION,
            source_fingerprint: source_fingerprint.to_string(),
            cutoff_at_build,
            payload,
        };
        let bytes = serde_json::to_vec(&file).expect("serialize");
        atomic::write(&self.snapshot_path(), &bytes)?;
        Ok(())
    }

    /// Admit the snapshot only when complete, of the known schema, matching
    /// the expected source fingerprint, and not older than the current cutoff.
    pub fn read_snapshot(&self, expected_fingerprint: &str) -> SnapshotRead {
        use SnapshotRead::Unavailable as U;
        let cutoff = self.cutoff();
        if cutoff == CutoffState::Corrupt {
            return U(Unavailable::CutoffCorrupt);
        }
        let bytes = match fs::read(self.snapshot_path()) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => return U(Unavailable::Missing),
            Err(_) => return U(Unavailable::Corrupt),
        };
        let file: SnapshotFile = match serde_json::from_slice(&bytes) {
            Ok(f) => f,
            Err(_) => return U(Unavailable::Corrupt),
        };
        if file.schema_version != Self::SCHEMA_VERSION {
            return U(Unavailable::SchemaMismatch);
        }
        if file.source_fingerprint != expected_fingerprint {
            return U(Unavailable::FingerprintMismatch);
        }
        if let CutoffState::Value(c) = cutoff {
            if file.cutoff_at_build.is_none_or(|b| b < c) {
                return U(Unavailable::BehindCutoff);
            }
        }
        SnapshotRead::Valid(Snapshot {
            schema_version: file.schema_version,
            source_fingerprint: file.source_fingerprint,
            cutoff_at_build: file.cutoff_at_build,
            payload: file.payload,
        })
    }
}
