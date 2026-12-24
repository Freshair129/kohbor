//! LAB-004: the full match recorder. Lab builds only, `KOHBOR_LAB=1`, and the saved switch
//! `lab/match-recorder.json` (off by default). With any of them off nothing is created and nothing runs.
//!
//! One recording is one game: `header.json`, `gsi.jsonl.gz` and `footer.json` under
//! `lab/match-recorder/matches/<capture_id>/`. Payloads are redacted on a worker thread before they
//! reach disk, stay on the machine and are never logged. A missing footer means "ended unknown".
//! The LAB-003 facts (build record, run id, monotonic clock) are passed in by `lab.rs`.

pub(crate) mod config;
pub(crate) mod dota_build;
pub(crate) mod recorder;
pub(crate) mod redact;
pub(crate) mod service;
pub(crate) mod slim;

#[cfg(test)]
mod tests;
