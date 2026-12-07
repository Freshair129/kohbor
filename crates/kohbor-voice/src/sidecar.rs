//! Local STT sidecar provider behind `SttProvider` (VOICE-004/005/007). std only, no shell.
//!
//! Line protocol over the child's stdin and stdout (version 1):
//! * host to sidecar, per turn: one header line `KSTT1 16000 1 i16le <bytes>\n` (rate, channels,
//!   format, byte length <= 480000), then exactly `<bytes>` of raw little-endian PCM;
//! * sidecar to host: exactly one JSON line `{"state": "...", "text": "..."}` with state one of
//!   `ready` (text required), `preparing`, `missing_model`, `device_error`, `timeout`, `unavailable`.
//!
//! The command comes from configuration (no default, no path guessing). Time is injected, the
//! child is killed on timeout, cancel or any protocol error, the PCM and the request bytes are
//! always zeroed, and neither text nor audio is logged or kept (Debug is redacted). There is no
//! cloud code. A superseded turn's late reply is never read: the child is killed first, and the
//! driver's generation fence (`SttDriver::complete`) drops whatever the call returned.

use crate::pcm::{PcmHandoff, MAX_PCM_BYTES, SAMPLE_RATE_HZ};
use crate::stt::{DeviceError, SttProvider, SttReply, SttState, Transcript, Warmth};
use crate::Millis;
use std::ffi::OsString;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// Longest reply line accepted; a longer one is a protocol error.
pub const MAX_REPLY_LINE: usize = 64 * 1024;
/// Real-time wait slice between checks of the cancel flag and the injected clock.
const POLL: Duration = Duration::from_millis(5);

/// Which command to run. Injected by the caller; this crate never guesses a path.
#[derive(Clone, PartialEq, Eq)]
pub struct SidecarConfig {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl fmt::Debug for SidecarConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SidecarConfig")
            .field("program", &self.program)
            .field("args", &self.args.len())
            .finish()
    }
}

/// Set from any thread to abandon the running call. The call clears it when it ends, so one
/// token serves successive turns; a cancel that lands before the call starts aborts it at once.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestError {
    /// More than 480000 bytes (VOICE-004 bound).
    Oversize,
}

/// Header plus little-endian PCM. The caller owns the result and should zero it.
pub fn encode_request(samples: &[i16]) -> Result<Vec<u8>, RequestError> {
    let bytes = samples.len() * 2;
    if bytes > MAX_PCM_BYTES {
        return Err(RequestError::Oversize);
    }
    let mut out = format!("KSTT1 {SAMPLE_RATE_HZ} 1 i16le {bytes}\n").into_bytes();
    out.reserve(bytes);
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}

/// A well-formed reply. `Ready` carries the text.
#[derive(PartialEq, Eq)]
pub enum ParsedReply {
    Ready(String),
    State(SttState),
}

impl fmt::Debug for ParsedReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParsedReply::Ready(_) => f.write_str("Ready(<redacted>)"),
            ParsedReply::State(s) => write!(f, "State({s:?})"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

pub(crate) fn zero_bytes(b: &mut [u8]) {
    for v in b.iter_mut() {
        // SAFETY: `v` is a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(v, 0) };
    }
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
    fn eat(&mut self, c: u8) -> Result<(), Malformed> {
        self.ws();
        if self.b.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(Malformed)
        }
    }
    fn hex4(&mut self) -> Result<u32, Malformed> {
        let h = self.b.get(self.i..self.i + 4).ok_or(Malformed)?;
        let s = std::str::from_utf8(h).map_err(|_| Malformed)?;
        self.i += 4;
        u32::from_str_radix(s, 16).map_err(|_| Malformed)
    }
    fn string(&mut self) -> Result<String, Malformed> {
        self.eat(b'"')?;
        let mut raw: Vec<u8> = Vec::new();
        let r = self.string_body(&mut raw);
        let out = r.and_then(|()| String::from_utf8(raw.clone()).map_err(|_| Malformed));
        zero_bytes(&mut raw);
        out
    }
    fn string_body(&mut self, raw: &mut Vec<u8>) -> Result<(), Malformed> {
        loop {
            let c = *self.b.get(self.i).ok_or(Malformed)?;
            self.i += 1;
            match c {
                b'"' => return Ok(()),
                0..=0x1f => return Err(Malformed),
                b'\\' => {
                    let e = *self.b.get(self.i).ok_or(Malformed)?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xD800..0xDC00).contains(&hi) {
                                if self.b.get(self.i..self.i + 2) != Some(b"\\u") {
                                    return Err(Malformed);
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(Malformed);
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else {
                                hi
                            };
                            char::from_u32(cp).ok_or(Malformed)?
                        }
                        _ => return Err(Malformed),
                    };
                    let mut buf = [0u8; 4];
                    raw.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    zero_bytes(&mut buf);
                }
                _ => raw.push(c),
            }
        }
    }
    /// A number, true, false or null: skipped, never interpreted.
    fn literal(&mut self) -> Result<(), Malformed> {
        let start = self.i;
        while matches!(self.b.get(self.i), Some(c) if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.'))
        {
            self.i += 1;
        }
        if self.i == start {
            Err(Malformed)
        } else {
            Ok(())
        }
    }
}

/// Parse one reply line (without its newline). Flat object only; unknown keys with string,
/// number or boolean values are ignored; nested values, trailing bytes and bad UTF-8 are errors.
pub fn parse_reply(line: &[u8]) -> Result<ParsedReply, Malformed> {
    let mut s = Scan { b: line, i: 0 };
    s.eat(b'{')?;
    let mut state: Option<String> = None;
    let mut text: Option<String> = None;
    s.ws();
    if s.b.get(s.i) == Some(&b'}') {
        return Err(Malformed);
    }
    loop {
        let key = s.string()?;
        s.eat(b':')?;
        s.ws();
        match (key.as_str(), s.b.get(s.i)) {
            ("state", Some(b'"')) => state = Some(s.string()?),
            ("text", Some(b'"')) => text = Some(s.string()?),
            (_, Some(b'"')) => drop(s.string()?),
            (_, Some(b'{' | b'[')) => return Err(Malformed),
            ("state" | "text", _) => return Err(Malformed),
            _ => s.literal()?,
        }
        s.ws();
        match s.b.get(s.i) {
            Some(b',') => s.i += 1,
            Some(b'}') => {
                s.i += 1;
                break;
            }
            _ => return Err(Malformed),
        }
    }
    s.ws();
    if s.i != s.b.len() {
        return Err(Malformed);
    }
    match state.as_deref() {
        Some("ready") => text.map(ParsedReply::Ready).ok_or(Malformed),
        Some("preparing") => Ok(ParsedReply::State(SttState::Preparing)),
        Some("missing_model") => Ok(ParsedReply::State(SttState::MissingModel)),
        Some("device_error") => Ok(ParsedReply::State(SttState::Device(DeviceError::Missing))),
        Some("timeout") => Ok(ParsedReply::State(SttState::Timeout)),
        Some("unavailable") => Ok(ParsedReply::State(SttState::Unavailable)),
        _ => Err(Malformed),
    }
}

enum Line {
    Got(Vec<u8>),
    /// End of stream, read error or an over-long line.
    Bad,
}

struct Live {
    child: Child,
    req_tx: Option<Sender<Vec<u8>>>,
    rep_rx: Receiver<Line>,
    threads: Vec<JoinHandle<()>>,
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
        let (rep_tx, rep_rx) = mpsc::channel::<Line>();
        let writer = std::thread::spawn(move || {
            for mut buf in req_rx {
                let r = stdin.write_all(&buf).and_then(|()| stdin.flush());
                zero_bytes(&mut buf);
                if r.is_err() {
                    break;
                }
            }
        });
        let reader = std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            loop {
                let mut buf = Vec::new();
                let n = (&mut r)
                    .take(MAX_REPLY_LINE as u64 + 1)
                    .read_until(b'\n', &mut buf);
                let ok = matches!(n, Ok(n) if n > 0) && buf.last() == Some(&b'\n');
                if !ok {
                    zero_bytes(&mut buf);
                    let _ = rep_tx.send(Line::Bad);
                    return;
                }
                if rep_tx.send(Line::Got(buf)).is_err() {
                    return;
                }
            }
        });
        Some(Live {
            child,
            req_tx: Some(req_tx),
            rep_rx,
            threads: vec![writer, reader],
        })
    }

    /// Kill, reap and join; afterwards no process and no helper thread remains.
    fn kill(mut self) {
        drop(self.req_tx.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        while let Ok(Line::Got(mut b)) = self.rep_rx.try_recv() {
            zero_bytes(&mut b);
        }
    }
}

/// `SttProvider` over a persistent local child process. One turn at a time.
pub struct SidecarStt {
    config: SidecarConfig,
    timeout_ms: Millis,
    clock: Box<dyn FnMut() -> Millis>,
    cancel: CancelToken,
    live: Option<Live>,
}

impl fmt::Debug for SidecarStt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SidecarStt")
            .field("config", &self.config)
            .field("timeout_ms", &self.timeout_ms)
            .field("running", &self.live.is_some())
            .finish()
    }
}

struct ZeroGuard<'a>(&'a mut PcmHandoff);
impl Drop for ZeroGuard<'_> {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl SidecarStt {
    /// `clock` returns monotonic milliseconds; `timeout_ms` has no default (see NOTES.md).
    pub fn new(
        config: SidecarConfig,
        timeout_ms: Millis,
        clock: Box<dyn FnMut() -> Millis>,
    ) -> Self {
        Self {
            config,
            timeout_ms,
            clock,
            cancel: CancelToken::default(),
            live: None,
        }
    }

    pub fn cancel_token(&self) -> CancelToken {
        self.cancel.clone()
    }

    /// True while a child process is loaded.
    pub fn running(&self) -> bool {
        self.live.is_some()
    }

    fn stop(&mut self) {
        if let Some(l) = self.live.take() {
            l.kill();
        }
    }

    fn exchange(&mut self, samples: &[i16]) -> SttReply {
        let unavailable = SttReply::State(SttState::Unavailable);
        let Ok(mut req) = encode_request(samples) else {
            return unavailable;
        };
        if self.cancel.0.load(Ordering::SeqCst) {
            zero_bytes(&mut req);
            return unavailable;
        }
        if self.live.is_none() {
            self.live = Live::spawn(&self.config);
        }
        let Some(live) = self.live.as_ref() else {
            zero_bytes(&mut req);
            return unavailable;
        };
        let sent = match live.req_tx.as_ref() {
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
            if self.cancel.0.load(Ordering::SeqCst) {
                self.stop();
                return unavailable;
            }
            if (self.clock)().saturating_sub(start) >= self.timeout_ms {
                self.stop();
                return SttReply::State(SttState::Timeout);
            }
            let msg = match self.live.as_ref() {
                Some(l) => l.rep_rx.recv_timeout(POLL),
                None => return unavailable,
            };
            match msg {
                Ok(Line::Got(mut line)) => {
                    line.pop(); // the newline
                    let parsed = parse_reply(&line);
                    zero_bytes(&mut line);
                    return match parsed {
                        Ok(ParsedReply::Ready(t)) => SttReply::Transcript(Transcript::new(t)),
                        Ok(ParsedReply::State(s)) => {
                            // A loading sidecar is worth keeping; every other state ends it.
                            if s != SttState::Preparing {
                                self.stop();
                            }
                            SttReply::State(s)
                        }
                        Err(Malformed) => {
                            self.stop();
                            unavailable
                        }
                    };
                }
                Ok(Line::Bad) | Err(RecvTimeoutError::Disconnected) => {
                    self.stop();
                    return unavailable;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

/// Samples of the silent warm-up request (62 ms at 16 kHz). Under the sidecar's 0.1 s floor, so a
/// loaded model answers at once without decoding and a loading one answers `preparing`.
pub const WARM_SAMPLES: usize = 1_000;

impl SttProvider for SidecarStt {
    /// A silent request only: the sidecar process starts (lazily, as for a turn) and the reply says
    /// whether the model is loaded. No microphone, no recording, no turn. A loading model keeps
    /// its child; every other outcome (including a timeout) leaves none.
    fn warm(&mut self) -> Option<Warmth> {
        let silence = [0i16; WARM_SAMPLES];
        let reply = self.exchange(&silence);
        self.cancel.0.store(false, Ordering::SeqCst);
        Some(match reply {
            SttReply::Transcript(_) => Warmth::Ready,
            SttReply::State(SttState::Preparing) => Warmth::Loading,
            SttReply::State(_) => Warmth::Failed,
        })
    }

    fn cool(&mut self) {
        self.stop();
    }

    /// A cancelled call returns `Unavailable` (the port has no cancelled state); the driver drops
    /// it as a superseded turn. The audio is zeroed on every path, also on panic.
    fn transcribe(&mut self, audio: &mut PcmHandoff) -> SttReply {
        let guard = ZeroGuard(audio);
        let reply = self.exchange(guard.0.samples());
        self.cancel.0.store(false, Ordering::SeqCst);
        drop(guard);
        reply
    }
}

impl Drop for SidecarStt {
    fn drop(&mut self) {
        self.stop();
    }
}
