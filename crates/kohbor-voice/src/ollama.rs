//! Local answer provider over Ollama (VOICE-005/007, MEM-001). std only: a minimal HTTP/1.1 client
//! over `TcpStream`, no new dependency, no JSON library (the narrow fields `message.content`,
//! `done` and `error` are scanned by hand).
//!
//! Rules this module enforces:
//! * Loopback only. The one accepted address is IPv4 127.0.0.1 (any port). A name such as
//!   `localhost` is never resolved (the spike measured 2.2 s extra for it) and any other address
//!   is refused with `OllamaConfigError::NotLoopback`. There is no cloud path, no key, no auth header.
//! * The request body is a fixed template. The caller injects the model name, the options, the
//!   system prompt and a closed context JSON string; the question is the only per-turn text.
//! * The exchange runs on a detached worker thread. The caller thread polls with the injected
//!   clock, so the first-byte and total limits are judged from injected time. Cancel is one
//!   atomic generation bump (`OllamaCancel::cancel`, or the port's `abort`); the call then shuts
//!   the socket down and returns. Nothing ever joins the worker. A result of a superseded
//!   generation is dropped (the worker checks the generation before it sends, and the receiving
//!   channel belongs to one call only).
//! * Question, context, request bytes and answer bytes are never logged or stored; Debug is
//!   redacted; the buffers this module owns are zeroed on drop (best effort, see NOTES.md).

use crate::answer::{zero_string, AnswerProvider, AnswerReply, AnswerState, AnswerText};
use crate::sidecar::zero_bytes;
use crate::stt::Transcript;
use crate::Millis;
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Provisional bounds (not in requirement text, see NOTES.md).
const MAX_HEAD_BYTES: usize = 8192;
const MAX_LINE_BYTES: usize = 16 * 1024;
const MAX_QUESTION_BYTES: usize = 2048;
const MAX_CONTEXT_BYTES: usize = 16 * 1024;
/// Caller-thread poll step and worker read timeout (real time, not a requirement).
const POLL: Duration = Duration::from_millis(10);
const WORKER_POLL: Duration = Duration::from_millis(20);

/// Configuration. No default: every number here is the caller's (see NOTES.md). Debug redacts
/// the system prompt.
#[derive(Clone)]
pub struct OllamaConfig {
    /// Must be 127.0.0.1 (any port); anything else is refused by `OllamaAnswer::new`.
    pub addr: SocketAddr,
    pub model: String,
    /// Caller-provided system prompt, for example "answer only from the context, else say unknown".
    pub system_prompt: String,
    pub num_ctx: u32,
    pub temperature: f32,
    pub num_predict: u32,
    /// Limit of the connect phase from the start of the call, injected clock, and the real-time
    /// limit of the connect call. A refused loopback connect takes about 2.04 s on Windows
    /// (measured), so a value below that reports a refusal as `Timeout`.
    pub connect_timeout_ms: Millis,
    /// From the end of the connect to the first response byte, injected clock.
    pub first_byte_timeout_ms: Millis,
    /// From the start of the call to the end of the answer, injected clock.
    pub total_timeout_ms: Millis,
}

impl fmt::Debug for OllamaConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OllamaConfig")
            .field("addr", &self.addr)
            .field("model", &self.model)
            .field("system_prompt_bytes", &self.system_prompt.len())
            .field("num_ctx", &self.num_ctx)
            .field("temperature", &self.temperature)
            .field("num_predict", &self.num_predict)
            .field("connect_timeout_ms", &self.connect_timeout_ms)
            .field("first_byte_timeout_ms", &self.first_byte_timeout_ms)
            .field("total_timeout_ms", &self.total_timeout_ms)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OllamaConfigError {
    /// A valid address that is not 127.0.0.1.
    NotLoopback,
    /// Not an IP literal with a port (a host name such as `localhost` is never accepted).
    BadAddress,
    EmptyModel,
    /// A zero timeout, `num_ctx` or `num_predict`, or a negative or non-finite temperature.
    BadOption,
}

fn check_loopback(addr: SocketAddr) -> Result<SocketAddr, OllamaConfigError> {
    match addr.ip() {
        IpAddr::V4(ip) if ip == Ipv4Addr::LOCALHOST => Ok(addr),
        _ => Err(OllamaConfigError::NotLoopback),
    }
}

/// Parse `"127.0.0.1:11434"`. Only IP literals parse; names are never resolved.
pub fn parse_loopback_addr(s: &str) -> Result<SocketAddr, OllamaConfigError> {
    let addr: SocketAddr = s.parse().map_err(|_| OllamaConfigError::BadAddress)?;
    check_loopback(addr)
}

/// Cancel handle, `Send + Sync + Clone`. `cancel` is one atomic increment: it never blocks,
/// never joins, and also fences every result of the call it supersedes.
#[derive(Clone, Debug)]
pub struct OllamaCancel(Arc<AtomicU64>);

impl OllamaCancel {
    pub fn cancel(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Buffer whose bytes are zeroed on drop.
struct ZBuf(Vec<u8>);

impl ZBuf {
    fn with_capacity(n: usize) -> Self {
        ZBuf(Vec::with_capacity(n))
    }
    fn wipe(&mut self) {
        zero_bytes(&mut self.0);
        self.0.clear();
    }
    /// Zero the first `n` bytes without shrinking (the read buffer is reused).
    fn wipe_to(&mut self, n: usize) {
        let n = n.min(self.0.len());
        zero_bytes(&mut self.0[..n]);
    }
}

impl Drop for ZBuf {
    fn drop(&mut self) {
        zero_bytes(&mut self.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fail {
    Refused,
    Timeout,
    Missing,
    Oversize,
    Protocol,
    Io,
    Cancelled,
    Other,
}

fn state_of(f: Fail) -> AnswerState {
    match f {
        Fail::Timeout => AnswerState::Timeout,
        Fail::Missing => AnswerState::MissingModel,
        // Refused, oversize, malformed, other HTTP errors and cancellation: the port has no
        // dedicated state for them (see NOTES.md).
        Fail::Refused
        | Fail::Oversize
        | Fail::Protocol
        | Fail::Io
        | Fail::Cancelled
        | Fail::Other => AnswerState::Unavailable,
    }
}

// ---------------------------------------------------------------- request

fn push_json_str(out: &mut Vec<u8>, s: &str) {
    for c in s.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 => {
                out.extend_from_slice(format!("\\u{:04x}", c as u32).as_bytes());
            }
            c => {
                let mut b = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
            }
        }
    }
}

/// The fixed request: head plus body. Zero it after sending.
fn build_request(cfg: &OllamaConfig, context: &str, question: &str) -> ZBuf {
    let mut body = ZBuf::with_capacity(
        cfg.system_prompt.len() * 2 + context.len() * 2 + question.len() * 2 + 512,
    );
    let b = &mut body.0;
    b.extend_from_slice(b"{\"model\":\"");
    push_json_str(b, &cfg.model);
    b.extend_from_slice(
        format!(
            "\",\"stream\":true,\"think\":false,\"options\":{{\"num_ctx\":{},\"temperature\":{},\"num_predict\":{}}},\"messages\":[{{\"role\":\"system\",\"content\":\"",
            cfg.num_ctx, cfg.temperature, cfg.num_predict
        )
        .as_bytes(),
    );
    push_json_str(b, &cfg.system_prompt);
    b.extend_from_slice(b"\"},{\"role\":\"user\",\"content\":\"CONTEXT:\\n");
    push_json_str(b, context);
    b.extend_from_slice(b"\\n\\nQUESTION:\\n");
    push_json_str(b, question);
    b.extend_from_slice(b"\"}]}");
    let head = format!(
        "POST /api/chat HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        cfg.addr,
        body.0.len()
    );
    let mut req = ZBuf::with_capacity(head.len() + body.0.len());
    req.0.extend_from_slice(head.as_bytes());
    req.0.extend_from_slice(&body.0);
    req
}

// ---------------------------------------------------------------- JSON line scanner

/// Result of scanning one NDJSON line.
#[derive(Default)]
struct LineInfo {
    done: bool,
    error: Option<Fail>,
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

type J<T> = Result<T, ()>;

impl Scan<'_> {
    fn ws(&mut self) {
        while matches!(self.b.get(self.i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> J<()> {
        self.ws();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(())
        }
    }
    fn hex4(&mut self) -> J<u32> {
        let h = self.b.get(self.i..self.i + 4).ok_or(())?;
        let mut v = 0u32;
        for &c in h {
            v = v * 16 + (c as char).to_digit(16).ok_or(())?;
        }
        self.i += 4;
        Ok(v)
    }
    /// Read a string (opening quote at the cursor); append its decoded bytes to `out` if given.
    fn string(&mut self, mut out: Option<&mut Vec<u8>>) -> J<()> {
        self.eat(b'"')?;
        loop {
            let c = self.peek().ok_or(())?;
            self.i += 1;
            match c {
                b'"' => return Ok(()),
                b'\\' => {
                    let e = self.peek().ok_or(())?;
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
                                    return Err(());
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(());
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else if (0xDC00..0xE000).contains(&hi) {
                                return Err(());
                            } else {
                                hi
                            };
                            char::from_u32(cp).ok_or(())?
                        }
                        _ => return Err(()),
                    };
                    if let Some(o) = out.as_deref_mut() {
                        let mut tmp = [0u8; 4];
                        o.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                        zero_bytes(&mut tmp);
                    }
                }
                c if c < 0x20 => return Err(()),
                c => {
                    if let Some(o) = out.as_deref_mut() {
                        o.push(c);
                    }
                }
            }
        }
    }
    fn literal(&mut self, w: &[u8]) -> J<()> {
        if self.b.get(self.i..self.i + w.len()) == Some(w) {
            self.i += w.len();
            Ok(())
        } else {
            Err(())
        }
    }
    fn skip_value(&mut self, depth: u32) -> J<()> {
        if depth > 16 {
            return Err(());
        }
        self.ws();
        match self.peek().ok_or(())? {
            b'"' => self.string(None),
            b'{' => {
                self.i += 1;
                self.ws();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                    return Ok(());
                }
                loop {
                    self.ws();
                    self.string(None)?;
                    self.eat(b':')?;
                    self.skip_value(depth + 1)?;
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(());
                        }
                        _ => return Err(()),
                    }
                }
            }
            b'[' => {
                self.i += 1;
                self.ws();
                if self.peek() == Some(b']') {
                    self.i += 1;
                    return Ok(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(());
                        }
                        _ => return Err(()),
                    }
                }
            }
            b't' => self.literal(b"true"),
            b'f' => self.literal(b"false"),
            b'n' => self.literal(b"null"),
            b'-' | b'0'..=b'9' => {
                while matches!(
                    self.peek(),
                    Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                ) {
                    self.i += 1;
                }
                Ok(())
            }
            _ => Err(()),
        }
    }
    fn key(&mut self, k: &mut Vec<u8>) -> J<()> {
        k.clear();
        self.ws();
        self.string(Some(k))?;
        // Keys of interest are short; an overlong key is merely not one of them.
        k.truncate(64);
        self.eat(b':')
    }
    fn message(&mut self, content: &mut Vec<u8>) -> J<()> {
        self.eat(b'{')?;
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(());
        }
        let mut k = Vec::new();
        loop {
            self.key(&mut k)?;
            self.ws();
            if k == b"content" && self.peek() == Some(b'"') {
                self.string(Some(content))?;
            } else {
                self.skip_value(2)?;
            }
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(());
                }
                _ => return Err(()),
            }
        }
    }
}

/// Scan one line: append `message.content` to `content`, report `done` and `error`.
fn scan_line(line: &[u8], content: &mut Vec<u8>) -> J<LineInfo> {
    let mut s = Scan { b: line, i: 0 };
    let mut info = LineInfo::default();
    s.eat(b'{')?;
    s.ws();
    if s.peek() == Some(b'}') {
        s.i += 1;
    } else {
        let mut k = Vec::new();
        loop {
            s.key(&mut k)?;
            s.ws();
            match (k.as_slice(), s.peek()) {
                (b"message", Some(b'{')) => s.message(content)?,
                (b"done", Some(b't')) => {
                    s.literal(b"true")?;
                    info.done = true;
                }
                (b"done", Some(b'f')) => s.literal(b"false")?,
                (b"error", Some(b'"')) => {
                    let mut e = ZBuf::with_capacity(256);
                    s.string(Some(&mut e.0))?;
                    let missing = e.0.windows(9).any(|w| w.eq_ignore_ascii_case(b"not found"));
                    info.error = Some(if missing { Fail::Missing } else { Fail::Other });
                }
                _ => s.skip_value(1)?,
            }
            s.ws();
            match s.peek() {
                Some(b',') => s.i += 1,
                Some(b'}') => {
                    s.i += 1;
                    break;
                }
                _ => return Err(()),
            }
        }
    }
    s.ws();
    if s.i == line.len() {
        Ok(info)
    } else {
        Err(())
    }
}

// ---------------------------------------------------------------- HTTP body decoding

enum Chunk {
    /// Reading the hex size; `ext` once a `;` extension started.
    Size {
        size: usize,
        digits: u8,
        ext: bool,
    },
    Data(usize),
    /// After the data: expects CR then LF.
    DataEnd {
        seen_cr: bool,
    },
    /// After the zero chunk: lines until an empty one; `len` counts non-CR bytes of this line.
    Trailer {
        len: usize,
    },
}

enum Mode {
    Fixed(usize),
    Chunked(Chunk),
    ToEof,
}

struct Body {
    mode: Mode,
    line: ZBuf,
    content: ZBuf,
    max_response: usize,
    max_answer: usize,
    ended: bool,
    done: bool,
    error: Option<Fail>,
}

impl Body {
    fn new(mode: Mode, max_response: usize, max_answer: usize) -> Self {
        let ended = matches!(mode, Mode::Fixed(0));
        Body {
            mode,
            line: ZBuf::with_capacity(MAX_LINE_BYTES + 1),
            content: ZBuf::with_capacity(max_answer + 8),
            max_response,
            max_answer,
            ended,
            done: false,
            error: None,
        }
    }

    fn finished(&self) -> bool {
        self.ended || self.done || self.error.is_some()
    }

    fn body_bytes(&mut self, data: &[u8]) -> Result<(), Fail> {
        for &b in data {
            if self.finished() {
                return Ok(());
            }
            if b == b'\n' {
                let mut line = std::mem::replace(&mut self.line, ZBuf::with_capacity(0));
                let r = self.line_done(&line.0);
                line.wipe();
                self.line = line;
                r?;
            } else {
                if self.line.0.len() >= MAX_LINE_BYTES {
                    return Err(Fail::Oversize);
                }
                self.line.0.push(b);
            }
        }
        Ok(())
    }

    fn line_done(&mut self, line: &[u8]) -> Result<(), Fail> {
        if line.iter().all(|c| c.is_ascii_whitespace()) {
            return Ok(());
        }
        let info = scan_line(line, &mut self.content.0).map_err(|_| Fail::Protocol)?;
        if self.content.0.len() > self.max_answer {
            return Err(Fail::Oversize);
        }
        if info.error.is_some() {
            self.error = info.error;
        }
        if info.done {
            self.done = true;
        }
        Ok(())
    }

    fn feed(&mut self, data: &[u8]) -> Result<(), Fail> {
        let mut i = 0;
        while i < data.len() && !self.finished() {
            match &mut self.mode {
                Mode::ToEof => {
                    self.body_bytes(&data[i..])?;
                    i = data.len();
                }
                Mode::Fixed(rem) => {
                    let n = (*rem).min(data.len() - i);
                    *rem -= n;
                    let left = *rem;
                    let (a, b) = (i, i + n);
                    i = b;
                    self.body_bytes(&data[a..b])?;
                    if left == 0 {
                        self.ended = true;
                    }
                }
                Mode::Chunked(Chunk::Data(rem)) => {
                    let n = (*rem).min(data.len() - i);
                    *rem -= n;
                    let left = *rem;
                    let (a, b) = (i, i + n);
                    i = b;
                    if left == 0 {
                        self.mode = Mode::Chunked(Chunk::DataEnd { seen_cr: false });
                    }
                    self.body_bytes(&data[a..b])?;
                }
                Mode::Chunked(st) => {
                    let c = data[i];
                    i += 1;
                    match st {
                        Chunk::Size { size, digits, ext } => match c {
                            b'\r' => {}
                            b'\n' => {
                                if *digits == 0 {
                                    return Err(Fail::Protocol);
                                }
                                let size = *size;
                                self.mode = Mode::Chunked(if size == 0 {
                                    Chunk::Trailer { len: 0 }
                                } else {
                                    Chunk::Data(size)
                                });
                            }
                            b';' => *ext = true,
                            _ if *ext => {}
                            c => {
                                let d = (c as char).to_digit(16).ok_or(Fail::Protocol)? as usize;
                                *digits = digits.saturating_add(1);
                                *size = size.saturating_mul(16).saturating_add(d);
                                if *size > self.max_response {
                                    return Err(Fail::Oversize);
                                }
                            }
                        },
                        Chunk::DataEnd { seen_cr } => match (c, *seen_cr) {
                            (b'\r', false) => *seen_cr = true,
                            (b'\n', _) => {
                                self.mode = Mode::Chunked(Chunk::Size {
                                    size: 0,
                                    digits: 0,
                                    ext: false,
                                })
                            }
                            _ => return Err(Fail::Protocol),
                        },
                        Chunk::Trailer { len } => match c {
                            b'\r' => {}
                            b'\n' => {
                                if *len == 0 {
                                    self.ended = true;
                                } else {
                                    *len = 0;
                                }
                            }
                            _ => *len += 1,
                        },
                        Chunk::Data(_) => return Err(Fail::Protocol),
                    }
                }
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- worker

struct Ctl {
    gen: Arc<AtomicU64>,
    mine: u64,
    stop: AtomicBool,
    sock: Mutex<Option<TcpStream>>,
}

impl Ctl {
    fn stale(&self) -> bool {
        self.stop.load(Ordering::SeqCst) || self.gen.load(Ordering::SeqCst) != self.mine
    }
    /// Stop the worker: flag it and shut the socket down. Never joins, never waits on I/O.
    fn kill(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(g) = self.sock.lock() {
            if let Some(s) = g.as_ref() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }
}

enum Msg {
    Connected,
    FirstByte,
    Done(Result<ZBuf, Fail>),
}

struct WorkerCfg {
    addr: SocketAddr,
    connect: Duration,
    total: Duration,
    max_response: usize,
    max_answer: usize,
}

fn find_head_end(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

/// (status, content-length, chunked) from a response head.
fn parse_head(head: &[u8]) -> Result<(u16, Option<usize>, bool), Fail> {
    let text = std::str::from_utf8(head).map_err(|_| Fail::Protocol)?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next().ok_or(Fail::Protocol)?;
    let mut parts = status_line.split(' ');
    if !parts.next().is_some_and(|v| v.starts_with("HTTP/1.")) {
        return Err(Fail::Protocol);
    }
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or(Fail::Protocol)?;
    let (mut len, mut chunked) = (None, false);
    for l in lines {
        let Some((name, value)) = l.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if name == "content-length" {
            len = Some(value.parse::<usize>().map_err(|_| Fail::Protocol)?);
        } else if name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked") {
            chunked = true;
        }
    }
    Ok((status, len, chunked))
}

fn run_exchange(cfg: &WorkerCfg, req: ZBuf, ctl: &Ctl, tx: &Sender<Msg>) -> Result<ZBuf, Fail> {
    let mut s = TcpStream::connect_timeout(&cfg.addr, cfg.connect).map_err(|e| match e.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => Fail::Timeout,
        _ => Fail::Refused,
    })?;
    let _ = s.set_nodelay(true); // Best effort: this only affects latency, not bounded I/O.
    {
        let clone = s.try_clone().map_err(|_| Fail::Io)?;
        let mut g = ctl.sock.lock().map_err(|_| Fail::Io)?;
        *g = Some(clone);
    }
    if ctl.stale() {
        let _ = s.shutdown(Shutdown::Both);
        return Err(Fail::Cancelled);
    }
    let _ = tx.send(Msg::Connected);
    s.set_write_timeout(Some(cfg.total)).map_err(|_| Fail::Io)?;
    s.set_read_timeout(Some(WORKER_POLL))
        .map_err(|_| Fail::Io)?;
    s.write_all(&req.0).map_err(|_| Fail::Io)?;
    drop(req);

    let mut buf = ZBuf(vec![0u8; 4096]);
    let mut head = ZBuf::with_capacity(MAX_HEAD_BYTES + 4096);
    let mut body: Option<Body> = None;
    let (mut total, mut first) = (0usize, true);
    loop {
        if ctl.stale() {
            return Err(Fail::Cancelled);
        }
        let n = match s.read(&mut buf.0) {
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(_) => {
                return Err(if ctl.stale() {
                    Fail::Cancelled
                } else {
                    Fail::Io
                })
            }
        };
        if n == 0 {
            // EOF before a done line: truncated (a done line returns below).
            return Err(body.and_then(|b| b.error).unwrap_or(Fail::Protocol));
        }
        if first {
            first = false;
            let _ = tx.send(Msg::FirstByte);
        }
        total += n;
        if total > cfg.max_response {
            return Err(Fail::Oversize);
        }
        if body.is_none() {
            head.0.extend_from_slice(&buf.0[..n]);
            let Some(end) = find_head_end(&head.0) else {
                if head.0.len() > MAX_HEAD_BYTES {
                    return Err(Fail::Protocol);
                }
                buf.wipe_to(n);
                continue;
            };
            let (status, len, chunked) = parse_head(&head.0[..end])?;
            if status == 404 {
                return Err(Fail::Missing);
            }
            if status != 200 {
                return Err(Fail::Other);
            }
            let mode = if chunked {
                Mode::Chunked(Chunk::Size {
                    size: 0,
                    digits: 0,
                    ext: false,
                })
            } else if let Some(l) = len {
                if l > cfg.max_response {
                    return Err(Fail::Oversize);
                }
                Mode::Fixed(l)
            } else {
                Mode::ToEof
            };
            let mut b = Body::new(mode, cfg.max_response, cfg.max_answer);
            b.feed(&head.0[end..])?;
            body = Some(b);
            head.wipe();
        } else if let Some(b) = body.as_mut() {
            b.feed(&buf.0[..n])?;
        }
        buf.wipe_to(n);
        if let Some(b) = body.as_mut() {
            if let Some(e) = b.error {
                return Err(e);
            }
            if b.done {
                return Ok(std::mem::replace(&mut b.content, ZBuf::with_capacity(0)));
            }
            if b.ended {
                return Err(Fail::Protocol);
            }
        }
    }
}

// ---------------------------------------------------------------- provider

/// `AnswerProvider` for a local Ollama at 127.0.0.1. One call at a time.
pub struct OllamaAnswer {
    config: OllamaConfig,
    max_response: usize,
    max_answer: usize,
    context: Box<dyn FnMut() -> Option<String> + Send>,
    clock: Box<dyn FnMut() -> Millis + Send>,
    gen: Arc<AtomicU64>,
}

impl fmt::Debug for OllamaAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OllamaAnswer")
            .field("config", &self.config)
            .field("max_response_bytes", &self.max_response)
            .finish()
    }
}

impl OllamaAnswer {
    /// `context` returns the closed context JSON for this turn (None: no context, nothing is
    /// sent, the call reports unavailable). `clock` is monotonic milliseconds.
    pub fn new(
        config: OllamaConfig,
        context: Box<dyn FnMut() -> Option<String> + Send>,
        clock: Box<dyn FnMut() -> Millis + Send>,
    ) -> Result<Self, OllamaConfigError> {
        check_loopback(config.addr)?;
        if config.model.is_empty() {
            return Err(OllamaConfigError::EmptyModel);
        }
        if config.num_ctx == 0
            || config.num_predict == 0
            || !config.temperature.is_finite()
            || config.temperature < 0.0
            || config.connect_timeout_ms == 0
            || config.first_byte_timeout_ms == 0
            || config.total_timeout_ms == 0
        {
            return Err(OllamaConfigError::BadOption);
        }
        // Provisional bounds derived from num_predict (see NOTES.md).
        let max_response = 16 * 1024 + 512 * config.num_predict as usize;
        let max_answer = 1024 + 64 * config.num_predict as usize;
        Ok(Self {
            config,
            max_response,
            max_answer,
            context,
            clock,
            gen: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn cancel_handle(&self) -> OllamaCancel {
        OllamaCancel(self.gen.clone())
    }

    fn exchange(&mut self, question: &str, abort: &dyn Fn() -> bool) -> Result<ZBuf, Fail> {
        let Some(context) = (self.context)() else {
            return Err(Fail::Other);
        };
        let req = if context.len() <= MAX_CONTEXT_BYTES && question.len() <= MAX_QUESTION_BYTES {
            Some(build_request(&self.config, &context, question))
        } else {
            None
        };
        zero_string(context);
        let Some(req) = req else {
            return Err(Fail::Oversize);
        };
        // A new call supersedes any earlier call and any earlier cancel.
        let mine = self.gen.fetch_add(1, Ordering::SeqCst) + 1;
        let ctl = Arc::new(Ctl {
            gen: self.gen.clone(),
            mine,
            stop: AtomicBool::new(false),
            sock: Mutex::new(None),
        });
        let (tx, rx) = channel::<Msg>();
        let wcfg = WorkerCfg {
            addr: self.config.addr,
            connect: Duration::from_millis(self.config.connect_timeout_ms),
            total: Duration::from_millis(self.config.total_timeout_ms),
            max_response: self.max_response,
            max_answer: self.max_answer,
        };
        let wctl = ctl.clone();
        // Detached on purpose: cancel and timeout never join it.
        std::thread::spawn(move || {
            let r = run_exchange(&wcfg, req, &wctl, &tx);
            // Generation fence: a result of a superseded call is never sent.
            if !wctl.stale() {
                let _ = tx.send(Msg::Done(r));
            }
        });
        let start = (self.clock)();
        let (mut connected_at, mut got_first) = (None::<Millis>, false);
        loop {
            if abort() || ctl.stale() {
                ctl.kill();
                return Err(Fail::Cancelled);
            }
            match rx.recv_timeout(POLL) {
                Ok(Msg::Connected) => connected_at = Some((self.clock)()),
                Ok(Msg::FirstByte) => got_first = true,
                Ok(Msg::Done(r)) => {
                    // The sender checked the fence; check it again on this side.
                    let stale = ctl.stale();
                    ctl.kill();
                    return if stale { Err(Fail::Cancelled) } else { r };
                }
                Err(RecvTimeoutError::Disconnected) => {
                    ctl.kill();
                    return Err(Fail::Cancelled);
                }
                Err(RecvTimeoutError::Timeout) => {
                    let now = (self.clock)();
                    let el = now.saturating_sub(start);
                    // Connect, first byte (counted from the connect) and total are separate limits.
                    let late_connect =
                        connected_at.is_none() && el >= self.config.connect_timeout_ms;
                    let late_first = !got_first
                        && connected_at.is_some_and(|c| {
                            now.saturating_sub(c) >= self.config.first_byte_timeout_ms
                        });
                    if late_connect || late_first || el >= self.config.total_timeout_ms {
                        ctl.kill();
                        return Err(Fail::Timeout);
                    }
                }
            }
        }
    }
}

/// "th" if the question holds a Thai character, else "en" (provisional, see NOTES.md).
fn language_of(question: &str) -> &'static str {
    if question
        .chars()
        .any(|c| ('\u{0e00}'..='\u{0e7f}').contains(&c))
    {
        "th"
    } else {
        "en"
    }
}

impl AnswerProvider for OllamaAnswer {
    /// A cancelled, refused, oversize, truncated, empty or malformed call is `Unavailable` (the
    /// port has no cancelled state; the pipeline drops a superseded result). Connect, first-byte
    /// and total timeouts are `Timeout`; HTTP 404 or an error naming a missing model is
    /// `MissingModel`. The whole text is one clause (the clause split is unspecified).
    fn answer(&mut self, question: &Transcript, abort: &dyn Fn() -> bool) -> AnswerReply {
        let q = question.text();
        let lang = language_of(q);
        match self.exchange(q, abort) {
            Ok(mut content) => {
                let bytes = std::mem::take(&mut content.0);
                match String::from_utf8(bytes) {
                    Ok(text) => {
                        let clause = text.trim().to_string();
                        zero_string(text);
                        if clause.is_empty() {
                            zero_string(clause);
                            return AnswerReply::State(AnswerState::Unavailable);
                        }
                        AnswerReply::Answer(AnswerText::new(lang.to_string(), vec![clause]))
                    }
                    Err(e) => {
                        let mut b = e.into_bytes();
                        zero_bytes(&mut b);
                        AnswerReply::State(AnswerState::Unavailable)
                    }
                }
            }
            Err(f) => AnswerReply::State(state_of(f)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{run_exchange, Ctl, Fail, WorkerCfg, ZBuf};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[test]
    fn zero_total_timeout_returns_io_error() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let cfg = WorkerCfg {
            addr: listener.local_addr().unwrap(),
            connect: Duration::from_secs(1),
            total: Duration::ZERO,
            max_response: 1024,
            max_answer: 1024,
        };
        let ctl = Ctl {
            gen: Arc::new(AtomicU64::new(1)),
            mine: 1,
            stop: AtomicBool::new(false),
            sock: Mutex::new(None),
        };
        let (tx, _rx) = channel();

        assert!(matches!(
            run_exchange(&cfg, ZBuf(Vec::new()), &ctl, &tx),
            Err(Fail::Io)
        ));
    }
}
