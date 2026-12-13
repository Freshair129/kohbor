//! Pure OBS WebSocket v5 message parsing, authentication and control encoding.
//!
//! This module performs no I/O. Peer messages are bounded before JSON parsing and
//! protocol errors never retain peer-provided text.

use std::fmt;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// Client RPC version implemented by this crate.
pub const OBS_RPC_VERSION: u32 = 1;
/// Maximum UTF-8 bytes accepted in one inbound OBS message (implementation choice).
pub const MAX_MESSAGE_BYTES: usize = 65_536;
/// Maximum byte length of any peer string retained by a parsed value.
pub const MAX_STORED_STRING_BYTES: usize = 1_024;
/// Maximum byte length of an outgoing request ID.
pub const MAX_REQUEST_ID_BYTES: usize = 64;

/// OBS WebSocket v5 Hello opcode.
pub const OP_HELLO: u32 = 0;
/// OBS WebSocket v5 Identify opcode.
pub const OP_IDENTIFY: u32 = 1;
/// OBS WebSocket v5 Identified opcode.
pub const OP_IDENTIFIED: u32 = 2;
/// OBS WebSocket v5 Reidentify opcode.
pub const OP_REIDENTIFY: u32 = 3;
/// OBS WebSocket v5 Event opcode.
pub const OP_EVENT: u32 = 5;
/// OBS WebSocket v5 Request opcode.
pub const OP_REQUEST: u32 = 6;
/// OBS WebSocket v5 RequestResponse opcode.
pub const OP_REQUEST_RESPONSE: u32 = 7;
/// OBS WebSocket v5 RequestBatch opcode.
pub const OP_REQUEST_BATCH: u32 = 8;
/// OBS WebSocket v5 RequestBatchResponse opcode.
pub const OP_REQUEST_BATCH_RESPONSE: u32 = 9;

/// A password whose debug output is always redacted.
pub struct Secret(String);

impl Secret {
    /// Wraps a locally supplied OBS password.
    pub fn new(password: impl Into<String>) -> Self {
        Self(password.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// OBS challenge and salt from the Hello message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthChallenge {
    /// Server-provided challenge string.
    pub challenge: String,
    /// Server-provided salt string.
    pub salt: String,
}

/// Parsed OBS Hello data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// OBS server version string.
    pub obs_websocket_version: String,
    /// Highest RPC version offered by OBS.
    pub rpc_version: u32,
    /// Authentication challenge, when OBS requires password authentication.
    pub authentication: Option<AuthChallenge>,
}

/// Result of a successful Identified message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identified {
    /// RPC version negotiated by OBS.
    pub negotiated_rpc_version: u32,
}

/// A parsed response to one OBS request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestResponse {
    /// Request identifier echoed by OBS.
    pub request_id: String,
    /// Whether OBS accepted the request.
    pub ok: bool,
    /// OBS request status code.
    pub code: i64,
}

/// One server-side frame relevant to an established session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServerFrame {
    /// A well-formed event. This client subscribes to no events and ignores it.
    Event,
    /// A response to one client request.
    RequestResponse(RequestResponse),
}

/// Failure while parsing or constructing a bounded OBS protocol message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolError {
    /// Message exceeded MAX_MESSAGE_BYTES.
    MessageTooLarge,
    /// JSON could not be parsed.
    MalformedJson,
    /// Top-level JSON value was not an object.
    NotObject,
    /// Top-level op was absent.
    MissingOpcode,
    /// Top-level op was not an unsigned integer.
    InvalidOpcode,
    /// Opcode did not match the expected message.
    WrongOpcode,
    /// The d payload was absent.
    MissingData,
    /// The d payload was not an object.
    InvalidData,
    /// A required field was absent.
    MissingField,
    /// A field had an unexpected JSON type.
    InvalidFieldType,
    /// A field value was outside the accepted range.
    InvalidFieldValue,
    /// A peer string exceeded MAX_STORED_STRING_BYTES.
    StringTooLong,
    /// OBS requires authentication but no password was supplied.
    AuthenticationRequired,
    /// No common supported RPC version was available.
    UnsupportedRpcVersion,
    /// An outgoing request ID was invalid.
    InvalidRequestId,
    /// A locally encoded JSON message could not be serialized.
    EncodeFailure,
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::MessageTooLarge => "OBS message is too large",
            Self::MalformedJson => "OBS message is malformed JSON",
            Self::NotObject => "OBS message is not a JSON object",
            Self::MissingOpcode => "OBS message has no opcode",
            Self::InvalidOpcode => "OBS message opcode is invalid",
            Self::WrongOpcode => "OBS message has the wrong opcode",
            Self::MissingData => "OBS message has no data payload",
            Self::InvalidData => "OBS data payload is invalid",
            Self::MissingField => "OBS message is missing a required field",
            Self::InvalidFieldType => "OBS message has a field with the wrong type",
            Self::InvalidFieldValue => "OBS message has a field with an invalid value",
            Self::StringTooLong => "OBS message contains an oversized string",
            Self::AuthenticationRequired => "OBS authentication is required",
            Self::UnsupportedRpcVersion => "OBS RPC version is unsupported",
            Self::InvalidRequestId => "OBS request ID is invalid",
            Self::EncodeFailure => "OBS request could not be encoded",
        };
        f.write_str(message)
    }
}

impl std::error::Error for ProtocolError {}

/// OBS WebSocket v5 close-code classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObsCloseCode {
    /// OBS reported an unspecified reason (4000).
    UnknownReason,
    /// OBS could not decode the message (4002).
    MessageDecodeError,
    /// Required data was absent (4003).
    MissingDataField,
    /// A field had the wrong type (4004).
    InvalidDataFieldType,
    /// A field had an invalid value (4005).
    InvalidDataFieldValue,
    /// OBS received an unknown opcode (4006).
    UnknownOpCode,
    /// A request arrived before identification (4007).
    NotIdentified,
    /// A second identification was attempted (4008).
    AlreadyIdentified,
    /// Authentication failed (4009).
    AuthenticationFailed,
    /// The RPC version was unsupported (4010).
    UnsupportedRpcVersion,
    /// The OBS session was invalidated (4011).
    SessionInvalidated,
    /// A requested feature was unsupported (4012).
    UnsupportedFeature,
    /// Any close code not listed above.
    Unknown(u16),
}

impl ObsCloseCode {
    /// Returns true only for OBS authentication-failure code 4009.
    pub fn is_auth_failure(self) -> bool {
        matches!(self, Self::AuthenticationFailed)
    }
}

/// Maps a raw OBS close code to its v5 meaning.
pub fn close_code_reason(code: u16) -> ObsCloseCode {
    match code {
        4000 => ObsCloseCode::UnknownReason,
        4002 => ObsCloseCode::MessageDecodeError,
        4003 => ObsCloseCode::MissingDataField,
        4004 => ObsCloseCode::InvalidDataFieldType,
        4005 => ObsCloseCode::InvalidDataFieldValue,
        4006 => ObsCloseCode::UnknownOpCode,
        4007 => ObsCloseCode::NotIdentified,
        4008 => ObsCloseCode::AlreadyIdentified,
        4009 => ObsCloseCode::AuthenticationFailed,
        4010 => ObsCloseCode::UnsupportedRpcVersion,
        4011 => ObsCloseCode::SessionInvalidated,
        4012 => ObsCloseCode::UnsupportedFeature,
        other => ObsCloseCode::Unknown(other),
    }
}

/// Parses a bounded OBS Hello text message.
pub fn parse_hello(text: &str) -> Result<Hello, ProtocolError> {
    let root = parse_object(text)?;
    require_opcode(&root, OP_HELLO)?;
    let data = required_data(&root)?;

    let rpc_version = u32::try_from(required_u64(data, "rpcVersion")?)
        .map_err(|_| ProtocolError::InvalidFieldValue)?;
    if rpc_version == 0 {
        return Err(ProtocolError::InvalidFieldValue);
    }
    let obs_websocket_version = required_bounded_string(data, "obsWebSocketVersion", true)?;

    let authentication = match data.get("authentication") {
        None => None,
        Some(value) => {
            let auth = value.as_object().ok_or(ProtocolError::InvalidFieldType)?;
            let challenge = required_bounded_string(auth, "challenge", false)?;
            let salt = required_bounded_string(auth, "salt", false)?;
            Some(AuthChallenge { challenge, salt })
        }
    };

    Ok(Hello {
        obs_websocket_version,
        rpc_version,
        authentication,
    })
}

/// Computes the OBS v5 challenge response for a locally held password.
pub fn auth_response(password: &Secret, salt: &str, challenge: &str) -> String {
    let password_salt = format!("{}{}", password.0, salt);
    let secret = STANDARD.encode(Sha256::digest(password_salt.as_bytes()));
    let secret_challenge = format!("{}{}", secret, challenge);
    STANDARD.encode(Sha256::digest(secret_challenge.as_bytes()))
}

/// Builds an OBS Identify message with no event subscriptions.
pub fn build_identify(hello: &Hello, password: Option<&Secret>) -> Result<String, ProtocolError> {
    if hello.rpc_version < OBS_RPC_VERSION {
        return Err(ProtocolError::UnsupportedRpcVersion);
    }

    let mut data = Map::new();
    data.insert("rpcVersion".to_owned(), json!(OBS_RPC_VERSION));
    // This client deliberately subscribes to no OBS events.
    data.insert("eventSubscriptions".to_owned(), json!(0));
    if let Some(challenge) = &hello.authentication {
        validate_auth_challenge(challenge)?;
        let Some(password) = password else {
            return Err(ProtocolError::AuthenticationRequired);
        };
        let response = auth_response(password, &challenge.salt, &challenge.challenge);
        data.insert("authentication".to_owned(), Value::String(response));
    }

    let mut root = Map::new();
    root.insert("op".to_owned(), json!(OP_IDENTIFY));
    root.insert("d".to_owned(), Value::Object(data));
    serde_json::to_string(&Value::Object(root)).map_err(|_| ProtocolError::EncodeFailure)
}

/// Parses a bounded OBS Identified text message.
pub fn parse_identified(text: &str) -> Result<Identified, ProtocolError> {
    let root = parse_object(text)?;
    require_opcode(&root, OP_IDENTIFIED)?;
    let data = required_data(&root)?;
    let negotiated_rpc_version = u32::try_from(required_u64(data, "negotiatedRpcVersion")?)
        .map_err(|_| ProtocolError::UnsupportedRpcVersion)?;
    if negotiated_rpc_version != OBS_RPC_VERSION {
        return Err(ProtocolError::UnsupportedRpcVersion);
    }
    Ok(Identified {
        negotiated_rpc_version,
    })
}

/// Closed set of recorder requests supported by this crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlRequest {
    /// Start OBS replay buffering.
    StartReplayBuffer,
    /// Stop OBS replay buffering.
    StopReplayBuffer,
    /// Save the current OBS replay buffer.
    SaveReplayBuffer,
    /// Start local recording in OBS.
    StartRecord,
    /// Stop local recording in OBS.
    StopRecord,
    /// Query OBS replay-buffer status.
    GetReplayBufferStatus,
}

impl ControlRequest {
    /// Every supported control request, for exhaustive policy checks.
    pub const ALL: [Self; 6] = [
        Self::StartReplayBuffer,
        Self::StopReplayBuffer,
        Self::SaveReplayBuffer,
        Self::StartRecord,
        Self::StopRecord,
        Self::GetReplayBufferStatus,
    ];

    /// Builds a request message after validating its bounded request ID.
    pub fn build(&self, request_id: &str) -> Result<String, ProtocolError> {
        if !valid_request_id(request_id) {
            return Err(ProtocolError::InvalidRequestId);
        }
        let request_type = match self {
            Self::StartReplayBuffer => "StartReplayBuffer",
            Self::StopReplayBuffer => "StopReplayBuffer",
            Self::SaveReplayBuffer => "SaveReplayBuffer",
            Self::StartRecord => "StartRecord",
            Self::StopRecord => "StopRecord",
            Self::GetReplayBufferStatus => "GetReplayBufferStatus",
        };
        let message = json!({
            "op": OP_REQUEST,
            "d": {
                "requestType": request_type,
                "requestId": request_id,
            }
        });
        serde_json::to_string(&message).map_err(|_| ProtocolError::EncodeFailure)
    }
}

/// Parses a bounded OBS RequestResponse message.
pub fn parse_request_response(text: &str) -> Result<RequestResponse, ProtocolError> {
    let root = parse_object(text)?;
    require_opcode(&root, OP_REQUEST_RESPONSE)?;
    let data = required_data(&root)?;
    parse_request_response_data(data)
}

/// Parses one bounded server event or request-response frame.
pub(crate) fn parse_server_frame(text: &str) -> Result<ServerFrame, ProtocolError> {
    let root = parse_object(text)?;
    let opcode = required_opcode(&root)?;
    let data = required_data(&root)?;
    match u32::try_from(opcode) {
        Ok(OP_EVENT) => {
            required_bounded_string(data, "eventType", false)?;
            required_u64(data, "eventIntent")?;
            if data
                .get("eventData")
                .is_some_and(|event_data| !event_data.is_object())
            {
                return Err(ProtocolError::InvalidFieldType);
            }
            Ok(ServerFrame::Event)
        }
        Ok(OP_REQUEST_RESPONSE) => Ok(ServerFrame::RequestResponse(parse_request_response_data(
            data,
        )?)),
        _ => Err(ProtocolError::WrongOpcode),
    }
}

fn parse_request_response_data(
    data: &Map<String, Value>,
) -> Result<RequestResponse, ProtocolError> {
    let request_id = required_bounded_string(data, "requestId", false)?;
    let status = data
        .get("requestStatus")
        .and_then(Value::as_object)
        .ok_or(ProtocolError::InvalidFieldType)?;
    let ok = status
        .get("result")
        .and_then(Value::as_bool)
        .ok_or(ProtocolError::InvalidFieldType)?;
    let code = status
        .get("code")
        .and_then(Value::as_i64)
        .ok_or(ProtocolError::InvalidFieldType)?;
    Ok(RequestResponse {
        request_id,
        ok,
        code,
    })
}

fn parse_object(text: &str) -> Result<Value, ProtocolError> {
    if text.len() > MAX_MESSAGE_BYTES {
        return Err(ProtocolError::MessageTooLarge);
    }
    let value: Value = serde_json::from_str(text).map_err(|_| ProtocolError::MalformedJson)?;
    value.as_object().ok_or(ProtocolError::NotObject)?;
    Ok(value)
}

fn required_opcode(root: &Value) -> Result<u64, ProtocolError> {
    root.as_object()
        .ok_or(ProtocolError::NotObject)?
        .get("op")
        .ok_or(ProtocolError::MissingOpcode)?
        .as_u64()
        .ok_or(ProtocolError::InvalidOpcode)
}

fn require_opcode(root: &Value, expected: u32) -> Result<(), ProtocolError> {
    let opcode = required_opcode(root)?;
    if opcode != u64::from(expected) {
        return Err(ProtocolError::WrongOpcode);
    }
    Ok(())
}

fn required_data(root: &Value) -> Result<&Map<String, Value>, ProtocolError> {
    let root = root.as_object().ok_or(ProtocolError::NotObject)?;
    root.get("d")
        .ok_or(ProtocolError::MissingData)?
        .as_object()
        .ok_or(ProtocolError::InvalidData)
}

fn required_u64(data: &Map<String, Value>, key: &str) -> Result<u64, ProtocolError> {
    let value = data.get(key).ok_or(ProtocolError::MissingField)?;
    value.as_u64().ok_or(ProtocolError::InvalidFieldType)
}

fn required_bounded_string(
    data: &Map<String, Value>,
    key: &str,
    allow_empty: bool,
) -> Result<String, ProtocolError> {
    let value = data.get(key).ok_or(ProtocolError::MissingField)?;
    let value = value.as_str().ok_or(ProtocolError::InvalidFieldType)?;
    if value.len() > MAX_STORED_STRING_BYTES {
        return Err(ProtocolError::StringTooLong);
    }
    if !allow_empty && value.is_empty() {
        return Err(ProtocolError::InvalidFieldValue);
    }
    Ok(value.to_owned())
}

fn validate_auth_challenge(challenge: &AuthChallenge) -> Result<(), ProtocolError> {
    if challenge.challenge.is_empty() || challenge.salt.is_empty() {
        return Err(ProtocolError::InvalidFieldValue);
    }
    if challenge.challenge.len() > MAX_STORED_STRING_BYTES
        || challenge.salt.len() > MAX_STORED_STRING_BYTES
    {
        return Err(ProtocolError::StringTooLong);
    }
    Ok(())
}

fn valid_request_id(request_id: &str) -> bool {
    !request_id.is_empty()
        && request_id.len() <= MAX_REQUEST_ID_BYTES
        && request_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}
