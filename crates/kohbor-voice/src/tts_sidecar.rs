//! Local TTS sidecar provider behind `TtsProvider` (VOICE-003/006/007). std only, no shell.
//!
//! Line protocol over the child's stdin and stdout (version 1), one clause per exchange:
//! * host to sidecar: one line `KTTS1 <th|en> <clause text>\n` (control characters in the text are
//!   replaced by spaces so the framing cannot break; text is at most `MAX_CLAUSE_BYTES` bytes);
//! * sidecar to host: one JSON header line `{"state": "...", "sample_rate": N, "byte_length": N}`
//!   with state one of `ready`, `preparing`, `missing_model`, `device_error`, `timeout`,
//!   `unavailable`. Only `ready` carries `sample_rate` (8000..=48000) and `byte_length` (even,
//!   1..=`MAX_CLAUSE_PCM_BYTES`), and only `ready` is followed by exactly `byte_length` bytes of raw
//!   little-endian 16-bit mono PCM.
//!
//! The command comes from configuration (no default, no path guessing). Time is injected. Cancel
//! never joins: the child is handed to a detached thread that kills and reaps it, and the helper
//! threads end on their own when the pipes close, so a hung engine can never block the caller
//! (VOICE-006). A cancelled child is never read again, so its late audio cannot reach a later
//! clause; the driver's fence (`TtsDriver::run`) additionally drops a clause that finished after a
//! cancel or supersede. Text is never logged or kept beyond the request bytes, which are zeroed,
//! and Debug is redacted. No cloud code.

use crate::sidecar::{zero_bytes, SidecarConfig};
use crate::stt::{DeviceError, Warmth};
use crate::tts::{PcmClause, TtsProvider, TtsReadiness, TtsReply, TtsState};
use crate::Millis;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Longest clause text accepted, in UTF-8 bytes. Provisional (see NOTES.md).
pub const MAX_CLAUSE_BYTES: usize = 1024;
/// Largest PCM payload per clause: 15 s of 24 kHz 16-bit mono. Provisional (see NOTES.md); the
/// spike's clauses were 1.6 to 2.6 s of audio.
pub const MAX_CLAUSE_PCM_BYTES: usize = 24_000 * 2 * 15;
pub const MIN_SAMPLE_RATE: u32 = 8_000;
pub const MAX_SAMPLE_RATE: u32 = 48_000;
/// Longest header line accepted; a longer one is a protocol error.
pub const MAX_HEADER_LINE: usize = 4096;
/// The one short Thai word of the warm-up request (a greeting). Its audio is discarded.
pub const WARM_CLAUSE: &str = "สวัสดี";
/// Real-time wait slice between checks of the cancel flags and the injected clock.
const POLL: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TtsRequestError {
    /// Only `th` and `en` exist in the protocol.
    BadLanguage,
    Empty,
    TextTooLong,
}

/// One request line. The caller owns the result and should zero it.
pub fn encode_request(language: &str, clause: &str) -> Result<Vec<u8>, TtsRequestError> {
    if !matches!(language, "th" | "en") {
        return Err(TtsRequestError::BadLanguage);
    }
    if clause.trim().is_empty() {
        return Err(TtsRequestError::Empty);
    }
    if clause.len() > MAX_CLAUSE_BYTES {
        return Err(TtsRequestError::TextTooLong);
    }
    let mut out = Vec::with_capacity(clause.len() + 12);
    out.extend_from_slice(b"KTTS1 ");
    out.extend_from_slice(language.as_bytes());
    out.push(b' ');
    let mut buf = [0u8; 4];
    for ch in clause.chars() {
        let ch = if ch.is_control() { ' ' } else { ch };
        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
    }
    zero_bytes(&mut buf);
    out.push(b'\n');
    Ok(out)
}

/// A well-formed header.
#[derive(Debug, PartialEq, Eq)]
pub enum ParsedHeader {
    Ready {
        sample_rate: u32,
        byte_length: usize,
    },
    State(TtsState),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderError {
    Malformed,
    /// A ready header announcing more than `MAX_CLAUSE_PCM_BYTES`.
    Oversize,
}

enum Val {
    Str(Vec<u8>),
    Num(Option<u64>),
    Other,
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

impl Scan<'_> {
    fn ws(&mut self) {
        while matches!(self.b.get(self.i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> Result<(), HeaderError> {
        self.ws();
        if self.b.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(HeaderError::Malformed)
        }
    }
    /// A string without escapes (headers carry only plain ASCII words).
    fn string(&mut self) -> Result<Vec<u8>, HeaderError> {
        self.eat(b'"')?;
        let start = self.i;
        loop {
            match self.b.get(self.i).ok_or(HeaderError::Malformed)? {
                b'"' => break,
                0..=0x1f | b'\\' => return Err(HeaderError::Malformed),
                _ => self.i += 1,
            }
        }
        let v = self.b[start..self.i].to_vec();
        self.i += 1;
        std::str::from_utf8(&v).map_err(|_| HeaderError::Malformed)?;
        Ok(v)
    }
    fn value(&mut self) -> Result<Val, HeaderError> {
        self.ws();
        match self.b.get(self.i).ok_or(HeaderError::Malformed)? {
            b'"' => Ok(Val::Str(self.string()?)),
            b'{' | b'[' => Err(HeaderError::Malformed),
            _ => {
                let start = self.i;
                while matches!(self.b.get(self.i), Some(c) if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.'))
                {
                    self.i += 1;
                }
                if self.i == start {
                    return Err(HeaderError::Malformed);
                }
                let t = &self.b[start..self.i];
                // Digits only: a sign, a fraction or an exponent is not an unsigned integer.
                let n = if t.iter().all(u8::is_ascii_digit) {
                    std::str::from_utf8(t)
                        .ok()
                        .and_then(|s| s.parse::<u64>().ok())
                } else {
                    None
                };
                Ok(if t.iter().all(u8::is_ascii_digit) {
                    Val::Num(n)
                } else {
                    Val::Other
                })
            }
        }
    }
}

/// Parse one header line (without its newline). Flat object only; unknown keys with string,
/// number or boolean values are ignored; nested values, escapes, trailing bytes and bad UTF-8
/// are errors.
pub fn parse_header(line: &[u8]) -> Result<ParsedHeader, HeaderError> {
    let mut s = Scan { b: line, i: 0 };
    s.eat(b'{')?;
    let mut state: Option<Vec<u8>> = None;
    let (mut rate, mut len): (Option<Val>, Option<Val>) = (None, None);
    loop {
        let key = s.string()?;
        s.eat(b':')?;
        let v = s.value()?;
        match (key.as_slice(), v) {
            (b"state", Val::Str(t)) => state = Some(t),
            (b"state", _) => return Err(HeaderError::Malformed),
            (b"sample_rate", v) => rate = Some(v),
            (b"byte_length", v) => len = Some(v),
            _ => {}
        }
        s.ws();
        match s.b.get(s.i) {
            Some(b',') => s.i += 1,
            Some(b'}') => {
                s.i += 1;
                break;
            }
            _ => return Err(HeaderError::Malformed),
        }
    }
    s.ws();
    if s.i != s.b.len() {
        return Err(HeaderError::Malformed);
    }
    let state_word = |w: &[u8]| match w {
        b"preparing" => Some(TtsState::Preparing),
        b"missing_model" => Some(TtsState::MissingModel),
        b"device_error" => Some(TtsState::Device(DeviceError::Missing)),
        b"timeout" => Some(TtsState::Timeout),
        b"unavailable" => Some(TtsState::Unavailable),
        _ => None,
    };
    match state.as_deref() {
        Some(b"ready") => {
            let Some(Val::Num(Some(rate))) = rate else {
                return Err(HeaderError::Malformed);
            };
            let Some(Val::Num(Some(len))) = len else {
                return Err(HeaderError::Malformed);
            };
            let sample_rate = u32::try_from(rate)
                .ok()
                .filter(|r| (MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(r))
                .ok_or(HeaderError::Malformed)?;
            if len == 0 || len % 2 != 0 {
                return Err(HeaderError::Malformed);
            }
            if len > MAX_CLAUSE_PCM_BYTES as u64 {
                return Err(HeaderError::Oversize);
            }
            Ok(ParsedHeader::Ready {
                sample_rate,
                byte_length: len as usize,
            })
        }
        Some(w) => state_word(w)
            .map(ParsedHeader::State)
            .ok_or(HeaderError::Malformed),
        None => Err(HeaderError::Malformed),
    }
}

/// Set from any thread to abandon the running call; cleared when the call ends.
#[derive(Clone, Debug, Default)]
pub struct TtsCancelToken(Arc<AtomicBool>);

impl TtsCancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

enum Msg {
    Clause {
        sample_rate: u32,
        pcm: Vec<u8>,
    },
    State(TtsState),
    /// End of stream, read error, over-long line, malformed header, short PCM or oversize.
    Bad,
}

struct Live {
    child: Child,
    req_tx: Option<Sender<Vec<u8>>>,
    rep_rx: Receiver<Msg>,
}

impl Live {
    fn spawn(cfg: &SidecarConfig) -> Option<Live> {
        let mut cmd = Command::new(&cfg.program);
        cmd.args(&cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().ok()?;
        let (mut stdin, stdout) = (child.stdin.take()?, child.stdout.take()?);
        let (req_tx, req_rx) = mpsc::channel::<Vec<u8>>();
        let (rep_tx, rep_rx) = mpsc::channel::<Msg>();
        // Helper threads are never joined: they end when the pipes close after the kill.
        std::thread::spawn(move || {
            for mut buf in req_rx {
                let r = stdin.write_all(&buf).and_then(|()| stdin.flush());
                zero_bytes(&mut buf);
                if r.is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                let n = (&mut r)
                    .take(MAX_HEADER_LINE as u64 + 1)
                    .read_until(b'\n', &mut line);
                if !matches!(n, Ok(n) if n > 0) || line.last() != Some(&b'\n') {
                    let _ = rep_tx.send(Msg::Bad);
                    return;
                }
                line.pop();
                let msg = match parse_header(&line) {
                    Ok(ParsedHeader::State(s)) => Msg::State(s),
                    Ok(ParsedHeader::Ready {
                        sample_rate,
                        byte_length,
                    }) => {
                        let mut pcm = vec![0u8; byte_length];
                        if r.read_exact(&mut pcm).is_err() {
                            let _ = rep_tx.send(Msg::Bad);
                            return;
                        }
                        Msg::Clause { sample_rate, pcm }
                    }
                    Err(_) => {
                        let _ = rep_tx.send(Msg::Bad);
                        return;
                    }
                };
                if rep_tx.send(msg).is_err() {
                    return;
                }
            }
        });
        Some(Live {
            child,
            req_tx: Some(req_tx),
            rep_rx,
        })
    }

    /// Hand the child to a detached thread that kills and reaps it. Returns at once.
    fn kill_detached(mut self) {
        std::thread::spawn(move || {
            drop(self.req_tx.take());
            let _ = self.child.kill();
            let _ = self.child.wait();
            while let Ok(Msg::Clause { mut pcm, .. }) = self.rep_rx.try_recv() {
                zero_bytes(&mut pcm);
            }
        });
    }
}

/// `TtsProvider` over a persistent local child process. One clause at a time.
pub struct SidecarTts {
    config: SidecarConfig,
    timeout_ms: Millis,
    clock: Box<dyn FnMut() -> Millis + Send>,
    cancel: TtsCancelToken,
    live: Option<Live>,
}

impl fmt::Debug for SidecarTts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SidecarTts")
            .field("config", &self.config)
            .field("timeout_ms", &self.timeout_ms)
            .field("running", &self.live.is_some())
            .finish()
    }
}

impl SidecarTts {
    /// `clock` returns monotonic milliseconds; `timeout_ms` (per clause) has no default (see NOTES.md).
    pub fn new(
        config: SidecarConfig,
        timeout_ms: Millis,
        clock: Box<dyn FnMut() -> Millis + Send>,
    ) -> Self {
        Self {
            config,
            timeout_ms,
            clock,
            cancel: TtsCancelToken::default(),
            live: None,
        }
    }

    pub fn cancel_token(&self) -> TtsCancelToken {
        self.cancel.clone()
    }

    /// True while a child process is loaded.
    pub fn running(&self) -> bool {
        self.live.is_some()
    }

    fn stop(&mut self) {
        if let Some(l) = self.live.take() {
            l.kill_detached();
        }
    }

    fn exchange(&mut self, clause: &str, language: &str, abort: &dyn Fn() -> bool) -> TtsReply {
        let unavailable = TtsReply::State(TtsState::Unavailable);
        let Ok(mut req) = encode_request(language, clause) else {
            return unavailable;
        };
        if self.cancel.0.load(Ordering::SeqCst) || abort() {
            zero_bytes(&mut req);
            return unavailable;
        }
        // Anything already waiting is an unsolicited or stale reply: the child is not trusted.
        if matches!(&self.live, Some(l) if l.rep_rx.try_recv().is_ok()) {
            self.stop();
        }
        if self.live.is_none() {
            self.live = Live::spawn(&self.config);
        }
        let sent = match self.live.as_ref().and_then(|l| l.req_tx.as_ref()) {
            Some(tx) => tx.send(req).map_err(|e| e.0),
            None => Err(req),
        };
        if let Err(mut back) = sent {
            zero_bytes(&mut back);
            self.stop();
            return unavailable;
        }
        let start = (self.clock)();
        loop {
            if self.cancel.0.load(Ordering::SeqCst) || abort() {
                self.stop();
                return unavailable;
            }
            if (self.clock)().saturating_sub(start) >= self.timeout_ms {
                self.stop();
                return TtsReply::State(TtsState::Timeout);
            }
            let msg = match self.live.as_ref() {
                Some(l) => l.rep_rx.recv_timeout(POLL),
                None => return unavailable,
            };
            match msg {
                Ok(Msg::Clause {
                    sample_rate,
                    mut pcm,
                }) => {
                    let samples = pcm
                        .chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]))
                        .collect();
                    zero_bytes(&mut pcm);
                    return TtsReply::Clause(PcmClause {
                        sample_rate,
                        samples,
                    });
                }
                Ok(Msg::State(s)) => {
                    // A loading sidecar is worth keeping; every other state ends it.
                    if s != TtsState::Preparing {
                        self.stop();
                    }
                    return TtsReply::State(s);
                }
                Ok(Msg::Bad) | Err(RecvTimeoutError::Disconnected) => {
                    self.stop();
                    return unavailable;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

impl TtsProvider for SidecarTts {
    /// One tiny Thai word, audio discarded: the sidecar process starts (lazily, as for a clause) and
    /// the reply says whether the model is loaded. A loading model answers `preparing` at once
    /// without synthesising anything; only the final "is it ready" probe costs one short word. The
    /// returned samples are zeroed and dropped: nothing is played, stored or sent to a sink. A
    /// loading model keeps its child; every other outcome (including a timeout) leaves none.
    fn warm(&mut self) -> Option<Warmth> {
        let reply = self.exchange(WARM_CLAUSE, "th", &|| false);
        self.cancel.0.store(false, Ordering::SeqCst);
        Some(match reply {
            TtsReply::Clause(mut clause) => {
                clause.samples.fill(0);
                Warmth::Ready
            }
            TtsReply::State(TtsState::Preparing) => Warmth::Loading,
            TtsReply::State(_) => Warmth::Failed,
        })
    }

    fn cool(&mut self) {
        self.stop();
    }

    /// Readiness is only learned by asking: a loading or missing model is answered by the first
    /// `synthesize` (`Preparing`, `MissingModel`), so this reports `Ready`.
    fn readiness(&self) -> TtsReadiness {
        TtsReadiness::Ready
    }

    /// A cancelled call (token or `abort`) returns `Unavailable` (the port has no cancelled state);
    /// the driver drops it through the fence. The child is killed from a detached thread.
    fn synthesize(&mut self, clause: &str, language: &str, abort: &dyn Fn() -> bool) -> TtsReply {
        let reply = self.exchange(clause, language, abort);
        self.cancel.0.store(false, Ordering::SeqCst);
        reply
    }
}

impl Drop for SidecarTts {
    fn drop(&mut self) {
        self.stop();
    }
}
