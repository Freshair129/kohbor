//! Loopback-only OBS transport boundary and explicit user-intent session surface.
//!
//! The crate accepts an injected connector; it never creates sockets, threads or timers.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use super::obs_health::{
    HealthInput, PendingSave, QueueError, RecorderHealth, RecorderStatus, SaveCompletion,
    Transition, MAX_PENDING_SAVES, SAVE_TIMEOUT_MS,
};
use super::obs_protocol::{
    build_identify, parse_hello, parse_identified, parse_server_frame, ControlRequest,
    ProtocolError, RequestResponse, Secret, ServerFrame,
};
use crate::SaveOutcome;

const MAX_TRACKED_REQUESTS: usize = MAX_PENDING_SAVES + 2;

/// A literal-loopback OBS endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopbackEndpoint {
    host: LoopbackHost,
    port: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopbackHost {
    Ipv4,
    Ipv6,
}

/// Error when a host or port is outside the strict local-only policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardError {
    /// Host spelling is not an allowed loopback literal or localhost.
    InvalidHost,
    /// Port zero is not a connectable OBS endpoint.
    InvalidPort,
}

impl LoopbackEndpoint {
    /// Parses one of the exact permitted host spellings and a nonzero port.
    pub fn parse(host: &str, port: u16) -> Result<Self, GuardError> {
        if port == 0 {
            return Err(GuardError::InvalidPort);
        }
        if host.is_empty()
            || !host.is_ascii()
            || host
                .bytes()
                .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
        {
            return Err(GuardError::InvalidHost);
        }
        let parsed_host = if host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost") {
            LoopbackHost::Ipv4
        } else if host == "::1" || host == "[::1]" {
            LoopbackHost::Ipv6
        } else {
            return Err(GuardError::InvalidHost);
        };
        Ok(Self {
            host: parsed_host,
            port,
        })
    }

    /// Returns a literal loopback socket address; localhost is never DNS-resolved.
    pub fn socket_addr(&self) -> SocketAddr {
        match self.host {
            LoopbackHost::Ipv4 => SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port),
            LoopbackHost::Ipv6 => SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), self.port),
        }
    }
}

/// A direct user action that may authorize one recorder operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserAction {
    /// Explicitly connect to local OBS.
    Connect,
    /// Explicitly start OBS replay buffering.
    StartReplayBuffer,
    /// Explicitly start local recording in OBS.
    StartRecord,
    /// Explicitly save the replay buffer as a clip.
    SaveClip,
    /// Explicitly stop this recorder session.
    Stop,
}

/// A consumed proof that the caller handled a direct user gesture.
pub struct UserIntent {
    action: UserAction,
}

impl UserIntent {
    /// Creates intent for an action; call only from the handler of a direct user gesture.
    pub fn explicit(action: UserAction) -> Self {
        Self { action }
    }
}

/// Local transport failures exposed by an injected OBS transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    /// Transport I/O failed.
    Io,
    /// A caller-supplied transport deadline elapsed.
    TimedOut,
    /// The connection was lost.
    Disconnected,
}

/// One event produced by the injected transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportEvent {
    /// A text WebSocket message.
    Text(String),
    /// The peer closed the connection, optionally with a close code.
    Closed { code: Option<u16> },
}

/// Injectable text transport for OBS WebSocket messages.
pub trait ObsTransport {
    /// Sends one text message.
    fn send_text(&mut self, text: &str) -> Result<(), TransportError>;
    /// Receives one event, using any timeout policy owned by the caller.
    fn recv(&mut self) -> Result<TransportEvent, TransportError>;
}

/// Injectable connector that can receive only a validated loopback endpoint.
pub trait ObsConnector {
    /// Transport implementation returned by this connector.
    type Transport: ObsTransport;

    /// Connects to a validated literal-loopback endpoint.
    fn connect(&mut self, endpoint: &LoopbackEndpoint) -> Result<Self::Transport, TransportError>;
}

/// Explicit save intent data before it is added to the pending queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    /// Caller-assigned save identifier.
    pub save_id: u64,
    /// Event identifier associated with this clip.
    pub event_id: String,
    /// Caller-supplied timestamp for the save request.
    pub requested_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TrackedRequest {
    kind: TrackedRequestKind,
    requested_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackedRequestKind {
    Save { save_id: u64 },
    StartReplayBuffer,
    StartRecord,
}

/// Result of processing one established-session frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollOutcome {
    /// An event, unknown request ID, or already-resolved request ID was ignored.
    Ignored,
    /// OBS accepted a non-save control request.
    RequestAccepted,
    /// OBS rejected a non-save control request with this response code.
    RequestRejected { code: i64 },
    /// A save request resolved. `Saved { measured: None }` means OBS accepted the
    /// request, but this crate has no subscription or measurement proving a clip exists.
    SaveResolved { save_id: u64, outcome: SaveOutcome },
}

/// Application lifecycle input used to demonstrate no implicit recorder startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    /// Desktop application started.
    AppStarted,
    /// A match became active.
    MatchEntered,
    /// A match ended.
    MatchLeft,
    /// Desktop application is exiting.
    AppExiting,
}

/// Typed failure from an injected, user-started OBS session.
#[derive(PartialEq, Eq)]
pub enum SessionError {
    /// The supplied intent does not authorize the requested operation.
    IntentMismatch,
    /// A connection is already being established or is ready.
    AlreadyActive,
    /// The requested operation cannot run in the current state.
    NotReady(RecorderStatus),
    /// Request identifiers are exhausted.
    RequestIdExhausted,
    /// The bounded map of outstanding OBS requests is full.
    RequestMapFull,
    /// A peer message failed protocol validation, with health effects.
    Protocol {
        /// Safe typed protocol error.
        error: ProtocolError,
        /// Health transition and saves failed by it.
        transition: Transition,
    },
    /// Locally generated request JSON could not be encoded.
    RequestEncoding(ProtocolError),
    /// An injected transport failed, with health effects.
    Transport {
        /// Transport error.
        error: TransportError,
        /// Health transition and saves failed by it.
        transition: Transition,
    },
    /// OBS closed the connection, with health effects.
    Closed {
        /// OBS close code, if supplied.
        code: Option<u16>,
        /// Health transition and saves failed by it.
        transition: Transition,
    },
    /// A pending-save request could not be queued.
    Queue(QueueError),
}

impl std::fmt::Debug for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IntentMismatch => f.write_str("SessionError::IntentMismatch"),
            Self::AlreadyActive => f.write_str("SessionError::AlreadyActive"),
            Self::NotReady(status) => f
                .debug_tuple("SessionError::NotReady")
                .field(status)
                .finish(),
            Self::RequestIdExhausted => f.write_str("SessionError::RequestIdExhausted"),
            Self::RequestMapFull => f.write_str("SessionError::RequestMapFull"),
            Self::Protocol { error, .. } => f
                .debug_tuple("SessionError::Protocol")
                .field(error)
                .finish(),
            Self::RequestEncoding(error) => f
                .debug_tuple("SessionError::RequestEncoding")
                .field(error)
                .finish(),
            Self::Transport { error, .. } => f
                .debug_tuple("SessionError::Transport")
                .field(error)
                .finish(),
            Self::Closed { code, .. } => f.debug_tuple("SessionError::Closed").field(code).finish(),
            Self::Queue(error) => f.debug_tuple("SessionError::Queue").field(error).finish(),
        }
    }
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::IntentMismatch => "user intent does not authorize this OBS operation",
            Self::AlreadyActive => "OBS recorder session is already active",
            Self::NotReady(_) => "OBS recorder session is not ready",
            Self::RequestIdExhausted => "OBS request ID space is exhausted",
            Self::RequestMapFull => "OBS has too many outstanding requests",
            Self::Protocol { .. } => "OBS protocol operation failed",
            Self::RequestEncoding(_) => "OBS request could not be encoded",
            Self::Transport { .. } => "OBS transport operation failed",
            Self::Closed { .. } => "OBS closed the recorder session",
            Self::Queue(_) => "OBS pending-save queue rejected the request",
        };
        f.write_str(message)
    }
}

impl std::error::Error for SessionError {}

/// User-started OBS session using only the injected connector and transport.
pub struct ObsSession<C: ObsConnector> {
    connector: C,
    transport: Option<C::Transport>,
    health: RecorderHealth,
    next_request_id: u64,
    requests: BTreeMap<String, TrackedRequest>,
}

impl<C: ObsConnector> std::fmt::Debug for ObsSession<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObsSession")
            .field("status", &self.health.status())
            .field("pending_saves", &self.health.pending_saves())
            .finish_non_exhaustive()
    }
}

impl<C: ObsConnector> ObsSession<C> {
    /// Creates an idle session without connecting or sending a message.
    pub fn new(connector: C) -> Self {
        Self {
            connector,
            transport: None,
            health: RecorderHealth::new(),
            next_request_id: 1,
            requests: BTreeMap::new(),
        }
    }

    /// Connects and completes the OBS v5 handshake after explicit user intent.
    pub fn connect(
        &mut self,
        intent: UserIntent,
        endpoint: LoopbackEndpoint,
        password: Option<Secret>,
        now_ms: u64,
    ) -> Result<(), SessionError> {
        self.require_intent(intent, UserAction::Connect)?;
        if matches!(
            self.health.status(),
            RecorderStatus::Connecting | RecorderStatus::Ready
        ) {
            return Err(SessionError::AlreadyActive);
        }
        self.apply_health(HealthInput::UserStarted, now_ms);

        let mut transport = match self.connector.connect(&endpoint) {
            Ok(transport) => transport,
            Err(error) => return Err(self.transport_failure(error, now_ms)),
        };
        let hello_text = match transport.recv() {
            Ok(TransportEvent::Text(text)) => text,
            Ok(TransportEvent::Closed { code }) => return Err(self.closed(code, now_ms)),
            Err(error) => return Err(self.transport_failure(error, now_ms)),
        };
        let hello = match parse_hello(&hello_text) {
            Ok(hello) => hello,
            Err(error) => return Err(self.protocol_failure(error, now_ms)),
        };
        let identify = match build_identify(&hello, password.as_ref()) {
            Ok(message) => message,
            Err(error) => return Err(self.protocol_failure(error, now_ms)),
        };
        if let Err(error) = transport.send_text(&identify) {
            return Err(self.transport_failure(error, now_ms));
        }
        let identified_text = match transport.recv() {
            Ok(TransportEvent::Text(text)) => text,
            Ok(TransportEvent::Closed { code }) => return Err(self.closed(code, now_ms)),
            Err(error) => return Err(self.transport_failure(error, now_ms)),
        };
        if let Err(error) = parse_identified(&identified_text) {
            return Err(self.protocol_failure(error, now_ms));
        }

        self.transport = Some(transport);
        self.apply_health(HealthInput::Connected, now_ms);
        Ok(())
    }

    /// Starts OBS replay buffering only after matching explicit user intent.
    pub fn start_replay_buffer(
        &mut self,
        intent: UserIntent,
        now_ms: u64,
    ) -> Result<(), SessionError> {
        self.require_intent(intent, UserAction::StartReplayBuffer)?;
        self.send_control(
            ControlRequest::StartReplayBuffer,
            TrackedRequestKind::StartReplayBuffer,
            now_ms,
        )
    }

    /// Starts OBS recording only after matching explicit user intent.
    pub fn start_record(&mut self, intent: UserIntent, now_ms: u64) -> Result<(), SessionError> {
        self.require_intent(intent, UserAction::StartRecord)?;
        self.send_control(
            ControlRequest::StartRecord,
            TrackedRequestKind::StartRecord,
            now_ms,
        )
    }

    /// Saves the replay buffer only after matching explicit user intent.
    pub fn request_save(
        &mut self,
        intent: UserIntent,
        save: SaveRequest,
        now_ms: u64,
    ) -> Result<(), SessionError> {
        self.require_intent(intent, UserAction::SaveClip)?;
        self.ensure_ready()?;
        let save_id = save.save_id;
        let pending = PendingSave {
            save_id: save.save_id,
            event_id: save.event_id,
            requested_at_ms: save.requested_at_ms,
        };
        self.health
            .validate_enqueue(&pending, now_ms)
            .map_err(SessionError::Queue)?;
        self.ensure_request_capacity()?;
        let (request_id, message) = self.build_control(ControlRequest::SaveReplayBuffer)?;
        self.health
            .enqueue(pending, now_ms)
            .map_err(SessionError::Queue)?;
        self.requests.insert(
            request_id,
            TrackedRequest {
                kind: TrackedRequestKind::Save { save_id },
                requested_at_ms: now_ms,
            },
        );
        self.send_message(&message, now_ms)
    }

    /// Processes one incoming frame after connection, including an OBS close.
    /// An accepted save response resolves to `Saved { measured: None }`: OBS only
    /// acknowledges the request, and this session subscribes to no event that could
    /// establish a measured saved interval or prove that a clip exists.
    pub fn poll(&mut self, now_ms: u64) -> Result<PollOutcome, SessionError> {
        let result = match self.transport.as_mut() {
            Some(transport) => transport.recv(),
            None => return Err(SessionError::NotReady(self.health.status())),
        };
        match result {
            Err(error) => Err(self.transport_failure(error, now_ms)),
            Ok(TransportEvent::Closed { code }) => Err(self.closed(code, now_ms)),
            Ok(TransportEvent::Text(text)) => match parse_server_frame(&text) {
                Ok(ServerFrame::Event) => Ok(PollOutcome::Ignored),
                Ok(ServerFrame::RequestResponse(response)) => Ok(self.resolve_response(response)),
                Err(error) => Err(self.protocol_failure(error, now_ms)),
            },
        }
    }

    /// Stops the session after matching explicit user intent, drains saves, and drops transport.
    pub fn stop(
        &mut self,
        intent: UserIntent,
        now_ms: u64,
    ) -> Result<Vec<SaveCompletion>, SessionError> {
        self.require_intent(intent, UserAction::Stop)?;
        Ok(self
            .apply_health(HealthInput::UserStopped, now_ms)
            .failed_saves)
    }

    /// Applies a caller-reported disk-pressure observation; how it is detected is
    /// outside this crate. It only degrades recorder state and never starts a session.
    pub fn observe_disk_pressure(&mut self, now_ms: u64) -> Vec<SaveCompletion> {
        self.apply_health(HealthInput::DiskLow, now_ms).failed_saves
    }

    /// Applies a caller-reported OBS-restart observation; how it is detected is
    /// outside this crate. It only degrades recorder state and never starts a session.
    pub fn observe_obs_restart(&mut self, now_ms: u64) -> Vec<SaveCompletion> {
        self.apply_health(HealthInput::ObsRestarted, now_ms)
            .failed_saves
    }

    /// Lifecycle events never connect or send. AppExiting is currently a no-op too.
    pub fn on_app_event(&mut self, _event: AppEvent) -> usize {
        0
    }

    /// Returns the current recorder status without exposing alert or telemetry state.
    pub fn status(&self) -> RecorderStatus {
        self.health.status()
    }

    /// Returns the pending-save count.
    pub fn pending_saves(&self) -> usize {
        self.health.pending_saves()
    }

    /// Expires pending saves and stale non-save requests using the caller's timestamp.
    ///
    /// Non-save requests are forgotten after `SAVE_TIMEOUT_MS`; a later OBS response
    /// for one of those request IDs is ignored. Future-dated entries have age zero.
    pub fn expire(&mut self, now_ms: u64) -> Vec<SaveCompletion> {
        let expired = self.health.expire(now_ms);
        for (save, _) in &expired {
            self.remove_save_request(save.save_id);
        }
        self.requests.retain(|_, request| match request.kind {
            TrackedRequestKind::Save { .. } => true,
            TrackedRequestKind::StartReplayBuffer | TrackedRequestKind::StartRecord => {
                now_ms.saturating_sub(request.requested_at_ms) < SAVE_TIMEOUT_MS
            }
        });
        expired
    }

    fn require_intent(&self, intent: UserIntent, expected: UserAction) -> Result<(), SessionError> {
        if intent.action == expected {
            Ok(())
        } else {
            Err(SessionError::IntentMismatch)
        }
    }

    fn ensure_ready(&self) -> Result<(), SessionError> {
        if self.health.status() == RecorderStatus::Ready && self.transport.is_some() {
            Ok(())
        } else {
            Err(SessionError::NotReady(self.health.status()))
        }
    }

    fn ensure_request_capacity(&self) -> Result<(), SessionError> {
        if self.requests.len() >= MAX_TRACKED_REQUESTS {
            Err(SessionError::RequestMapFull)
        } else {
            Ok(())
        }
    }

    fn build_control(&mut self, request: ControlRequest) -> Result<(String, String), SessionError> {
        self.ensure_request_capacity()?;
        let request_id = format!("k-{}", self.next_request_id);
        let next_request_id = self
            .next_request_id
            .checked_add(1)
            .ok_or(SessionError::RequestIdExhausted)?;
        let message = request
            .build(&request_id)
            .map_err(SessionError::RequestEncoding)?;
        self.next_request_id = next_request_id;
        Ok((request_id, message))
    }

    fn send_control(
        &mut self,
        request: ControlRequest,
        tracked: TrackedRequestKind,
        now_ms: u64,
    ) -> Result<(), SessionError> {
        self.ensure_ready()?;
        let (request_id, message) = self.build_control(request)?;
        self.requests.insert(
            request_id,
            TrackedRequest {
                kind: tracked,
                requested_at_ms: now_ms,
            },
        );
        self.send_message(&message, now_ms)
    }

    fn resolve_response(&mut self, response: RequestResponse) -> PollOutcome {
        let Some(tracked) = self.requests.remove(&response.request_id) else {
            return PollOutcome::Ignored;
        };
        match tracked.kind {
            TrackedRequestKind::Save { save_id } => {
                if self.health.complete(save_id).is_none() {
                    return PollOutcome::Ignored;
                }
                let outcome = if response.ok {
                    SaveOutcome::Saved { measured: None }
                } else {
                    SaveOutcome::Failed
                };
                PollOutcome::SaveResolved { save_id, outcome }
            }
            TrackedRequestKind::StartReplayBuffer | TrackedRequestKind::StartRecord => {
                if response.ok {
                    PollOutcome::RequestAccepted
                } else {
                    PollOutcome::RequestRejected {
                        code: response.code,
                    }
                }
            }
        }
    }

    fn remove_save_request(&mut self, save_id: u64) {
        self.requests.retain(|_, request| {
            !matches!(
                request.kind,
                TrackedRequestKind::Save { save_id: queued } if queued == save_id
            )
        });
    }

    fn apply_health(&mut self, input: HealthInput, now_ms: u64) -> Transition {
        let transition = self.health.apply(input, now_ms);
        if matches!(
            transition.to,
            RecorderStatus::Idle | RecorderStatus::Unavailable(_)
        ) {
            self.transport = None;
            self.requests.clear();
        }
        transition
    }

    fn send_message(&mut self, message: &str, now_ms: u64) -> Result<(), SessionError> {
        let result = match self.transport.as_mut() {
            Some(transport) => transport.send_text(message),
            None => return Err(SessionError::NotReady(self.health.status())),
        };
        match result {
            Ok(()) => Ok(()),
            Err(error) => Err(self.transport_failure(error, now_ms)),
        }
    }

    fn transport_failure(&mut self, error: TransportError, now_ms: u64) -> SessionError {
        let transition = self.apply_health(HealthInput::TransportFailed(error), now_ms);
        SessionError::Transport { error, transition }
    }

    fn closed(&mut self, code: Option<u16>, now_ms: u64) -> SessionError {
        let transition = self.apply_health(HealthInput::Closed { code }, now_ms);
        SessionError::Closed { code, transition }
    }

    fn protocol_failure(&mut self, error: ProtocolError, now_ms: u64) -> SessionError {
        let input = if error == ProtocolError::AuthenticationRequired {
            HealthInput::AuthRejected
        } else {
            HealthInput::ProtocolFailed
        };
        let transition = self.apply_health(input, now_ms);
        SessionError::Protocol { error, transition }
    }
}
