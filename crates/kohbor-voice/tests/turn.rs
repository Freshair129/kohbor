use kohbor_voice::turn::*;

fn started(m: &mut TurnMachine, now: u64) -> Generation {
    match m.press(now, true) {
        Outcome::Started { generation, .. } => generation,
        o => panic!("{o:?}"),
    }
}

fn listening(m: &mut TurnMachine, now: u64) -> Generation {
    let g = started(m, now);
    assert_eq!(
        m.ready(g),
        Outcome::Advanced {
            generation: g,
            phase: Phase::Listening
        }
    );
    g
}

#[test]
fn constants_match_requirement_text() {
    assert_eq!(MIN_HOLD_MS, 250);
    assert_eq!(MAX_HOLD_MS, 15_000);
}

#[test]
fn press_without_opt_in_starts_nothing() {
    let mut m = TurnMachine::new();
    assert_eq!(m.press(0, false), Outcome::Rejected(Rejection::MicDisabled));
    assert_eq!(m.phase(), None);
    assert_eq!(m.generation(), None);
}

#[test]
fn press_starts_preparing_turn() {
    let mut m = TurnMachine::new();
    let g = started(&mut m, 10);
    assert_eq!(m.phase(), Some(Phase::Preparing));
    assert_eq!(m.generation(), Some(g));
}

#[test]
fn repeat_held_press_does_no_work() {
    let mut m = TurnMachine::new();
    let g = listening(&mut m, 0);
    assert_eq!(m.press(100, true), Outcome::Ignored);
    assert_eq!(m.generation(), Some(g));
    assert_eq!(m.phase(), Some(Phase::Listening));
}

#[test]
fn unmatched_release_does_no_work() {
    let mut m = TurnMachine::new();
    assert_eq!(m.release(5), Outcome::Ignored);
    assert_eq!(m.phase(), None);
}

#[test]
fn hold_under_250_is_short_input() {
    let mut m = TurnMachine::new();
    let g = listening(&mut m, 1000);
    assert_eq!(
        m.release(1249),
        Outcome::Ended {
            generation: g,
            reason: EndReason::ShortInput
        }
    );
    assert_eq!(m.phase(), None);
}

#[test]
fn hold_of_exactly_250_is_accepted() {
    let mut m = TurnMachine::new();
    let g = listening(&mut m, 1000);
    assert_eq!(
        m.release(1250),
        Outcome::Advanced {
            generation: g,
            phase: Phase::Decoding
        }
    );
}

#[test]
fn cap_at_15s_moves_to_decoding_and_later_release_is_no_work() {
    let mut m = TurnMachine::new();
    let g = listening(&mut m, 0);
    assert_eq!(m.tick(14_999), Outcome::Ignored);
    assert_eq!(
        m.tick(15_000),
        Outcome::Advanced {
            generation: g,
            phase: Phase::Decoding
        }
    );
    assert_eq!(m.release(20_000), Outcome::Ignored);
    assert_eq!(m.phase(), Some(Phase::Decoding));
}

#[test]
fn tick_does_nothing_outside_listening() {
    let mut m = TurnMachine::new();
    started(&mut m, 0);
    assert_eq!(m.tick(99_999), Outcome::Ignored);
    assert_eq!(m.phase(), Some(Phase::Preparing));
}

#[test]
fn happy_path_to_completion() {
    let mut m = TurnMachine::new();
    let g = listening(&mut m, 0);
    m.release(300);
    assert_eq!(
        m.transcript_admitted(g),
        Outcome::Advanced {
            generation: g,
            phase: Phase::Answering
        }
    );
    assert_eq!(
        m.answer_admitted(g),
        Outcome::Advanced {
            generation: g,
            phase: Phase::Speaking
        }
    );
    assert_eq!(
        m.completed(g),
        Outcome::Ended {
            generation: g,
            reason: EndReason::Completed
        }
    );
    assert_eq!(m.phase(), None);
}

#[test]
fn out_of_order_callbacks_are_ignored() {
    let mut m = TurnMachine::new();
    let g = listening(&mut m, 0);
    assert_eq!(m.answer_admitted(g), Outcome::Ignored);
    assert_eq!(m.completed(g), Outcome::Ignored);
    assert_eq!(m.ready(g), Outcome::Ignored);
    assert_eq!(m.phase(), Some(Phase::Listening));
}

#[test]
fn new_press_while_decoding_supersedes_and_late_callback_is_fenced() {
    let mut m = TurnMachine::new();
    let old = listening(&mut m, 0);
    m.release(300);
    assert_eq!(m.phase(), Some(Phase::Decoding));
    let out = m.press(400, true);
    let new = match out {
        Outcome::Started {
            generation,
            superseded,
        } => {
            assert_eq!(superseded, Some(old));
            generation
        }
        o => panic!("{o:?}"),
    };
    assert!(new > old);
    assert_eq!(m.transcript_admitted(old), Outcome::Ignored);
    assert_eq!(m.answer_admitted(old), Outcome::Ignored);
    assert_eq!(m.completed(old), Outcome::Ignored);
    assert_eq!(m.phase(), Some(Phase::Preparing));
    assert_eq!(m.generation(), Some(new));
}

#[test]
fn supersede_from_answering_and_speaking() {
    for stop_at in [Phase::Answering, Phase::Speaking] {
        let mut m = TurnMachine::new();
        let g = listening(&mut m, 0);
        m.release(300);
        m.transcript_admitted(g);
        if stop_at == Phase::Speaking {
            m.answer_admitted(g);
        }
        assert!(
            matches!(m.press(500, true), Outcome::Started { superseded: Some(s), .. } if s == g)
        );
        assert_eq!(m.completed(g), Outcome::Ignored);
    }
}

#[test]
fn supersede_without_opt_in_is_rejected_and_keeps_turn() {
    let mut m = TurnMachine::new();
    let g = listening(&mut m, 0);
    m.release(300);
    assert_eq!(
        m.press(400, false),
        Outcome::Rejected(Rejection::MicDisabled)
    );
    assert_eq!(m.generation(), Some(g));
}

#[test]
fn cancel_fences_every_active_phase() {
    for steps in 0..5 {
        let mut m = TurnMachine::new();
        let g = started(&mut m, 0);
        if steps >= 1 {
            m.ready(g);
        }
        if steps >= 2 {
            m.release(300);
        }
        if steps >= 3 {
            m.transcript_admitted(g);
        }
        if steps >= 4 {
            m.answer_admitted(g);
        }
        assert_eq!(
            m.cancel(EndReason::CriticalPreempt),
            Outcome::Ended {
                generation: g,
                reason: EndReason::CriticalPreempt
            }
        );
        assert_eq!(m.phase(), None);
        assert_eq!(m.transcript_admitted(g), Outcome::Ignored);
        assert_eq!(m.completed(g), Outcome::Ignored);
        assert_eq!(m.cancel(EndReason::CriticalPreempt), Outcome::Ignored);
    }
}

#[test]
fn late_release_after_cancel_is_unmatched() {
    let mut m = TurnMachine::new();
    listening(&mut m, 0);
    m.cancel(EndReason::AnnouncerPreempt);
    assert_eq!(m.release(400), Outcome::Ignored);
}

#[test]
fn failure_ends_turn_and_stale_failure_is_ignored() {
    let mut m = TurnMachine::new();
    let old = started(&mut m, 0);
    assert_eq!(
        m.fail(old, EndReason::OpenTimeout),
        Outcome::Ended {
            generation: old,
            reason: EndReason::OpenTimeout
        }
    );
    let new = started(&mut m, 10);
    assert_eq!(m.fail(old, EndReason::DeviceMissing), Outcome::Ignored);
    assert_eq!(m.generation(), Some(new));
}

#[test]
fn release_while_preparing_ends_turn() {
    let mut m = TurnMachine::new();
    let g = started(&mut m, 0);
    assert_eq!(
        m.release(100),
        Outcome::Ended {
            generation: g,
            reason: EndReason::ShortInput
        }
    );
    let g2 = started(&mut m, 1000);
    assert_eq!(
        m.release(1400),
        Outcome::Ended {
            generation: g2,
            reason: EndReason::ReleasedWhilePreparing
        }
    );
}

#[test]
fn press_after_end_starts_new_generation() {
    let mut m = TurnMachine::new();
    let a = started(&mut m, 0);
    m.cancel(EndReason::UserCancel);
    let b = started(&mut m, 5);
    assert!(b > a);
}
