use base64::{engine::general_purpose::STANDARD, Engine as _};
use kohbor_recorder::obs_protocol::{
    auth_response, build_identify, close_code_reason, parse_hello, parse_identified,
    parse_request_response, AuthChallenge, ControlRequest, Hello, ObsCloseCode, ProtocolError,
    Secret, MAX_MESSAGE_BYTES, MAX_REQUEST_ID_BYTES, MAX_STORED_STRING_BYTES, OBS_RPC_VERSION,
    OP_IDENTIFY, OP_REQUEST, OP_REQUEST_RESPONSE,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn hello_text(data: &str) -> String {
    format!(r#"{{"op":0,"d":{data}}}"#)
}

#[test]
fn ac_obs_001_handshake_builds_authenticated_identify_without_subscriptions() {
    let text = hello_text(
        r#"{"obsWebSocketVersion":"5.5.0","rpcVersion":1,"authentication":{"challenge":"+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeHl6+sdGp48o=","salt":"lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI="}}"#,
    );
    let hello = parse_hello(&text).expect("valid Hello");
    let password = Secret::new("supersecretpassword");
    let identify = build_identify(&hello, Some(&password)).expect("Identify");
    let value: Value = serde_json::from_str(&identify).expect("encoded JSON");

    assert_eq!(
        value.get("op").and_then(Value::as_u64),
        Some(u64::from(OP_IDENTIFY))
    );
    let data = value
        .get("d")
        .and_then(Value::as_object)
        .expect("Identify data");
    assert_eq!(
        data.get("rpcVersion").and_then(Value::as_u64),
        Some(u64::from(OBS_RPC_VERSION))
    );
    assert_eq!(
        data.get("eventSubscriptions").and_then(Value::as_u64),
        Some(0)
    );
    assert_eq!(
        data.get("authentication").and_then(Value::as_str),
        Some("Zm59l+wHUZRypcKgmMKumM8wAWIS/8Q8jPtBEYnmnf8=")
    );
    assert!(!identify.contains("supersecretpassword"));
    for forbidden in [
        "Stream",
        "Input",
        "Mic",
        "Audio",
        "SetPersistentData",
        "SetProfile",
    ] {
        assert!(!identify.contains(forbidden));
    }
}

#[test]
fn ac_obs_001_auth_vector_matches_the_documented_formula() {
    let password = Secret::new("supersecretpassword");
    let salt = "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=";
    let challenge = "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeHl6+sdGp48o=";
    let intermediate = STANDARD.encode(Sha256::digest(
        "supersecretpasswordlM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=".as_bytes(),
    ));
    assert_eq!(intermediate, "H1IfVz1pSREUQzbFTVnX/Tyb+gMhMik5x7yUBCY0PTs=");
    assert_eq!(
        auth_response(&password, salt, challenge),
        "Zm59l+wHUZRypcKgmMKumM8wAWIS/8Q8jPtBEYnmnf8="
    );
}

#[test]
fn ac_obs_001_handshake_without_auth_omits_authentication_even_with_password() {
    let hello = parse_hello(&hello_text(
        r#"{"obsWebSocketVersion":"5.5.0","rpcVersion":1}"#,
    ))
    .expect("valid unauthenticated Hello");
    let password = Secret::new("still-local");
    let identify = build_identify(&hello, Some(&password)).expect("Identify");
    let value: Value = serde_json::from_str(&identify).expect("encoded JSON");
    let data = value
        .get("d")
        .and_then(Value::as_object)
        .expect("Identify data");
    assert!(!data.contains_key("authentication"));
    assert_eq!(
        data.get("eventSubscriptions").and_then(Value::as_u64),
        Some(0)
    );
}

#[test]
fn ac_obs_001_missing_password_for_required_authentication_fails_before_identify() {
    let hello = Hello {
        obs_websocket_version: "5.5.0".to_owned(),
        rpc_version: 1,
        authentication: Some(AuthChallenge {
            challenge: "challenge".to_owned(),
            salt: "salt".to_owned(),
        }),
    };
    assert_eq!(
        build_identify(&hello, None),
        Err(ProtocolError::AuthenticationRequired)
    );
}

#[test]
fn ac_obs_001_hostile_hello_messages_return_errors() {
    assert_eq!(parse_hello("{"), Err(ProtocolError::MalformedJson));
    assert_eq!(parse_hello("[]"), Err(ProtocolError::NotObject));
    assert!(parse_hello(r#"{"op":1,"d":{}}"#).is_err());
    assert!(parse_hello(r#"{"d":{}}"#).is_err());
    assert_eq!(
        parse_hello(&" ".repeat(MAX_MESSAGE_BYTES + 1)),
        Err(ProtocolError::MessageTooLarge)
    );

    for rpc_version in ["0", "8589934592", r#""1""#, "-1", "1.5"] {
        let message = hello_text(&format!(
            r#"{{"obsWebSocketVersion":"5","rpcVersion":{rpc_version}}}"#
        ));
        assert!(parse_hello(&message).is_err(), "rpcVersion {rpc_version}");
    }
    assert!(parse_hello(&hello_text(r#"{"obsWebSocketVersion":"5"}"#)).is_err());
    assert!(parse_hello(&hello_text(r#"{"rpcVersion":1}"#)).is_err());
    assert!(parse_hello(&hello_text(r#"{"obsWebSocketVersion":5,"rpcVersion":1}"#)).is_err());
    assert!(parse_hello(&hello_text(
        r#"{"obsWebSocketVersion":"5","rpcVersion":1,"authentication":{"challenge":"c"}}"#
    ))
    .is_err());
    assert!(parse_hello(&hello_text(
        r#"{"obsWebSocketVersion":"5","rpcVersion":1,"authentication":"not-an-object"}"#
    ))
    .is_err());
    assert!(parse_hello(&hello_text(
        r#"{"obsWebSocketVersion":"5","rpcVersion":1,"authentication":{"challenge":"","salt":"s"}}"#
    ))
    .is_err());
    let long_string = "x".repeat(MAX_STORED_STRING_BYTES + 1);
    assert_eq!(
        parse_hello(&hello_text(&format!(
            r#"{{"obsWebSocketVersion":"{long_string}","rpcVersion":1}}"#
        ))),
        Err(ProtocolError::StringTooLong)
    );
    let long_challenge = "c".repeat(MAX_STORED_STRING_BYTES + 1);
    assert_eq!(
        parse_hello(&hello_text(&format!(
            r#"{{"obsWebSocketVersion":"5","rpcVersion":1,"authentication":{{"challenge":"{long_challenge}","salt":"s"}}}}"#
        ))),
        Err(ProtocolError::StringTooLong)
    );
}

#[test]
fn ac_obs_001_identified_requires_rpc_version_one() {
    assert_eq!(
        parse_identified(r#"{"op":2,"d":{"negotiatedRpcVersion":1}}"#)
            .expect("supported version")
            .negotiated_rpc_version,
        1
    );
    for message in [
        r#"{"op":2,"d":{"negotiatedRpcVersion":2}}"#,
        r#"{"op":2,"d":{"negotiatedRpcVersion":8589934592}}"#,
    ] {
        assert_eq!(
            parse_identified(message),
            Err(ProtocolError::UnsupportedRpcVersion)
        );
    }
    for message in [
        r#"{"op":2,"d":{"negotiatedRpcVersion":"1"}}"#,
        r#"{"op":2,"d":{"negotiatedRpcVersion":-1}}"#,
    ] {
        assert_eq!(
            parse_identified(message),
            Err(ProtocolError::InvalidFieldType)
        );
    }
    assert_eq!(
        parse_identified(r#"{"op":2,"d":{}}"#),
        Err(ProtocolError::MissingField)
    );
}

#[test]
fn ac_obs_001_every_control_variant_is_closed_and_contains_no_forbidden_request() {
    let mut request_types = Vec::new();
    for request in ControlRequest::ALL {
        let (expected, message) = match request {
            ControlRequest::StartReplayBuffer => {
                ("StartReplayBuffer", request.build("r_1").expect("request"))
            }
            ControlRequest::StopReplayBuffer => {
                ("StopReplayBuffer", request.build("r_2").expect("request"))
            }
            ControlRequest::SaveReplayBuffer => {
                ("SaveReplayBuffer", request.build("r_3").expect("request"))
            }
            ControlRequest::StartRecord => ("StartRecord", request.build("r_4").expect("request")),
            ControlRequest::StopRecord => ("StopRecord", request.build("r_5").expect("request")),
            ControlRequest::GetReplayBufferStatus => (
                "GetReplayBufferStatus",
                request.build("r_6").expect("request"),
            ),
        };
        let value: Value = serde_json::from_str(&message).expect("encoded request");
        assert_eq!(
            value.get("op").and_then(Value::as_u64),
            Some(u64::from(OP_REQUEST))
        );
        let data = value
            .get("d")
            .and_then(Value::as_object)
            .expect("request data");
        assert_eq!(
            data.get("requestType").and_then(Value::as_str),
            Some(expected)
        );
        for forbidden in [
            "Stream",
            "Input",
            "Mic",
            "Audio",
            "SetPersistentData",
            "SetProfile",
        ] {
            assert!(!message.contains(forbidden));
        }
        request_types.push(expected);
    }
    assert_eq!(request_types.len(), 6);
}

#[test]
fn request_ids_are_bounded_ascii_and_request_responses_are_small() {
    assert_eq!(
        ControlRequest::StartRecord.build(""),
        Err(ProtocolError::InvalidRequestId)
    );
    assert_eq!(
        ControlRequest::StartRecord.build("bad.id"),
        Err(ProtocolError::InvalidRequestId)
    );
    assert_eq!(
        ControlRequest::StartRecord.build(&"a".repeat(MAX_REQUEST_ID_BYTES + 1)),
        Err(ProtocolError::InvalidRequestId)
    );
    assert_eq!(
        ControlRequest::StartRecord.build("é"),
        Err(ProtocolError::InvalidRequestId)
    );
    let response = parse_request_response(
        r#"{"op":7,"d":{"requestId":"r1","requestStatus":{"result":false,"code":501}}}"#,
    )
    .expect("valid request response");
    assert_eq!(response.request_id, "r1");
    assert!(!response.ok);
    assert_eq!(response.code, 501);
    assert_eq!(OP_REQUEST_RESPONSE, 7);
}

#[test]
fn close_codes_have_named_meanings_and_auth_detection() {
    let known = [
        (4000, ObsCloseCode::UnknownReason),
        (4002, ObsCloseCode::MessageDecodeError),
        (4003, ObsCloseCode::MissingDataField),
        (4004, ObsCloseCode::InvalidDataFieldType),
        (4005, ObsCloseCode::InvalidDataFieldValue),
        (4006, ObsCloseCode::UnknownOpCode),
        (4007, ObsCloseCode::NotIdentified),
        (4008, ObsCloseCode::AlreadyIdentified),
        (4009, ObsCloseCode::AuthenticationFailed),
        (4010, ObsCloseCode::UnsupportedRpcVersion),
        (4011, ObsCloseCode::SessionInvalidated),
        (4012, ObsCloseCode::UnsupportedFeature),
    ];
    for (code, reason) in known {
        assert_eq!(close_code_reason(code), reason);
    }
    assert!(close_code_reason(4009).is_auth_failure());
    assert!(!close_code_reason(4008).is_auth_failure());
    assert_eq!(close_code_reason(4999), ObsCloseCode::Unknown(4999));
}
