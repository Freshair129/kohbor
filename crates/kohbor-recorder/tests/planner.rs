use kohbor_recorder::*;

fn iv(a: u64, b: u64) -> Interval {
    Interval {
        start_ms: a,
        end_ms: b,
    }
}
fn ctx() -> SessionContext {
    SessionContext {
        epoch: 3,
        owner: "me".into(),
    }
}
fn ev(id: &str, at: u64) -> CandidateEvent {
    CandidateEvent {
        event_id: id.into(),
        at_ms: at,
        admitted: true,
        session_bound: true,
        session_epoch: 3,
        owner: Some("me".into()),
    }
}
fn saved(a: u64, b: u64) -> SaveOutcome {
    SaveOutcome::Saved {
        measured: Some(iv(a, b)),
    }
}

#[test]
fn window_is_30s_pre_15s_post() {
    let w = plan_window(100_000);
    assert_eq!(w.requested, iv(70_000, 115_000));
    assert_eq!(w.earliest_save_at_ms, 115_000);
}

#[test]
fn window_start_clamps_at_zero() {
    assert_eq!(plan_window(10_000).requested, iv(0, 25_000));
}

#[test]
fn exact_save_is_full_and_exact() {
    let r = iv(70_000, 115_000);
    assert_eq!(
        compute_coverage(r, saved(70_000, 115_000)),
        Coverage::Full {
            saved: r,
            exact_trim: true
        }
    );
}

#[test]
fn whole_buffer_save_is_full_but_not_exact_trim() {
    let r = iv(70_000, 115_000);
    assert_eq!(
        compute_coverage(r, saved(0, 200_000)),
        Coverage::Full {
            saved: iv(0, 200_000),
            exact_trim: false
        }
    );
}

#[test]
fn short_pre_reports_actual_coverage() {
    let c = compute_coverage(iv(70_000, 115_000), saved(80_000, 115_000));
    assert_eq!(
        c,
        Coverage::Partial {
            covered: iv(80_000, 115_000),
            covered_ms: 35_000,
            requested_ms: 45_000,
            reasons: vec![PartialReason::BufferShortPre]
        }
    );
}

#[test]
fn short_post_and_both() {
    let c = compute_coverage(iv(70_000, 115_000), saved(70_000, 100_000));
    assert!(
        matches!(&c, Coverage::Partial { reasons, covered_ms: 30_000, .. }
        if reasons == &vec![PartialReason::BufferShortPost])
    );
    let c = compute_coverage(iv(70_000, 115_000), saved(75_000, 100_000));
    assert!(
        matches!(&c, Coverage::Partial { reasons, covered_ms: 25_000, .. }
        if reasons == &vec![PartialReason::BufferShortPre, PartialReason::BufferShortPost])
    );
}

#[test]
fn timeout_and_failure_are_never_clips() {
    let r = iv(0, 10);
    assert_eq!(
        compute_coverage(r, SaveOutcome::TimedOut),
        Coverage::NotSaved(NotSavedReason::SaveTimedOut)
    );
    assert_eq!(
        compute_coverage(r, SaveOutcome::Failed),
        Coverage::NotSaved(NotSavedReason::SaveFailed)
    );
}

#[test]
fn unmeasured_save_is_never_full() {
    assert_eq!(
        compute_coverage(iv(0, 10), SaveOutcome::Saved { measured: None }),
        Coverage::NotSaved(NotSavedReason::Unmeasured)
    );
}

#[test]
fn invalid_and_disjoint_measurements() {
    let r = iv(70_000, 115_000);
    assert_eq!(
        compute_coverage(r, saved(90_000, 90_000)),
        Coverage::NotSaved(NotSavedReason::InvalidMeasurement)
    );
    assert_eq!(
        compute_coverage(r, saved(100_000, 90_000)),
        Coverage::NotSaved(NotSavedReason::InvalidMeasurement)
    );
    assert_eq!(
        compute_coverage(r, saved(0, 70_000)),
        Coverage::NotSaved(NotSavedReason::NoOverlap)
    );
    assert_eq!(
        compute_coverage(r, saved(115_000, 200_000)),
        Coverage::NotSaved(NotSavedReason::NoOverlap)
    );
}

#[test]
fn coverage_property_sweep() {
    // Exhaustive small grid: Full iff measured contains requested; covered never exceeds either.
    let r = iv(20, 50);
    for a in (0..80).step_by(5) {
        for b in (a + 5..90).step_by(5) {
            match compute_coverage(r, saved(a, b)) {
                Coverage::Full { .. } => assert!(a <= 20 && b >= 50),
                Coverage::Partial {
                    covered,
                    covered_ms,
                    requested_ms,
                    reasons,
                } => {
                    assert!(!(a <= 20 && b >= 50));
                    assert!(covered_ms <= requested_ms && covered_ms <= b - a);
                    assert_eq!(covered_ms, covered.len_ms());
                    assert!(!reasons.is_empty());
                }
                Coverage::NotSaved(NotSavedReason::NoOverlap) => assert!(b <= 20 || a >= 50),
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn eligible_event_plans_window() {
    assert_eq!(
        plan_clip(&ctx(), &ev("multi_kill", 100_000))
            .unwrap()
            .requested,
        iv(70_000, 115_000)
    );
}

#[test]
fn rejections() {
    let c = ctx();
    let mut e = ev("x", 1);
    e.admitted = false;
    assert_eq!(plan_clip(&c, &e), Err(Rejection::NotAdmitted));
    let mut e = ev("x", 1);
    e.session_bound = false;
    assert_eq!(plan_clip(&c, &e), Err(Rejection::OutOfSession));
    let mut e = ev("x", 1);
    e.session_epoch = 2;
    assert_eq!(plan_clip(&c, &e), Err(Rejection::StaleEpoch));
    e.session_epoch = 4;
    assert_eq!(plan_clip(&c, &e), Err(Rejection::FutureEpoch));
    let mut e = ev("x", 1);
    e.owner = Some("other".into());
    assert_eq!(plan_clip(&c, &e), Err(Rejection::WrongOwner));
    e.owner = None;
    assert_eq!(plan_clip(&c, &e), Err(Rejection::UnknownOwner));
}

#[test]
fn eligibility_ignores_whether_announcer_voiced_it() {
    // Two admitted events on one tick; the announcer voices only the first.
    // The voiced flag lives outside CandidateEvent, so both qualify identically.
    let tick = [
        (ev("multi_kill", 50_000), true),
        (ev("hero_kill", 50_000), false),
    ];
    for (e, _voiced) in &tick {
        assert!(plan_clip(&ctx(), e).is_ok());
    }
}
