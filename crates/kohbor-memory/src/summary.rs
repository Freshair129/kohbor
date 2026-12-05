//! MEM-004: completed-session summary, at most 3 evidence-linked points.
//!
//! Ordering (design choice, NOTES.md): select by evidence count descending,
//! ties by timestamp ascending, metric order, first source id; emit the
//! selected points in chronological order with the same tie-break. Empty
//! when the session is incomplete or no admitted evidence exists.

use crate::{Aggregate, CutoffState, EvidenceRef, Metric};

pub const MAX_POINTS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Complete,
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryPoint {
    pub metric: Metric,
    pub count: u64,
    pub timestamp: u64,
    pub evidence: Vec<EvidenceRef>,
}

pub fn build_summary(
    session: SessionState,
    aggregates: &[Aggregate],
    cutoff: &CutoffState,
) -> Vec<SummaryPoint> {
    if session != SessionState::Complete {
        return Vec::new();
    }
    let mut points: Vec<SummaryPoint> = aggregates
        .iter()
        // Re-check the cutoff: evidence may have been forgotten since build.
        .filter(|a| {
            !a.evidence().is_empty() && a.evidence().iter().all(|e| cutoff.admits(e.source_ts))
        })
        .map(|a| SummaryPoint {
            metric: a.metric(),
            count: a.count(),
            timestamp: a.latest_ts(),
            evidence: a.evidence().to_vec(),
        })
        .collect();
    // Selection rank: count desc, then the chronological tie-break below.
    points.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| chrono_key(a).cmp(&chrono_key(b)))
    });
    points.truncate(MAX_POINTS);
    // Output order: timestamp asc, metric, first evidence source id.
    points.sort_by(|a, b| chrono_key(a).cmp(&chrono_key(b)));
    points
}

fn chrono_key(p: &SummaryPoint) -> (u64, Metric, &str, usize) {
    let first = p
        .evidence
        .first()
        .map(|e| e.source_id.as_str())
        .unwrap_or("");
    (p.timestamp, p.metric, first, p.evidence.len())
}
