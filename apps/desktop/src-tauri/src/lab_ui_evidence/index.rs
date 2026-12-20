//! Append-only index output and hash-chain verification.

use super::ids::RunId;
use super::model::IndexLine;
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// A verifier result. A bad or incomplete final append is ignored without invalidating earlier
/// lines; corruption before the tail is never silently repaired.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ChainVerification {
    Verified {
        lines: u64,
    },
    TruncatedLastLine {
        verified_lines: u64,
        dropped_line: u64,
    },
    Gap {
        expected: u64,
        found: u64,
    },
    ChainBroken {
        line: u64,
        reason: ChainBreakReason,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChainBreakReason {
    InvalidJson,
    InvalidRecord,
    PreviousHashMismatch,
    UnexpectedRunId,
    FirstLineNotRunStarted,
    InvalidSequence,
}

/// Append a typed line only when its ordinal, run, and previous hash match this writer's state.
/// One serialized object plus LF is passed to `write_all`; the writer is flushed before state is
/// advanced. A failed append poisons this writer so a caller cannot append behind a partial tail.
pub(crate) struct IndexWriter<W> {
    output: W,
    run_id: RunId,
    previous_hash: String,
    next_line: u64,
    poisoned: bool,
}

impl<W: Write> IndexWriter<W> {
    pub(crate) fn new(
        output: W,
        run_id: RunId,
        run_json_sha256: String,
    ) -> Result<Self, IndexError> {
        if !valid_sha256(&run_json_sha256) {
            return Err(IndexError::InvalidInitialHash);
        }
        Ok(Self {
            output,
            run_id,
            previous_hash: run_json_sha256,
            next_line: 1,
            poisoned: false,
        })
    }

    pub(crate) fn append(&mut self, line: &IndexLine) -> Result<String, IndexError> {
        if self.poisoned {
            return Err(IndexError::Poisoned);
        }
        line.validate().map_err(|_| IndexError::InvalidLine)?;
        if line.n() != self.next_line {
            return Err(IndexError::WrongSequence {
                expected: self.next_line,
                found: line.n(),
            });
        }
        if self.next_line == u64::MAX {
            return Err(IndexError::SequenceExhausted);
        }
        if line.run_id() != &self.run_id {
            return Err(IndexError::WrongRunId);
        }
        if line.prev_sha256() != self.previous_hash {
            return Err(IndexError::WrongPreviousHash);
        }
        if self.next_line == 1 && !matches!(line, IndexLine::RunStarted { .. }) {
            return Err(IndexError::FirstLineMustStartRun);
        }

        let payload = serde_json::to_vec(line).map_err(IndexError::Serialize)?;
        let line_hash = sha256(&payload);
        let mut encoded = payload;
        encoded.push(b'\n');
        if let Err(error) = self
            .output
            .write_all(&encoded)
            .and_then(|()| self.output.flush())
        {
            self.poisoned = true;
            return Err(IndexError::Io(error));
        }
        self.previous_hash = line_hash.clone();
        self.next_line += 1;
        Ok(line_hash)
    }

    pub(crate) fn into_inner(self) -> W {
        self.output
    }
}

impl IndexWriter<fs::File> {
    /// Create a new index exclusively. An existing file is never truncated or reopened for
    /// writing, so a caller must explicitly verify and resume an existing run by another path.
    pub(crate) fn create(
        path: &Path,
        run_id: RunId,
        run_json_sha256: String,
    ) -> Result<Self, IndexError> {
        if !valid_sha256(&run_json_sha256) {
            return Err(IndexError::InvalidInitialHash);
        }
        let output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(IndexError::Io)?;
        Self::new(output, run_id, run_json_sha256)
    }
}

/// Verify the exact bytes of every complete index line. Only the last invalid JSON object may be
/// reported as a dropped partial append; line bytes before it remain unchanged and verifiable.
pub(crate) fn verify_chain(path: impl AsRef<Path>) -> io::Result<ChainVerification> {
    let bytes = fs::read(path)?;
    if bytes.is_empty() {
        return Ok(ChainVerification::Verified { lines: 0 });
    }

    let segments: Vec<&[u8]> = bytes.split(|byte| *byte == b'\n').collect();
    let has_terminal_lf = bytes.last() == Some(&b'\n');
    let line_count = segments
        .len()
        .saturating_sub(if has_terminal_lf { 1 } else { 0 });
    let mut expected_hash: Option<String> = None;
    let mut expected_run: Option<RunId> = None;
    let mut verified = 0_u64;

    for (index, raw_line) in segments.iter().take(line_count).enumerate() {
        let physical_line = u64::try_from(index).unwrap_or(u64::MAX).saturating_add(1);
        let parsed = serde_json::from_slice::<IndexLine>(raw_line);
        let line = match parsed {
            Ok(line) => line,
            Err(_) if index + 1 == line_count => {
                return Ok(ChainVerification::TruncatedLastLine {
                    verified_lines: verified,
                    dropped_line: physical_line,
                });
            }
            Err(_) => {
                return Ok(ChainVerification::ChainBroken {
                    line: physical_line,
                    reason: ChainBreakReason::InvalidJson,
                });
            }
        };
        if line.n() != physical_line {
            if line.n() > physical_line {
                return Ok(ChainVerification::Gap {
                    expected: physical_line,
                    found: line.n(),
                });
            }
            return Ok(ChainVerification::ChainBroken {
                line: physical_line,
                reason: ChainBreakReason::InvalidSequence,
            });
        }
        if line.validate().is_err() {
            return Ok(ChainVerification::ChainBroken {
                line: physical_line,
                reason: ChainBreakReason::InvalidRecord,
            });
        }
        if let Some(run_id) = expected_run.as_ref() {
            if line.run_id() != run_id {
                return Ok(ChainVerification::ChainBroken {
                    line: physical_line,
                    reason: ChainBreakReason::UnexpectedRunId,
                });
            }
        } else if !matches!(line, IndexLine::RunStarted { .. }) {
            return Ok(ChainVerification::ChainBroken {
                line: physical_line,
                reason: ChainBreakReason::FirstLineNotRunStarted,
            });
        }

        let correct_previous_hash = match expected_hash.as_ref() {
            Some(hash) => line.prev_sha256() == hash,
            None => match &line {
                IndexLine::RunStarted {
                    run_json_sha256, ..
                } => line.prev_sha256() == run_json_sha256,
                _ => false,
            },
        };
        if !correct_previous_hash {
            return Ok(ChainVerification::ChainBroken {
                line: physical_line,
                reason: ChainBreakReason::PreviousHashMismatch,
            });
        }
        if expected_run.is_none() {
            expected_run = Some(line.run_id().clone());
        }
        expected_hash = Some(sha256(raw_line));
        verified = verified.saturating_add(1);
    }

    Ok(ChainVerification::Verified { lines: verified })
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format!("{digest:x}")
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[derive(Debug)]
pub(crate) enum IndexError {
    InvalidInitialHash,
    InvalidLine,
    WrongSequence { expected: u64, found: u64 },
    WrongRunId,
    WrongPreviousHash,
    FirstLineMustStartRun,
    SequenceExhausted,
    Poisoned,
    Serialize(serde_json::Error),
    Io(io::Error),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInitialHash => f.write_str("invalid run.json SHA-256"),
            Self::InvalidLine => f.write_str("invalid index record"),
            Self::WrongSequence { expected, found } => {
                write!(f, "index line sequence {found} does not match {expected}")
            }
            Self::WrongRunId => f.write_str("index line belongs to another run"),
            Self::WrongPreviousHash => f.write_str("index line has the wrong previous hash"),
            Self::FirstLineMustStartRun => f.write_str("first index line must start the run"),
            Self::SequenceExhausted => f.write_str("index line sequence exhausted"),
            Self::Poisoned => f.write_str("index writer failed and cannot append again"),
            Self::Serialize(error) => write!(f, "index serialization failed: {error}"),
            Self::Io(error) => write!(f, "index append failed: {error}"),
        }
    }
}

impl std::error::Error for IndexError {}
