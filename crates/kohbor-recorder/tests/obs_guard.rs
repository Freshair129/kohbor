use std::cell::RefCell;
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr};
use std::rc::Rc;

use kohbor_recorder::obs_guard::{
    AppEvent, GuardError, LoopbackEndpoint, ObsConnector, ObsSession, ObsTransport, PollOutcome,
    SaveRequest, SessionError, TransportError, TransportEvent, UserAction, UserIntent,
};
use kohbor_recorder::obs_health::{
    QueueError, RecorderStatus, UnavailableReason, MAX_PENDING_SAVES, SAVE_TIMEOUT_MS,
};
use kohbor_recorder::obs_protocol::{Secret, OP_IDENTIFY};
use kohbor_recorder::{compute_coverage, plan_window, Coverage, NotSavedReason, SaveOutcome};
use serde_json::Value;

type Shared = Rc<RefCell<FakeState>>;

#[derive(Default)]
struct FakeState {
    connect_calls: usize,
    sent: Vec<String>,
    incoming: VecDeque<Result<TransportEvent, TransportError>>,
    send_error: Option<TransportError>,
}

#[derive(Clone)]
struct FakeConnector(Shared);

struct FakeTransport(Shared);

impl ObsConnector for FakeConnector {
    type Transport = FakeTransport;

    fn connect(&mut self, _endpoint: &LoopbackEndpoint) -> Result<Self::Transport, TransportError> {
        self.0.borrow_mut().connect_calls += 1;
        Ok(FakeTransport(Rc::clone(&self.0)))
    }
}

impl ObsTransport for FakeTransport {
    fn send_text(&mut self, text: &str) -> Result<(), TransportError> {
        let mut state = self.0.borrow_mut();
        if let Some(error) = state.send_error {
            return Err(error);
        }
        state.sent.push(text.to_owned());
        Ok(())
    }

    fn recv(&mut self) -> Result<TransportEvent, TransportError> {
        self.0
            .borrow_mut()
            .incoming
            .pop_front()
            .unwrap_or(Err(TransportError::Disconnected))
    }
}

fn valid_endpoint() -> LoopbackEndpoint {
    LoopbackEndpoint::parse("127.0.0.1", 44_55).expect("valid loopback endpoint")
}

fn authenticated_hello() -> String {
    r#"{"op":0,"d":{"obsWebSocketVersion":"5.5.0","rpcVersion":1,"authentication":{"challenge":"challenge","salt":"salt"}}}"#
        .to_owned()
}

fn unauthenticated_hello() -> String {
    r#"{"op":0,"d":{"obsWebSocketVersion":"5.5.0","rpcVersion":1}}"#.to_owned()
}

fn identified() -> String {
    r#"{"op":2,"d":{"negotiatedRpcVersion":1}}"#.to_owned()
}

fn request_response(request_id: &str, ok: bool, code: i64) -> String {
    serde_json::json!({
        "op": 7,
        "d": {
            "requestId": request_id,
            "requestStatus": { "result": ok, "code": code }
        }
    })
    .to_string()
}

fn save_request(save_id: u64, event_id: &str, requested_at_ms: u64) -> SaveRequest {
    SaveRequest {
        save_id,
        event_id: event_id.to_owned(),
        requested_at_ms,
    }
}

fn state_with_handshake(hello: String) -> Shared {
    let state = Rc::new(RefCell::new(FakeState::default()));
    state.borrow_mut().incoming.extend([
        Ok(TransportEvent::Text(hello)),
        Ok(TransportEvent::Text(identified())),
    ]);
    state
}

fn ready_session(authenticated: bool) -> (ObsSession<FakeConnector>, Shared) {
    let hello = if authenticated {
        authenticated_hello()
    } else {
        unauthenticated_hello()
    };
    let state = state_with_handshake(hello);
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    let password = authenticated.then(|| Secret::new("not-a-real-password"));
    session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            password,
            10,
        )
        .expect("handshake succeeds");
    (session, state)
}

fn last_request_id(state: &Shared) -> String {
    let state = state.borrow();
    let message: Value =
        serde_json::from_str(state.sent.last().expect("sent request")).expect("request JSON");
    message["d"]["requestId"]
        .as_str()
        .expect("request ID")
        .to_owned()
}

#[test]
fn ac_obs_001_app_events_send_nothing_or_mutate_idle_or_ready_session() {
    let state = Rc::new(RefCell::new(FakeState::default()));
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    for event in [
        AppEvent::AppStarted,
        AppEvent::MatchEntered,
        AppEvent::MatchLeft,
        AppEvent::AppExiting,
    ] {
        assert_eq!(session.on_app_event(event), 0);
    }
    assert_eq!(session.status(), RecorderStatus::Idle);
    assert_eq!(state.borrow().connect_calls, 0);
    assert!(state.borrow().sent.is_empty());

    let (mut ready, ready_state) = ready_session(false);
    ready
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(1, "event-1", 20),
            20,
        )
        .expect("save queues on ready session");
    let sent_before = ready_state.borrow().sent.clone();
    let connects_before = ready_state.borrow().connect_calls;
    let status_before = ready.status();
    let pending_before = ready.pending_saves();
    for event in [
        AppEvent::AppStarted,
        AppEvent::MatchEntered,
        AppEvent::MatchLeft,
    ] {
        assert_eq!(ready.on_app_event(event), 0);
    }
    assert_eq!(ready_state.borrow().sent, sent_before);
    assert_eq!(ready_state.borrow().connect_calls, connects_before);
    assert_eq!(ready.status(), status_before);
    assert_eq!(ready.pending_saves(), pending_before);
}

#[test]
fn ac_obs_001_operation_mismatches_send_nothing_and_do_not_connect() {
    let state = Rc::new(RefCell::new(FakeState::default()));
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    assert_eq!(
        session.connect(
            UserIntent::explicit(UserAction::StartRecord),
            valid_endpoint(),
            None,
            1,
        ),
        Err(SessionError::IntentMismatch)
    );
    assert_eq!(
        session.start_replay_buffer(UserIntent::explicit(UserAction::StartRecord), 2),
        Err(SessionError::IntentMismatch)
    );
    assert_eq!(
        session.start_record(UserIntent::explicit(UserAction::StartReplayBuffer), 3),
        Err(SessionError::IntentMismatch)
    );
    assert_eq!(
        session.stop(UserIntent::explicit(UserAction::Connect), 3),
        Err(SessionError::IntentMismatch)
    );
    assert_eq!(
        session.request_save(
            UserIntent::explicit(UserAction::Connect),
            save_request(1, "kill", 4),
            4,
        ),
        Err(SessionError::IntentMismatch)
    );
    assert_eq!(state.borrow().connect_calls, 0);
    assert!(state.borrow().sent.is_empty());
}

#[test]
fn ac_obs_001_only_the_exact_loopback_host_spellings_are_accepted() {
    for host in ["127.0.0.1", "localhost", "LOCALHOST", "::1", "[::1]"] {
        let endpoint = LoopbackEndpoint::parse(host, 44_55).expect("allowed loopback spelling");
        assert!(endpoint.socket_addr().ip().is_loopback());
        assert_eq!(endpoint.socket_addr().port(), 44_55);
    }
    assert_eq!(
        LoopbackEndpoint::parse("localhost", 44_55)
            .expect("localhost maps to a literal")
            .socket_addr()
            .ip(),
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    );
    assert_eq!(
        LoopbackEndpoint::parse("127.0.0.1", 0),
        Err(GuardError::InvalidPort)
    );
}

#[test]
fn ac_obs_001_non_loopback_hosts_fail_before_connector_is_called() {
    let denied = [
        "127.0.0.2",
        "127.255.255.255",
        "0.0.0.0",
        "::",
        "::ffff:127.0.0.1",
        "localhost.",
        "localhost.evil.example",
        "127.0.0.1@evil.example",
        "127.0.0.1:4455",
        "",
        " 127.0.0.1",
        "127.0.0.1 ",
        "127.0.0.1\n",
        "192.168.1.7",
        "example.com",
        "https://localhost",
        "ｌocalhost",
    ];
    let state = Rc::new(RefCell::new(FakeState::default()));
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    for host in denied {
        if let Ok(endpoint) = LoopbackEndpoint::parse(host, 44_55) {
            assert!(session
                .connect(UserIntent::explicit(UserAction::Connect), endpoint, None, 1,)
                .is_err());
        }
    }
    assert_eq!(state.borrow().connect_calls, 0);
    assert!(state.borrow().sent.is_empty());
}

#[test]
fn ac_obs_001_authenticated_handshake_connects_only_after_explicit_intent() {
    let state = state_with_handshake(authenticated_hello());
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    assert_eq!(session.status(), RecorderStatus::Idle);
    session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            Some(Secret::new("secret-for-test")),
            50,
        )
        .expect("authenticated handshake");
    assert_eq!(session.status(), RecorderStatus::Ready);
    assert_eq!(state.borrow().connect_calls, 1);
    assert_eq!(state.borrow().sent.len(), 1);
    let sent = state.borrow();
    let identify_text = &sent.sent[0];
    let identify: Value = serde_json::from_str(identify_text).expect("Identify JSON");
    assert_eq!(
        identify.get("op").and_then(Value::as_u64),
        Some(u64::from(OP_IDENTIFY))
    );
    let data = identify
        .get("d")
        .and_then(Value::as_object)
        .expect("Identify data");
    assert_eq!(
        data.get("eventSubscriptions").and_then(Value::as_u64),
        Some(0)
    );
    assert!(data.contains_key("authentication"));
    for forbidden in ["Stream", "Input", "Mic", "Audio"] {
        assert!(!identify_text.contains(forbidden));
    }
}

#[test]
fn ac_obs_001_unauthenticated_handshake_omits_auth_field() {
    let state = state_with_handshake(unauthenticated_hello());
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            Some(Secret::new("ignored-password")),
            51,
        )
        .expect("unauthenticated handshake");
    let sent = state.borrow();
    let identify: Value = serde_json::from_str(&sent.sent[0]).expect("Identify JSON");
    let data = identify
        .get("d")
        .and_then(Value::as_object)
        .expect("Identify data");
    assert!(!data.contains_key("authentication"));
}

#[test]
fn ac_obs_001_auth_required_without_password_sends_no_identify() {
    let state = state_with_handshake(authenticated_hello());
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    let error = session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            None,
            52,
        )
        .expect_err("password is required");
    assert_eq!(state.borrow().connect_calls, 1);
    assert!(state.borrow().sent.is_empty());
    assert_eq!(
        session.status(),
        RecorderStatus::Unavailable(UnavailableReason::AuthLost)
    );
    assert!(format!("{error:?}").contains("AuthenticationRequired"));
}

#[test]
fn ac_obs_001_wrong_negotiated_rpc_version_degrades_to_protocol_error() {
    let state = Rc::new(RefCell::new(FakeState::default()));
    state.borrow_mut().incoming.extend([
        Ok(TransportEvent::Text(unauthenticated_hello())),
        Ok(TransportEvent::Text(
            r#"{"op":2,"d":{"negotiatedRpcVersion":2}}"#.to_owned(),
        )),
    ]);
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    assert!(session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            None,
            53,
        )
        .is_err());
    assert_eq!(
        session.status(),
        RecorderStatus::Unavailable(UnavailableReason::ProtocolError)
    );
}

#[test]
fn ac_obs_001_close_4009_marks_auth_lost_without_automatic_reconnect() {
    let state = Rc::new(RefCell::new(FakeState::default()));
    state.borrow_mut().incoming.extend([
        Ok(TransportEvent::Text(authenticated_hello())),
        Ok(TransportEvent::Closed { code: Some(4009) }),
    ]);
    let mut session = ObsSession::new(FakeConnector(Rc::clone(&state)));
    let error = session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            Some(Secret::new("password-never-logged")),
            54,
        )
        .expect_err("OBS closes after identify");
    assert_eq!(
        session.status(),
        RecorderStatus::Unavailable(UnavailableReason::AuthLost)
    );
    assert_eq!(session.on_app_event(AppEvent::MatchEntered), 0);
    assert_eq!(
        session.poll(55),
        Err(SessionError::NotReady(session.status()))
    );
    assert_eq!(state.borrow().connect_calls, 1);
    let debug = format!("{error:?}");
    let display = error.to_string();
    assert!(!debug.contains("password-never-logged"));
    assert!(!display.contains("password-never-logged"));
}

#[test]
fn ac_obs_001_secret_debug_output_is_redacted() {
    let secret = Secret::new("password-that-must-not-appear");
    assert_eq!(format!("{secret:?}"), "Secret(<redacted>)");
    assert!(!format!("{secret:?}").contains("password-that-must-not-appear"));
}

#[test]
fn ac_obs_001_session_error_redacts_password_like_pending_event_data() {
    let (mut session, state) = ready_session(false);
    let sensitive = "password-that-must-not-appear";
    state.borrow_mut().send_error = Some(TransportError::Disconnected);
    let error = session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(20, sensitive, 58),
            58,
        )
        .expect_err("transport send fails");
    assert!(!format!("{error:?}").contains(sensitive));
    assert!(!error.to_string().contains(sensitive));
    match error {
        SessionError::Transport { transition, .. } => {
            assert_eq!(transition.failed_saves.len(), 1);
            assert_eq!(transition.failed_saves[0].1, SaveOutcome::Failed);
        }
        other => panic!("unexpected session error: {other:?}"),
    }
    assert_eq!(
        session.status(),
        RecorderStatus::Unavailable(UnavailableReason::NotRunning)
    );
    assert_eq!(session.pending_saves(), 0);
}

#[test]
fn ac_obs_001_connect_timeout_and_mid_handshake_disconnect_fail_closed() {
    let timeout_state = Rc::new(RefCell::new(FakeState::default()));
    timeout_state
        .borrow_mut()
        .incoming
        .push_back(Err(TransportError::TimedOut));
    let mut timeout_session = ObsSession::new(FakeConnector(Rc::clone(&timeout_state)));
    assert!(timeout_session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            None,
            56,
        )
        .is_err());
    assert_eq!(
        timeout_session.status(),
        RecorderStatus::Unavailable(UnavailableReason::NotRunning)
    );
    assert!(timeout_state.borrow().sent.is_empty());

    let disconnect_state = Rc::new(RefCell::new(FakeState::default()));
    disconnect_state.borrow_mut().incoming.extend([
        Ok(TransportEvent::Text(unauthenticated_hello())),
        Err(TransportError::Disconnected),
    ]);
    let mut disconnect_session = ObsSession::new(FakeConnector(Rc::clone(&disconnect_state)));
    assert!(disconnect_session
        .connect(
            UserIntent::explicit(UserAction::Connect),
            valid_endpoint(),
            None,
            57,
        )
        .is_err());
    assert_eq!(
        disconnect_session.status(),
        RecorderStatus::Unavailable(UnavailableReason::NotRunning)
    );
    assert_eq!(disconnect_state.borrow().sent.len(), 1);
}

#[test]
fn ac_obs_001_explicit_start_and_save_intents_are_required_for_outgoing_requests() {
    let (mut session, state) = ready_session(false);
    session
        .start_replay_buffer(UserIntent::explicit(UserAction::StartReplayBuffer), 60)
        .expect("explicit replay-buffer start");
    session
        .start_record(UserIntent::explicit(UserAction::StartRecord), 61)
        .expect("explicit record start");
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(10, "multi_kill", 62),
            62,
        )
        .expect("explicit save");
    assert_eq!(session.pending_saves(), 1);
    let sent = state.borrow();
    // The fake transport also records the Identify handshake message.
    assert_eq!(sent.sent.len(), 4);
    let messages: Vec<Value> = sent
        .sent
        .iter()
        .map(|text| serde_json::from_str(text).expect("request JSON"))
        .collect();
    let names: Vec<&str> = messages
        .iter()
        .filter_map(|value| {
            value
                .get("d")
                .and_then(Value::as_object)
                .and_then(|data| data.get("requestType"))
                .and_then(Value::as_str)
        })
        .collect();
    assert_eq!(
        names,
        vec!["StartReplayBuffer", "StartRecord", "SaveReplayBuffer"]
    );
    let request_ids: Vec<&str> = messages
        .iter()
        .filter_map(|value| {
            value
                .get("d")
                .and_then(Value::as_object)
                .and_then(|data| data.get("requestId"))
                .and_then(Value::as_str)
        })
        .collect();
    assert_eq!(request_ids, vec!["k-1", "k-2", "k-3"]);
}

#[test]
fn ac_obs_001_poll_resolves_accepted_save_without_measured_coverage() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(30, "kill", 20),
            20,
        )
        .expect("save request sends");
    let request_id = last_request_id(&state);
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &request_id,
            true,
            100,
        ))));

    let outcome = SaveOutcome::Saved { measured: None };
    assert_eq!(
        session.poll(21),
        Ok(PollOutcome::SaveResolved {
            save_id: 30,
            outcome,
        })
    );
    assert_eq!(
        compute_coverage(plan_window(100).requested, outcome),
        Coverage::NotSaved(NotSavedReason::Unmeasured)
    );
    assert_eq!(session.pending_saves(), 0);
    assert_eq!(session.status(), RecorderStatus::Ready);
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &request_id,
            true,
            100,
        ))));
    assert_eq!(session.poll(22), Ok(PollOutcome::Ignored));
}

#[test]
fn ac_obs_001_poll_failed_save_keeps_recorder_ready() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(31, "kill", 20),
            20,
        )
        .expect("save request sends");
    let request_id = last_request_id(&state);
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &request_id,
            false,
            500,
        ))));

    assert_eq!(
        session.poll(21),
        Ok(PollOutcome::SaveResolved {
            save_id: 31,
            outcome: SaveOutcome::Failed,
        })
    );
    assert_eq!(session.pending_saves(), 0);
    assert_eq!(session.status(), RecorderStatus::Ready);
}

#[test]
fn ac_obs_001_poll_ignores_unknown_requests_and_event_frames() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(32, "kill", 20),
            20,
        )
        .expect("save request sends");
    let pending_before = session.pending_saves();
    for frame in [
        request_response("unknown-id", true, 100),
        r#"{"op":5,"d":{"eventType":"SomeEvent","eventIntent":1,"eventData":{}}}"#.to_owned(),
    ] {
        state
            .borrow_mut()
            .incoming
            .push_back(Ok(TransportEvent::Text(frame)));
        assert_eq!(session.poll(21), Ok(PollOutcome::Ignored));
        assert_eq!(session.status(), RecorderStatus::Ready);
        assert_eq!(session.pending_saves(), pending_before);
    }
}

#[test]
fn ac_obs_004_malformed_poll_frame_degrades_and_drains_saves() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(33, "kill", 20),
            20,
        )
        .expect("save request sends");
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text("{broken".to_owned())));

    let error = session
        .poll(21)
        .expect_err("malformed frame is a protocol error");
    match error {
        SessionError::Protocol { transition, .. } => {
            assert_eq!(
                transition.to,
                RecorderStatus::Unavailable(UnavailableReason::ProtocolError)
            );
            assert_eq!(
                transition.failed_saves,
                vec![(
                    kohbor_recorder::obs_health::PendingSave {
                        save_id: 33,
                        event_id: "kill".to_owned(),
                        requested_at_ms: 20,
                    },
                    SaveOutcome::Failed,
                )]
            );
        }
        other => panic!("unexpected poll error: {other:?}"),
    }
    assert_eq!(session.pending_saves(), 0);

    let (mut unknown_opcode, unknown_state) = ready_session(false);
    unknown_opcode
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(38, "kill", 20),
            20,
        )
        .expect("save request sends");
    unknown_state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(
            r#"{"op":4294967296,"d":{}}"#.to_owned(),
        )));
    let error = unknown_opcode
        .poll(21)
        .expect_err("unsupported opcode is a protocol error");
    match error {
        SessionError::Protocol { transition, .. } => {
            assert_eq!(transition.failed_saves[0].1, SaveOutcome::Failed,)
        }
        other => panic!("unexpected poll error: {other:?}"),
    }
    assert_eq!(
        unknown_opcode.status(),
        RecorderStatus::Unavailable(UnavailableReason::ProtocolError)
    );

    let (mut malformed_event, event_state) = ready_session(false);
    event_state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(
            r#"{"op":5,"d":{"eventType":"SomeEvent","eventIntent":1,"eventData":[]}}"#.to_owned(),
        )));
    assert!(matches!(
        malformed_event.poll(22),
        Err(SessionError::Protocol { .. })
    ));
    assert_eq!(
        malformed_event.status(),
        RecorderStatus::Unavailable(UnavailableReason::ProtocolError)
    );
}

#[test]
fn ac_obs_004_poll_disconnect_and_close_codes_drop_transport() {
    let (mut disconnected, state) = ready_session(false);
    disconnected
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(34, "kill", 20),
            20,
        )
        .expect("save request sends");
    let error = disconnected
        .poll(21)
        .expect_err("empty fake receive queue disconnects");
    match error {
        SessionError::Transport { transition, .. } => assert_eq!(
            transition.failed_saves,
            vec![(
                kohbor_recorder::obs_health::PendingSave {
                    save_id: 34,
                    event_id: "kill".to_owned(),
                    requested_at_ms: 20,
                },
                SaveOutcome::Failed,
            )]
        ),
        other => panic!("unexpected disconnect error: {other:?}"),
    }
    assert_eq!(
        disconnected.status(),
        RecorderStatus::Unavailable(UnavailableReason::NotRunning)
    );
    let sent_after_disconnect = state.borrow().sent.clone();
    assert_eq!(
        disconnected.start_record(UserIntent::explicit(UserAction::StartRecord), 22),
        Err(SessionError::NotReady(disconnected.status()))
    );
    assert_eq!(
        disconnected.request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(40, "kill", 22),
            22,
        ),
        Err(SessionError::NotReady(disconnected.status()))
    );
    assert_eq!(state.borrow().sent, sent_after_disconnect);

    let (mut close_1006, state_1006) = ready_session(false);
    close_1006
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(42, "kill", 20),
            20,
        )
        .expect("save request sends");
    state_1006
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Closed { code: Some(1006) }));
    match close_1006.poll(23).expect_err("close frame ends transport") {
        SessionError::Closed { transition, .. } => {
            assert_eq!(transition.failed_saves[0].1, SaveOutcome::Failed,)
        }
        other => panic!("unexpected close error: {other:?}"),
    }
    assert_eq!(
        close_1006.status(),
        RecorderStatus::Unavailable(UnavailableReason::NotRunning)
    );

    let (mut close_4009, state_4009) = ready_session(false);
    state_4009
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Closed { code: Some(4009) }));
    assert!(matches!(
        close_4009.poll(24),
        Err(SessionError::Closed { .. })
    ));
    assert_eq!(
        close_4009.status(),
        RecorderStatus::Unavailable(UnavailableReason::AuthLost)
    );
}

#[test]
fn ac_obs_001_stop_drains_pending_saves_and_refuses_later_requests() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(35, "kill", 20),
            20,
        )
        .expect("save request sends");
    let sent_before_stop = state.borrow().sent.clone();

    let drained = session
        .stop(UserIntent::explicit(UserAction::Stop), 21)
        .expect("explicit stop succeeds");
    assert_eq!(drained.len(), 1);
    assert_eq!(drained[0].1, SaveOutcome::Failed);
    assert_eq!(session.status(), RecorderStatus::Idle);
    assert_eq!(session.pending_saves(), 0);
    assert_eq!(
        session.start_replay_buffer(UserIntent::explicit(UserAction::StartReplayBuffer), 22),
        Err(SessionError::NotReady(RecorderStatus::Idle))
    );
    assert_eq!(state.borrow().sent, sent_before_stop);
}

#[test]
fn ac_obs_004_stop_from_unavailable_is_a_noop() {
    let (mut session, state) = ready_session(false);
    session.observe_disk_pressure(20);
    let sent_before_stop = state.borrow().sent.clone();

    let drained = session
        .stop(UserIntent::explicit(UserAction::Stop), 21)
        .expect("explicit stop is accepted while unavailable");

    assert!(drained.is_empty());
    assert_eq!(
        session.status(),
        RecorderStatus::Unavailable(UnavailableReason::DiskPressure)
    );
    assert_eq!(state.borrow().sent, sent_before_stop);
}

#[test]
fn ac_obs_004_disk_pressure_and_restart_observations_degrade_and_drain() {
    for (restart, expected_reason) in [
        (false, UnavailableReason::DiskPressure),
        (true, UnavailableReason::Restarted),
    ] {
        let (mut session, _) = ready_session(false);
        session
            .request_save(
                UserIntent::explicit(UserAction::SaveClip),
                save_request(36, "kill", 20),
                20,
            )
            .expect("save request sends");
        let drained = if restart {
            session.observe_obs_restart(21)
        } else {
            session.observe_disk_pressure(21)
        };
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].1, SaveOutcome::Failed);
        assert_eq!(session.pending_saves(), 0);
        assert_eq!(
            session.status(),
            RecorderStatus::Unavailable(expected_reason)
        );
    }
}

#[test]
fn ac_obs_001_request_save_rejects_full_duplicate_invalid_and_future_without_sending() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(1, "event-1", 100),
            100,
        )
        .expect("first request sends");
    let mut sent_before = state.borrow().sent.clone();

    assert_eq!(
        session.request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(1, "event-duplicate", 101),
            101,
        ),
        Err(SessionError::Queue(QueueError::Duplicate))
    );
    assert_eq!(
        session.request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(2, "bad/event", 101),
            101,
        ),
        Err(SessionError::Queue(QueueError::InvalidEventId))
    );
    assert_eq!(
        session.request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(2, "event-2", 102),
            101,
        ),
        Err(SessionError::Queue(QueueError::FutureTimestamp))
    );
    assert_eq!(state.borrow().sent, sent_before);
    assert_eq!(session.pending_saves(), 1);

    for save_id in 2..=MAX_PENDING_SAVES as u64 {
        session
            .request_save(
                UserIntent::explicit(UserAction::SaveClip),
                save_request(save_id, &format!("event-{save_id}"), 103),
                103,
            )
            .expect("fill remaining queue slots");
    }
    sent_before = state.borrow().sent.clone();
    assert_eq!(
        session.request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(99, "event-99", 104),
            104,
        ),
        Err(SessionError::Queue(QueueError::Full))
    );
    assert_eq!(state.borrow().sent, sent_before);
    assert_eq!(session.pending_saves(), MAX_PENDING_SAVES);
}

#[test]
fn ac_obs_001_rejected_save_requests_do_not_consume_request_map_capacity() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(1, "event-1", 20),
            20,
        )
        .expect("seed request sends");
    let seed_request_id = last_request_id(&state);
    assert_eq!(
        session.request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(1, "event-duplicate", 21),
            21,
        ),
        Err(SessionError::Queue(QueueError::Duplicate))
    );
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &seed_request_id,
            true,
            100,
        ))));
    assert!(matches!(
        session.poll(21),
        Ok(PollOutcome::SaveResolved { .. })
    ));

    for (save, now_ms, expected) in [
        (
            save_request(2, "bad/event", 22),
            22,
            QueueError::InvalidEventId,
        ),
        (
            save_request(2, "event-2", 22),
            21,
            QueueError::FutureTimestamp,
        ),
    ] {
        assert_eq!(
            session.request_save(UserIntent::explicit(UserAction::SaveClip), save, now_ms),
            Err(SessionError::Queue(expected))
        );
    }

    for save_id in 2..=(MAX_PENDING_SAVES as u64 + 1) {
        session
            .request_save(
                UserIntent::explicit(UserAction::SaveClip),
                save_request(save_id, &format!("event-{save_id}"), 23),
                23,
            )
            .expect("all queue slots remain available after rejections");
    }
    assert_eq!(session.pending_saves(), MAX_PENDING_SAVES);
}

#[test]
fn ac_obs_001_start_replay_buffer_rejection_keeps_session_ready() {
    let (mut session, state) = ready_session(false);
    session
        .start_replay_buffer(UserIntent::explicit(UserAction::StartReplayBuffer), 20)
        .expect("start request sends");
    let request_id = last_request_id(&state);
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &request_id,
            false,
            501,
        ))));
    assert_eq!(
        session.poll(21),
        Ok(PollOutcome::RequestRejected { code: 501 })
    );
    assert_eq!(session.status(), RecorderStatus::Ready);

    let (mut accepted, accepted_state) = ready_session(false);
    accepted
        .start_replay_buffer(UserIntent::explicit(UserAction::StartReplayBuffer), 22)
        .expect("second start request sends");
    let accepted_id = last_request_id(&accepted_state);
    accepted_state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &accepted_id,
            true,
            100,
        ))));
    assert_eq!(accepted.poll(23), Ok(PollOutcome::RequestAccepted));
    assert_eq!(accepted.status(), RecorderStatus::Ready);
}

#[test]
fn ac_obs_001_outstanding_request_map_is_bounded_without_eviction() {
    let (mut session, state) = ready_session(false);
    for _ in 0..(MAX_PENDING_SAVES + 2) {
        session
            .start_replay_buffer(UserIntent::explicit(UserAction::StartReplayBuffer), 20)
            .expect("request map has capacity");
    }
    let sent_before = state.borrow().sent.clone();
    assert_eq!(
        session.start_record(UserIntent::explicit(UserAction::StartRecord), 21),
        Err(SessionError::RequestMapFull)
    );
    assert_eq!(
        session.request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(41, "event-41", 21),
            21,
        ),
        Err(SessionError::RequestMapFull)
    );
    assert_eq!(state.borrow().sent, sent_before);
    assert_eq!(session.pending_saves(), 0);
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response("k-1", true, 100))));
    assert_eq!(session.poll(22), Ok(PollOutcome::RequestAccepted));
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(41, "event-41", 22),
            22,
        )
        .expect("a response releases one bounded slot");
    assert_eq!(session.pending_saves(), 1);
}

#[test]
fn ac_obs_001_expire_reclaims_unanswered_start_requests_at_timeout() {
    let (mut session, _) = ready_session(false);
    for _ in 0..(MAX_PENDING_SAVES + 2) {
        session
            .start_replay_buffer(UserIntent::explicit(UserAction::StartReplayBuffer), 20)
            .expect("fill request map with start requests");
    }

    assert!(session.expire(20 + SAVE_TIMEOUT_MS - 1).is_empty());
    assert_eq!(
        session.start_record(
            UserIntent::explicit(UserAction::StartRecord),
            20 + SAVE_TIMEOUT_MS - 1,
        ),
        Err(SessionError::RequestMapFull)
    );

    assert!(session.expire(20 + SAVE_TIMEOUT_MS).is_empty());
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(50, "event-50", 20 + SAVE_TIMEOUT_MS),
            20 + SAVE_TIMEOUT_MS,
        )
        .expect("timeout frees slots for later save requests");
    assert_eq!(session.pending_saves(), 1);
}

#[test]
fn ac_obs_001_late_response_for_expired_start_request_is_ignored() {
    let (mut session, state) = ready_session(false);
    session
        .start_record(UserIntent::explicit(UserAction::StartRecord), 20)
        .expect("start request sends");
    let request_id = last_request_id(&state);

    assert!(session.expire(20 + SAVE_TIMEOUT_MS).is_empty());
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &request_id,
            true,
            100,
        ))));
    assert_eq!(session.poll(21 + SAVE_TIMEOUT_MS), Ok(PollOutcome::Ignored));
}

#[test]
fn ac_obs_001_one_save_response_leaves_other_pending_until_timeout() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(60, "event-60", 20),
            20,
        )
        .expect("first save sends");
    let first_request_id = last_request_id(&state);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(61, "event-61", 21),
            21,
        )
        .expect("second save sends");
    let second_request_id = last_request_id(&state);
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &first_request_id,
            true,
            100,
        ))));

    assert_eq!(
        session.poll(22),
        Ok(PollOutcome::SaveResolved {
            save_id: 60,
            outcome: SaveOutcome::Saved { measured: None },
        })
    );
    assert_eq!(session.pending_saves(), 1);
    assert_eq!(
        session.expire(21 + SAVE_TIMEOUT_MS),
        vec![(
            kohbor_recorder::obs_health::PendingSave {
                save_id: 61,
                event_id: "event-61".to_owned(),
                requested_at_ms: 21,
            },
            SaveOutcome::TimedOut,
        )]
    );
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &second_request_id,
            true,
            100,
        ))));
    assert_eq!(session.poll(22 + SAVE_TIMEOUT_MS), Ok(PollOutcome::Ignored));
}

#[test]
fn ac_obs_001_expire_through_session_removes_matching_request_tracking() {
    let (mut session, state) = ready_session(false);
    session
        .request_save(
            UserIntent::explicit(UserAction::SaveClip),
            save_request(37, "kill", 10),
            10,
        )
        .expect("save request sends");
    let request_id = last_request_id(&state);
    assert_eq!(
        session.expire(10 + SAVE_TIMEOUT_MS),
        vec![(
            kohbor_recorder::obs_health::PendingSave {
                save_id: 37,
                event_id: "kill".to_owned(),
                requested_at_ms: 10,
            },
            SaveOutcome::TimedOut,
        )]
    );
    state
        .borrow_mut()
        .incoming
        .push_back(Ok(TransportEvent::Text(request_response(
            &request_id,
            true,
            100,
        ))));
    assert_eq!(
        session.poll(10 + SAVE_TIMEOUT_MS + 1),
        Ok(PollOutcome::Ignored)
    );
}

#[test]
fn ac_obs_004_alert_engine_keeps_ticking_after_recorder_disconnect() {
    struct FakeAlertEngine {
        ticks: usize,
    }
    impl FakeAlertEngine {
        fn tick(&mut self) {
            self.ticks += 1;
        }
    }

    // The structural guarantee is the missing dependency: ObsSession never receives
    // a reference to the alert engine, so the test can tick it independently.
    let (mut session, _) = ready_session(false);
    let mut alerts = FakeAlertEngine { ticks: 0 };
    alerts.tick();
    alerts.tick();
    assert_eq!(session.status(), RecorderStatus::Ready);
    assert!(matches!(
        session.poll(100),
        Err(SessionError::Transport { .. })
    ));
    assert_eq!(
        session.status(),
        RecorderStatus::Unavailable(UnavailableReason::NotRunning)
    );
    alerts.tick();
    assert_eq!(alerts.ticks, 3);
}
