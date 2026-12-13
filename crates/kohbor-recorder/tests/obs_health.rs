use kohbor_recorder::obs_guard::TransportError;
use kohbor_recorder::obs_health::{
    HealthInput, PendingSave, QueueError, RecorderHealth, RecorderStatus, UnavailableReason,
    MAX_PENDING_SAVES, SAVE_TIMEOUT_MS,
};
use kohbor_recorder::{compute_coverage, plan_window, NotSavedReason, SaveOutcome};

fn ready_health() -> RecorderHealth {
    let mut health = RecorderHealth::new();
    health.apply(HealthInput::UserStarted, 1);
    health.apply(HealthInput::Connected, 2);
    health
}

fn pending(save_id: u64, requested_at_ms: u64) -> PendingSave {
    PendingSave {
        save_id,
        event_id: format!("event-{save_id}"),
        requested_at_ms,
    }
}

fn health_at(status: RecorderStatus) -> RecorderHealth {
    let mut health = RecorderHealth::new();
    match status {
        RecorderStatus::Idle => {}
        RecorderStatus::Connecting => {
            health.apply(HealthInput::UserStarted, 1);
        }
        RecorderStatus::Ready => {
            health.apply(HealthInput::UserStarted, 1);
            health.apply(HealthInput::Connected, 2);
        }
        RecorderStatus::Unavailable(reason) => {
            health.apply(HealthInput::UserStarted, 1);
            let input = match reason {
                UnavailableReason::NotRunning => {
                    HealthInput::TransportFailed(TransportError::Disconnected)
                }
                UnavailableReason::AuthLost => HealthInput::AuthRejected,
                UnavailableReason::DiskPressure => HealthInput::DiskLow,
                UnavailableReason::Restarted => HealthInput::ObsRestarted,
                UnavailableReason::ProtocolError => HealthInput::ProtocolFailed,
            };
            health.apply(input, 2);
        }
    }
    assert_eq!(health.status(), status);
    health
}

#[test]
fn ac_obs_004_failure_reasons_are_independent_and_typed() {
    let cases = [
        (
            HealthInput::TransportFailed(TransportError::Io),
            UnavailableReason::NotRunning,
        ),
        (
            HealthInput::TransportFailed(TransportError::TimedOut),
            UnavailableReason::NotRunning,
        ),
        (
            HealthInput::Closed { code: None },
            UnavailableReason::NotRunning,
        ),
        (
            HealthInput::Closed { code: Some(4009) },
            UnavailableReason::AuthLost,
        ),
        (
            HealthInput::Closed { code: Some(4011) },
            UnavailableReason::ProtocolError,
        ),
        (
            HealthInput::Closed { code: Some(1000) },
            UnavailableReason::NotRunning,
        ),
        (
            HealthInput::Closed { code: Some(1001) },
            UnavailableReason::NotRunning,
        ),
        (
            HealthInput::Closed { code: Some(1006) },
            UnavailableReason::NotRunning,
        ),
        (
            HealthInput::Closed { code: Some(3999) },
            UnavailableReason::NotRunning,
        ),
        (
            HealthInput::Closed { code: Some(5000) },
            UnavailableReason::NotRunning,
        ),
        (HealthInput::AuthRejected, UnavailableReason::AuthLost),
        (HealthInput::DiskLow, UnavailableReason::DiskPressure),
        (HealthInput::ObsRestarted, UnavailableReason::Restarted),
        (
            HealthInput::ProtocolFailed,
            UnavailableReason::ProtocolError,
        ),
    ];
    for (input, expected) in cases {
        let mut health = ready_health();
        let transition = health.apply(input, 100);
        assert_eq!(
            transition.to,
            RecorderStatus::Unavailable(expected),
            "input: {input:?}"
        );
    }
}

#[test]
fn ac_obs_004_pending_save_queue_is_bounded_and_rejects_overflow() {
    let mut health = ready_health();
    for save_id in 0..MAX_PENDING_SAVES as u64 {
        assert_eq!(health.enqueue(pending(save_id, 10), 10), Ok(()));
        assert!(health.pending_saves() <= MAX_PENDING_SAVES);
    }
    assert_eq!(health.pending_saves(), MAX_PENDING_SAVES);
    assert_eq!(health.enqueue(pending(100, 10), 10), Err(QueueError::Full));
    assert_eq!(health.pending_saves(), MAX_PENDING_SAVES);
    assert_eq!(
        health.enqueue(pending(0, 10), 10),
        Err(QueueError::Duplicate)
    );
}

#[test]
fn ac_obs_004_queue_rejects_invalid_event_ids_and_future_timestamps() {
    let mut health = ready_health();
    for event_id in [
        String::new(),
        "invalid/event".to_owned(),
        "é".to_owned(),
        "a".repeat(129),
    ] {
        assert_eq!(
            health.enqueue(
                PendingSave {
                    save_id: 100,
                    event_id,
                    requested_at_ms: 10,
                },
                10,
            ),
            Err(QueueError::InvalidEventId)
        );
        assert_eq!(health.pending_saves(), 0);
    }
    assert_eq!(
        health.enqueue(
            PendingSave {
                save_id: 100,
                event_id: "a".repeat(128),
                requested_at_ms: 11,
            },
            10,
        ),
        Err(QueueError::FutureTimestamp)
    );
    assert_eq!(health.pending_saves(), 0);
    assert_eq!(
        health.enqueue(
            PendingSave {
                save_id: 100,
                event_id: "a".repeat(128),
                requested_at_ms: 10,
            },
            10,
        ),
        Ok(())
    );
    assert_eq!(
        health.enqueue(
            PendingSave {
                save_id: 101,
                event_id: "A9._:-".to_owned(),
                requested_at_ms: 10,
            },
            10,
        ),
        Ok(())
    );
}

#[test]
fn ac_obs_004_timeout_expiry_is_inclusive_and_never_a_clip() {
    let mut health = ready_health();
    health
        .enqueue(pending(1, 1_000), 1_000)
        .expect("queued save");
    assert!(health.expire(1_000 + SAVE_TIMEOUT_MS - 1).is_empty());
    let expired = health.expire(1_000 + SAVE_TIMEOUT_MS);
    assert_eq!(expired, vec![(pending(1, 1_000), SaveOutcome::TimedOut)]);
    assert_eq!(health.pending_saves(), 0);
    assert_eq!(
        compute_coverage(plan_window(100_000).requested, expired[0].1),
        kohbor_recorder::Coverage::NotSaved(NotSavedReason::SaveTimedOut)
    );

    health
        .enqueue(pending(2, 5_000), 5_000)
        .expect("queued save");
    assert!(health.expire(4_999).is_empty());
    assert_eq!(health.pending_saves(), 1);
}

#[test]
fn ac_obs_004_entering_unavailable_drains_every_save_as_failed() {
    let mut health = ready_health();
    for save_id in 1..=3 {
        health
            .enqueue(pending(save_id, 10), 10)
            .expect("queued save");
    }
    let transition = health.apply(HealthInput::DiskLow, 20);
    assert_eq!(
        transition.failed_saves,
        vec![
            (pending(1, 10), SaveOutcome::Failed),
            (pending(2, 10), SaveOutcome::Failed),
            (pending(3, 10), SaveOutcome::Failed),
        ]
    );
    assert_eq!(health.pending_saves(), 0);
    assert_eq!(
        health.status(),
        RecorderStatus::Unavailable(UnavailableReason::DiskPressure)
    );
}

#[test]
fn ac_obs_004_unavailable_recorder_refuses_new_saves() {
    let mut health = ready_health();
    health.apply(
        HealthInput::TransportFailed(TransportError::Disconnected),
        5,
    );
    assert_eq!(
        health.enqueue(pending(1, 6), 6),
        Err(QueueError::RecorderUnavailable)
    );
    assert_eq!(health.pending_saves(), 0);
}

#[test]
fn ac_obs_004_unavailable_state_requires_explicit_user_start_to_recover() {
    let mut health = ready_health();
    health.apply(HealthInput::DiskLow, 10);
    let unavailable = health.status();
    for input in [
        HealthInput::Recovered,
        HealthInput::Connected,
        HealthInput::TransportFailed(TransportError::Io),
        HealthInput::Closed { code: Some(4009) },
    ] {
        assert_eq!(health.apply(input, 11).to, unavailable, "input: {input:?}");
    }
    assert_eq!(health.apply(HealthInput::UserStopped, 11).to, unavailable);
    let mut health = health_at(unavailable);
    assert_eq!(
        health.apply(HealthInput::UserStarted, 12).to,
        RecorderStatus::Connecting
    );
    assert_eq!(
        health.apply(HealthInput::Connected, 13).to,
        RecorderStatus::Ready
    );
}

#[test]
fn ac_obs_004_transition_table_is_total_for_every_state_and_input() {
    let states = [
        RecorderStatus::Idle,
        RecorderStatus::Connecting,
        RecorderStatus::Ready,
        RecorderStatus::Unavailable(UnavailableReason::NotRunning),
        RecorderStatus::Unavailable(UnavailableReason::AuthLost),
        RecorderStatus::Unavailable(UnavailableReason::DiskPressure),
        RecorderStatus::Unavailable(UnavailableReason::Restarted),
        RecorderStatus::Unavailable(UnavailableReason::ProtocolError),
    ];
    let inputs = [
        HealthInput::UserStarted,
        HealthInput::Connected,
        HealthInput::TransportFailed(TransportError::Io),
        HealthInput::TransportFailed(TransportError::TimedOut),
        HealthInput::TransportFailed(TransportError::Disconnected),
        HealthInput::Closed { code: None },
        HealthInput::Closed { code: Some(1000) },
        HealthInput::Closed { code: Some(1001) },
        HealthInput::Closed { code: Some(1006) },
        HealthInput::Closed { code: Some(4009) },
        HealthInput::Closed { code: Some(4002) },
        HealthInput::Closed { code: Some(4011) },
        HealthInput::AuthRejected,
        HealthInput::ObsRestarted,
        HealthInput::DiskLow,
        HealthInput::Recovered,
        HealthInput::UserStopped,
        HealthInput::ProtocolFailed,
    ];

    for status in states {
        for input in inputs {
            let mut health = health_at(status);
            if status == RecorderStatus::Ready {
                health
                    .enqueue(pending(99, 98), 98)
                    .expect("ready state accepts a pending save");
            }
            let transition = health.apply(input, 99);
            assert_eq!(transition.from, status);
            assert_eq!(transition.at_ms, 99);
            assert!(states.contains(&health.status()));
            assert_eq!(health.status(), transition.to);
            if !matches!(health.status(), RecorderStatus::Ready) {
                assert_eq!(health.pending_saves(), 0);
            }
            if matches!(
                transition.to,
                RecorderStatus::Idle | RecorderStatus::Unavailable(_)
            ) {
                assert!(transition
                    .failed_saves
                    .iter()
                    .all(|(_, outcome)| *outcome == SaveOutcome::Failed));
            }
            if status == RecorderStatus::Ready && transition.to != RecorderStatus::Ready {
                assert_eq!(transition.failed_saves.len(), 1);
            }
            if matches!(status, RecorderStatus::Unavailable(_))
                && !matches!(input, HealthInput::UserStarted)
            {
                assert_eq!(transition.to, status, "unavailable is sticky: {input:?}");
            }
        }
    }
}

#[test]
fn ac_obs_004_user_stopped_preserves_unavailable_reason() {
    let mut health = ready_health();
    health.apply(HealthInput::DiskLow, 10);
    let before = health.status();

    let transition = health.apply(HealthInput::UserStopped, 11);

    assert_eq!(
        before,
        RecorderStatus::Unavailable(UnavailableReason::DiskPressure)
    );
    assert_eq!(transition.from, before);
    assert_eq!(transition.to, before);
    assert!(transition.failed_saves.is_empty());
    assert_eq!(health.status(), before);
    assert_eq!(health.pending_saves(), 0);
}

#[test]
fn ac_obs_004_user_stopped_drains_ready_saves_as_failed() {
    let mut health = ready_health();
    for save_id in 1..=3 {
        health
            .enqueue(pending(save_id, 10), 10)
            .expect("queue save");
    }
    let transition = health.apply(HealthInput::UserStopped, 20);
    assert_eq!(transition.to, RecorderStatus::Idle);
    assert_eq!(
        transition
            .failed_saves
            .iter()
            .map(|(_, outcome)| *outcome)
            .collect::<Vec<_>>(),
        vec![SaveOutcome::Failed; 3]
    );
    assert_eq!(health.pending_saves(), 0);
}

#[test]
fn recorder_dependency_section_contains_only_the_three_allowed_crates() {
    let manifest = include_str!("../Cargo.toml");
    let mut in_dependencies = false;
    let mut dependency_names = Vec::new();
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed == "[dependencies]" {
            in_dependencies = true;
            continue;
        }
        if in_dependencies && trimmed.starts_with('[') {
            break;
        }
        if in_dependencies {
            if let Some((name, _)) = trimmed.split_once('=') {
                dependency_names.push(name.trim());
            }
        }
    }
    assert_eq!(dependency_names, vec!["serde_json", "sha2", "base64"]);
    assert!(manifest
        .lines()
        .all(|line| !line.trim_start().starts_with("kohbor-")));
}

#[test]
fn queue_completion_removes_only_the_matching_save() {
    let mut health = ready_health();
    health.enqueue(pending(1, 10), 10).expect("first save");
    health.enqueue(pending(2, 11), 11).expect("second save");
    assert_eq!(health.complete(2), Some(pending(2, 11)));
    assert_eq!(health.complete(99), None);
    assert_eq!(health.pending_saves(), 1);
}
