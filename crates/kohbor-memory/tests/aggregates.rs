//! MEM-001 / MEM-004 / MEM-005 synthetic tests. Fixtures are opaque ids only:
//! no player names, account ids or Steam ids.
use kohbor_memory::*;
use std::fs;
use std::path::PathBuf;

fn ev(kind: EvidenceKind, id: &str, ts: u64) -> EvidenceRef {
    EvidenceRef {
        kind,
        source_id: id.to_string(),
        source_ts: ts,
    }
}
fn je(id: &str, ts: u64) -> EvidenceRef {
    ev(EvidenceKind::JournalEvent, id, ts)
}
fn agg(m: Metric, e: Vec<EvidenceRef>) -> Aggregate {
    Aggregate::new(m, e, &CutoffState::Absent).unwrap()
}
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kohbor-memagg-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

// ---- MEM-001 ----
#[test]
fn aggregate_with_evidence_carries_provenance_and_count() {
    let a = agg(
        Metric::EventsObserved,
        vec![je("b", 20), ev(EvidenceKind::HistoryRecord, "a", 10)],
    );
    assert_eq!(a.count(), 2);
    assert_eq!(a.latest_ts(), 20);
    assert_eq!(a.evidence().len(), 2);
    // deterministic order: sorted by (kind, source_id, ts)
    assert_eq!(a.evidence()[0].source_id, "b");
}

#[test]
fn zero_evidence_is_refused() {
    let r = Aggregate::new(Metric::EventsObserved, vec![], &CutoffState::Absent);
    assert_eq!(r, Err(AggregateError::NoEvidence));
}

#[test]
fn missing_provenance_id_is_refused() {
    let r = Aggregate::new(
        Metric::EventsObserved,
        vec![je("", 5)],
        &CutoffState::Absent,
    );
    assert_eq!(r, Err(AggregateError::EmptySourceId));
    let r = Aggregate::new(
        Metric::EventsObserved,
        vec![je("  ", 5)],
        &CutoffState::Absent,
    );
    assert_eq!(r, Err(AggregateError::EmptySourceId));
}

#[test]
fn duplicate_evidence_cannot_inflate_count() {
    let r = Aggregate::new(
        Metric::EventsObserved,
        vec![je("x", 5), je("x", 5)],
        &CutoffState::Absent,
    );
    assert_eq!(r, Err(AggregateError::DuplicateEvidence));
}

#[test]
fn unsupported_metrics_are_refused() {
    assert_eq!(Metric::parse("events_observed"), Ok(Metric::EventsObserved));
    assert_eq!(
        Metric::parse("sessions_observed"),
        Ok(Metric::SessionsObserved)
    );
    for bad in ["winrate", "death_cause", "rating", "style", ""] {
        assert_eq!(
            Metric::parse(bad),
            Err(AggregateError::Unsupported(bad.to_string()))
        );
    }
}

#[test]
fn evidence_at_or_before_cutoff_is_refused() {
    let c = CutoffState::Value(100);
    for ts in [0, 99, 100] {
        let r = Aggregate::new(Metric::EventsObserved, vec![je("x", 101), je("y", ts)], &c);
        assert_eq!(r, Err(AggregateError::ForgottenEvidence), "ts {ts}");
    }
    assert!(Aggregate::new(Metric::EventsObserved, vec![je("x", 101)], &c).is_ok());
}

#[test]
fn corrupt_cutoff_fails_closed() {
    let r = Aggregate::new(
        Metric::EventsObserved,
        vec![je("x", 5)],
        &CutoffState::Corrupt,
    );
    assert_eq!(r, Err(AggregateError::CutoffCorrupt));
}

// ---- MEM-004 ----
#[test]
fn summary_has_at_most_three_points_each_linked_and_timestamped() {
    let aggs: Vec<Aggregate> = (0..6)
        .map(|i| agg(Metric::EventsObserved, vec![je(&format!("e{i}"), 10 + i)]))
        .collect();
    let s = build_summary(SessionState::Complete, &aggs, &CutoffState::Absent);
    assert_eq!(s.len(), MAX_POINTS);
    for p in &s {
        assert!(!p.evidence.is_empty());
        assert_eq!(
            p.timestamp,
            p.evidence.iter().map(|e| e.source_ts).max().unwrap()
        );
        assert_eq!(p.count as usize, p.evidence.len());
    }
}

#[test]
fn summary_is_empty_without_evidence_or_for_incomplete_session() {
    assert!(build_summary(SessionState::Complete, &[], &CutoffState::Absent).is_empty());
    let a = agg(Metric::EventsObserved, vec![je("e", 10)]);
    assert!(build_summary(SessionState::Incomplete, &[a], &CutoffState::Absent).is_empty());
}

#[test]
fn summary_ordering_and_tie_break_are_deterministic() {
    // rank: count desc, then timestamp asc, then metric, then first source id
    let big = agg(Metric::EventsObserved, vec![je("g1", 50), je("g2", 60)]);
    let t_early = agg(Metric::SessionsObserved, vec![je("s", 5)]);
    let t_late_a = agg(Metric::EventsObserved, vec![je("a", 9)]);
    let t_late_b = agg(Metric::EventsObserved, vec![je("b", 9)]);
    let fwd = [
        t_late_b.clone(),
        big.clone(),
        t_late_a.clone(),
        t_early.clone(),
    ];
    let rev = [
        t_early.clone(),
        t_late_a.clone(),
        big.clone(),
        t_late_b.clone(),
    ];
    let s1 = build_summary(SessionState::Complete, &fwd, &CutoffState::Absent);
    let s2 = build_summary(SessionState::Complete, &rev, &CutoffState::Absent);
    assert_eq!(s1, s2);
    // selected: big (count 2), t_early (ts 5), t_late_a (ts 9, id a); t_late_b dropped.
    // output is chronological (timestamp asc, same tie-break).
    let ids: Vec<&str> = s1
        .iter()
        .map(|p| p.evidence[0].source_id.as_str())
        .collect();
    assert_eq!(ids, vec!["s", "a", "g1"]);
}

#[test]
fn summary_drops_points_whose_evidence_was_forgotten_since() {
    let old = agg(Metric::EventsObserved, vec![je("old", 10)]);
    let new = agg(Metric::EventsObserved, vec![je("new", 200)]);
    let s = build_summary(
        SessionState::Complete,
        &[old, new],
        &CutoffState::Value(100),
    );
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].evidence[0].source_id, "new");
    let none = build_summary(
        SessionState::Complete,
        &[agg(Metric::EventsObserved, vec![je("o", 1)])],
        &CutoffState::Corrupt,
    );
    assert!(none.is_empty());
}

// ---- MEM-005 ----
struct FakeHistory {
    records: Vec<&'static str>,
    delete_calls: usize,
}
impl HistoryStore for FakeHistory {
    fn delete_all(&mut self) -> Result<(), String> {
        self.delete_calls += 1;
        self.records.clear();
        Ok(())
    }
}

#[test]
fn clear_memory_forgets_derived_data_and_leaves_history() {
    let d = dir("clear");
    let store = MemoryStore::new(&d);
    store
        .write_snapshot("fp", serde_json::json!({"k": 1}))
        .unwrap();
    let history = FakeHistory {
        records: vec!["h1", "h2"],
        delete_calls: 0,
    };
    let mut aggs = vec![agg(Metric::EventsObserved, vec![je("e", 5)])];
    let out = clear_memory(&store, 1000, &mut aggs).unwrap();
    assert_eq!(out.cutoff, 1000);
    assert_eq!(out.aggregates_cleared, 1);
    assert!(out.history_untouched);
    assert!(aggs.is_empty());
    assert_eq!(store.cutoff(), CutoffState::Value(1000));
    assert!(matches!(
        store.read_snapshot("fp"),
        SnapshotRead::Unavailable(_)
    ));
    assert_eq!(history.records.len(), 2);
    assert_eq!(history.delete_calls, 0);
}

#[test]
fn history_is_deleted_only_with_explicit_confirmation() {
    let mut history = FakeHistory {
        records: vec!["h1", "h2"],
        delete_calls: 0,
    };
    delete_history(
        &mut history,
        DeleteHistoryConfirmation::explicit_user_request(),
    )
    .unwrap();
    assert!(history.records.is_empty());
    assert_eq!(history.delete_calls, 1);
}

#[test]
fn delete_history_does_not_touch_memory_cutoff_or_snapshot() {
    let d = dir("histonly");
    let store = MemoryStore::new(&d);
    store.write_snapshot("fp", serde_json::json!({})).unwrap();
    let mut history = FakeHistory {
        records: vec!["h"],
        delete_calls: 0,
    };
    delete_history(
        &mut history,
        DeleteHistoryConfirmation::explicit_user_request(),
    )
    .unwrap();
    assert_eq!(store.cutoff(), CutoffState::Absent);
    assert!(matches!(store.read_snapshot("fp"), SnapshotRead::Valid(_)));
}

#[test]
fn clear_memory_with_corrupt_cutoff_keeps_aggregates_and_errors() {
    let d = dir("clearcorrupt");
    fs::write(d.join("forget-cutoff.json"), b"garbage").unwrap();
    let store = MemoryStore::new(&d);
    let mut aggs = vec![agg(Metric::EventsObserved, vec![je("e", 5)])];
    assert_eq!(
        clear_memory(&store, 10, &mut aggs),
        Err(MemoryError::CutoffCorrupt)
    );
    assert_eq!(aggs.len(), 1);
}
