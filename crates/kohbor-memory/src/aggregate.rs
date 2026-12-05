//! MEM-001: evidence-supported local aggregates. See NOTES.md (design choices).

use crate::CutoffState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvidenceKind {
    JournalEvent,
    HistoryRecord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Metric {
    SessionsObserved,
    EventsObserved,
}

impl Metric {
    /// Closed set of supported metrics; anything else (winrate, death cause,
    /// rating, style) is refused instead of being guessed.
    pub fn parse(name: &str) -> Result<Metric, AggregateError> {
        match name {
            "sessions_observed" => Ok(Metric::SessionsObserved),
            "events_observed" => Ok(Metric::EventsObserved),
            other => Err(AggregateError::Unsupported(other.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EvidenceRef {
    pub kind: EvidenceKind,
    pub source_id: String,
    pub source_ts: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AggregateError {
    NoEvidence,
    EmptySourceId,
    DuplicateEvidence,
    Unsupported(String),
    ForgottenEvidence,
    CutoffCorrupt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate {
    metric: Metric,
    evidence: Vec<EvidenceRef>,
}

impl Aggregate {
    pub fn new(
        metric: Metric,
        mut evidence: Vec<EvidenceRef>,
        cutoff: &CutoffState,
    ) -> Result<Aggregate, AggregateError> {
        if evidence.is_empty() {
            return Err(AggregateError::NoEvidence);
        }
        if evidence.iter().any(|e| e.source_id.trim().is_empty()) {
            return Err(AggregateError::EmptySourceId);
        }
        if *cutoff == CutoffState::Corrupt {
            return Err(AggregateError::CutoffCorrupt);
        }
        if evidence.iter().any(|e| !cutoff.admits(e.source_ts)) {
            return Err(AggregateError::ForgottenEvidence);
        }
        evidence.sort();
        // Same (kind, source_id) twice would inflate the count.
        if evidence
            .windows(2)
            .any(|w| w[0].kind == w[1].kind && w[0].source_id == w[1].source_id)
        {
            return Err(AggregateError::DuplicateEvidence);
        }
        Ok(Aggregate { metric, evidence })
    }
    pub fn metric(&self) -> Metric {
        self.metric
    }
    pub fn evidence(&self) -> &[EvidenceRef] {
        &self.evidence
    }
    /// Number of distinct evidence items; there is no free-form value.
    pub fn count(&self) -> u64 {
        self.evidence.len() as u64
    }
    pub fn latest_ts(&self) -> u64 {
        self.evidence.iter().map(|e| e.source_ts).max().unwrap_or(0)
    }
}
