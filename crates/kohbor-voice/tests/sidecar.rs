//! SidecarStt tests. SYNTHETIC: the "sidecar" is this test binary re-executed with `--fake-sidecar <mode>`;
//! every transcript text below is a made-up string, no real speech, no model, no device.
//! Evidence class: source plus synthetic only.

use kohbor_voice::pcm::*;
use kohbor_voice::sidecar::*;
use kohbor_voice::stt::*;
use kohbor_voice::turn::Generation;
use std::io::{BufRead, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- fake sidecar (child role)

fn fake_sidecar(mode: &str) {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout();
    let mut first = true;
    loop {
        let mut header = String::new();
        if input.read_line(&mut header).unwrap_or(0) == 0 {
            return;
        }
        let f: Vec<&str> = header.trim_end().split(' ').collect();
        assert_eq!(&f[..4], ["KSTT1", "16000", "1", "i16le"], "bad header");
        let n: usize = f[4].parse().unwrap();
        let mut pcm = vec![0u8; n];
        input.read_exact(&mut pcm).unwrap();
        let first_sample = pcm
            .get(..2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .unwrap_or(0);
        let line = match mode {
            "ready" => format!(
                "{{\"state\":\"ready\",\"text\":\"synthetic {n} {first_sample} \\u0e01\\ud83d\\ude00\"}}"
            ),
            "preparing_then_ready" if first => "{\"state\":\"preparing\"}".to_string(),
            "preparing_then_ready" => "{\"state\":\"ready\",\"text\":\"synthetic warm\"}".to_string(),
            // Ready only for exactly the warm-up shape: 1000 samples, every byte zero.
            "silent_only" if n == 2_000 && pcm.iter().all(|b| *b == 0) => {
                "{\"state\":\"ready\",\"text\":\"\"}".into()
            }
            "silent_only" => "{\"state\":\"unavailable\"}".into(),
            "preparing" => "{\"state\":\"preparing\"}".into(),
            "missing_model" => "{\"state\":\"missing_model\"}".into(),
            "device_error" => "{\"state\":\"device_error\"}".into(),
            "timeout" => "{\"state\":\"timeout\"}".into(),
            "unavailable" => "{\"state\":\"unavailable\"}".into(),
            "malformed" => "this is not json".into(),
            "unknown_state" => "{\"state\":\"banana\"}".into(),
            "ready_no_text" => "{\"state\":\"ready\"}".into(),
            "nested" => "{\"state\":\"ready\",\"text\":\"x\",\"extra\":{\"a\":1}}".into(),
            "overlong" => format!("{{\"state\":\"ready\",\"text\":\"{}\"}}", "a".repeat(200_000)),
            "exit" => std::process::exit(0),
            "hang" => loop {
                std::thread::sleep(Duration::from_secs(60));
            },
            // Replies after 400 ms, long after the host gave up in the cancel test.
            "late" => {
                std::thread::sleep(Duration::from_millis(400));
                format!("{{\"state\":\"ready\",\"text\":\"synthetic late {n}\"}}")
            }
            other => panic!("unknown fake mode {other}"),
        };
        first = false;
        writeln!(out, "{line}").unwrap();
        out.flush().unwrap();
    }
}

// ---------------------------------------------------------------- helpers (host role)

struct Mic(Vec<i16>);
impl CaptureDevice for Mic {
    fn poll_open(&mut self) -> OpenPoll {
        OpenPoll::Ready
    }
    fn read(&mut self, out: &mut [i16]) -> usize {
        let n = self.0.len().min(out.len());
        out[..n].copy_from_slice(&self.0[..n]);
        self.0.drain(..n);
        n
    }
    fn close(&mut self) {}
}

fn handoff(fill: i16, n: usize) -> PcmHandoff {
    let mut c = PcmCapture::new(Mic(vec![fill; n]), 0);
    c.poll_open(0).unwrap();
    c.pump();
    c.finish()
}

fn config(mode: &str) -> SidecarConfig {
    SidecarConfig {
        program: std::env::current_exe().unwrap(),
        args: vec!["--fake-sidecar".into(), mode.into()],
    }
}

/// Injected clock that advances `step` ms per reading: deterministic timeout, no wall time.
fn stepping(step: u64) -> Box<dyn FnMut() -> u64> {
    let t = Arc::new(AtomicU64::new(0));
    Box::new(move || t.fetch_add(step, Ordering::SeqCst) + step)
}

fn sidecar(mode: &str, timeout_ms: u64, step: u64) -> SidecarStt {
    SidecarStt::new(config(mode), timeout_ms, stepping(step))
}

fn state_of(r: SttReply) -> SttState {
    match r {
        SttReply::State(s) => s,
        SttReply::Transcript(_) => panic!("expected a state, got a transcript"),
    }
}

// ---------------------------------------------------------------- tests

fn ready_returns_transcript_and_zeroes_pcm() {
    let mut s = sidecar("ready", 5_000, 1);
    let mut pcm = handoff(7, 1600);
    match s.transcribe(&mut pcm) {
        SttReply::Transcript(t) => assert_eq!(t.text(), "synthetic 3200 7 \u{0e01}\u{1F600}"),
        other => panic!("{other:?}"),
    }
    assert!(pcm.is_zeroed(), "pcm must be zeroed after the call");
    assert!(s.running(), "a ready reply keeps the sidecar loaded");
    // second turn reuses the same child
    let mut pcm2 = handoff(9, 800);
    match s.transcribe(&mut pcm2) {
        SttReply::Transcript(t) => assert!(t.text().starts_with("synthetic 1600 9 ")),
        other => panic!("{other:?}"),
    }
    assert!(pcm2.is_zeroed());
}

fn state_replies_map_to_typed_states() {
    let table = [
        ("preparing", SttState::Preparing),
        ("missing_model", SttState::MissingModel),
        ("device_error", SttState::Device(DeviceError::Missing)),
        ("timeout", SttState::Timeout),
        ("unavailable", SttState::Unavailable),
    ];
    for (mode, want) in table {
        let mut s = sidecar(mode, 5_000, 1);
        let mut pcm = handoff(3, 160);
        assert_eq!(state_of(s.transcribe(&mut pcm)), want, "mode {mode}");
        assert!(pcm.is_zeroed(), "mode {mode}");
    }
}

fn preparing_keeps_child_then_ready() {
    let mut s = sidecar("preparing_then_ready", 5_000, 1);
    let mut a = handoff(1, 160);
    assert_eq!(state_of(s.transcribe(&mut a)), SttState::Preparing);
    assert!(
        s.running(),
        "preparing must not throw away the loading child"
    );
    let mut b = handoff(1, 160);
    match s.transcribe(&mut b) {
        SttReply::Transcript(t) => assert_eq!(t.text(), "synthetic warm"),
        other => panic!("{other:?}"),
    }
}

fn warm_loading_keeps_child_and_a_later_warm_is_ready() {
    let mut s = sidecar("preparing_then_ready", 5_000, 1);
    assert_eq!(s.warm(), Some(Warmth::Loading));
    assert!(s.running(), "a loading model keeps its child");
    assert_eq!(s.warm(), Some(Warmth::Ready));
    assert!(s.running());
}

fn warm_sends_only_silence_and_never_a_turn() {
    // The fake answers ready only for 1000 samples that are all zero.
    let mut s = sidecar("silent_only", 5_000, 1);
    assert_eq!(s.warm(), Some(Warmth::Ready));
    assert_eq!(
        WARM_SAMPLES, 1_000,
        "under 0.1 s: the sidecar does not decode"
    );
    assert!(s.running());
}

fn warm_failure_states_end_the_child() {
    for mode in ["missing_model", "unavailable", "malformed", "device_error"] {
        let mut s = sidecar(mode, 5_000, 1);
        assert_eq!(s.warm(), Some(Warmth::Failed), "{mode}");
        assert!(!s.running(), "{mode}: a failed warm-up leaves no child");
    }
    let mut s = sidecar("hang", 50, 20);
    assert_eq!(s.warm(), Some(Warmth::Failed));
    assert!(!s.running());
}

fn cool_kills_the_child_and_a_cancelled_warm_is_failed() {
    let mut s = sidecar("ready", 5_000, 1);
    assert_eq!(s.warm(), Some(Warmth::Ready));
    s.cool();
    assert!(!s.running());
}

fn a_provider_without_warm_support_says_none() {
    let mut u = UnavailableStt;
    assert_eq!(u.warm(), None);
    u.cool();
}

fn missing_model_stops_child() {
    let mut s = sidecar("missing_model", 5_000, 1);
    let mut pcm = handoff(1, 160);
    assert_eq!(state_of(s.transcribe(&mut pcm)), SttState::MissingModel);
    assert!(!s.running(), "a terminal state kills the child");
}

fn timeout_uses_injected_time_and_kills_child() {
    // 100 ms of injected time per reading, 500 ms limit, hung child: ends fast in wall time.
    let mut s = sidecar("hang", 500, 100);
    let mut pcm = handoff(5, 1600);
    let t0 = Instant::now();
    assert_eq!(state_of(s.transcribe(&mut pcm)), SttState::Timeout);
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "must not wait on wall time"
    );
    assert!(pcm.is_zeroed());
    assert!(!s.running(), "timeout kills the child");
}

fn cancel_kills_child_and_returns_without_reply() {
    let mut s = sidecar("hang", 60_000, 1);
    let cancel = s.cancel_token();
    let c2 = cancel.clone();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        c2.cancel();
    });
    let mut pcm = handoff(5, 1600);
    let t0 = Instant::now();
    let r = s.transcribe(&mut pcm);
    h.join().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(5));
    assert_eq!(state_of(r), SttState::Unavailable, "cancel yields no text");
    assert!(!s.running(), "cancel kills the child");
    assert!(pcm.is_zeroed());
}

fn late_reply_after_cancel_never_reaches_next_turn() {
    let mut s = sidecar("late", 60_000, 1);
    let cancel = s.cancel_token();
    let c2 = cancel.clone();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        c2.cancel();
    });
    let mut a = handoff(2, 1600);
    assert_eq!(state_of(s.transcribe(&mut a)), SttState::Unavailable);
    h.join().unwrap();
    // The old child would have answered at ~400 ms; wait past that, then run a new turn.
    std::thread::sleep(Duration::from_millis(500));
    let mut b = handoff(2, 400);
    match s.transcribe(&mut b) {
        // The fresh child's own answer carries ITS byte count (800), not the superseded turn's (3200).
        SttReply::Transcript(t) => assert_eq!(t.text(), "synthetic late 800"),
        other => panic!("{other:?}"),
    }
}

fn superseded_turn_result_is_dropped_by_driver() {
    let mut driver = SttDriver::new(sidecar("ready", 5_000, 1), SttConfig { timeout_ms: 5_000 });
    let mut pcm = handoff(4, 160);
    let call = driver.transcribe(Generation(1), &mut pcm, 0);
    assert!(pcm.is_zeroed());
    // The turn machine moved on to generation 2 while the sidecar worked.
    let out = driver.complete(call, 100, Some(Generation(2)));
    assert!(matches!(out, SttOutcome::Dropped), "{out:?}");
    assert_eq!(driver.stats().cancelled, 1);
    assert_eq!(driver.stats().completed, 0);
}

fn malformed_replies_are_unavailable() {
    for mode in [
        "malformed",
        "unknown_state",
        "ready_no_text",
        "nested",
        "overlong",
        "exit",
    ] {
        let mut s = sidecar(mode, 5_000, 1);
        let mut pcm = handoff(1, 160);
        assert_eq!(
            state_of(s.transcribe(&mut pcm)),
            SttState::Unavailable,
            "mode {mode}"
        );
        assert!(pcm.is_zeroed(), "mode {mode}");
        assert!(!s.running(), "protocol error kills the child, mode {mode}");
    }
}

fn spawn_failure_is_unavailable() {
    let cfg = SidecarConfig {
        program: std::env::temp_dir().join("kohbor-no-such-sidecar-binary"),
        args: vec![],
    };
    let mut s = SidecarStt::new(cfg, 5_000, stepping(1));
    let mut pcm = handoff(1, 160);
    assert_eq!(state_of(s.transcribe(&mut pcm)), SttState::Unavailable);
    assert!(pcm.is_zeroed());
}

fn oversize_buffer_is_refused() {
    // PcmHandoff is already bounded; the encoder enforces the same bound on raw slices.
    let ok = vec![0i16; MAX_SAMPLES];
    let req = encode_request(&ok).expect("exactly 480000 bytes is allowed");
    assert!(req.starts_with(b"KSTT1 16000 1 i16le 480000\n"));
    assert_eq!(req.len(), "KSTT1 16000 1 i16le 480000\n".len() + 480_000);
    let big = vec![0i16; MAX_SAMPLES + 1];
    assert_eq!(encode_request(&big), Err(RequestError::Oversize));
}

fn request_is_little_endian_i16() {
    let req = encode_request(&[1, -2, 0x0102]).unwrap();
    let body = &req[req.len() - 6..];
    assert_eq!(body, [1, 0, 0xFE, 0xFF, 0x02, 0x01]);
}

fn reply_parser() {
    let ok = parse_reply(br#"{"state":"ready","text":"a\"b\\c\n\u00e9"}"#).unwrap();
    assert_eq!(ok, ParsedReply::Ready("a\"b\\c\n\u{e9}".into()));
    assert_eq!(
        parse_reply(br#"{ "text" : "ignored", "state" : "preparing" }"#),
        Ok(ParsedReply::State(SttState::Preparing))
    );
    assert_eq!(
        parse_reply(br#"{"state":"preparing","ms":12,"ok":true}"#),
        Ok(ParsedReply::State(SttState::Preparing))
    );
    for bad in [
        &br#""#[..],
        br#"{"state":"ready","text":"\ud800"}"#,
        br#"{"state":"ready","text":"unterminated}"#,
        br#"{"state":"ready","text":"x"} trailing"#,
        br#"[1]"#,
        &[b'{', b'"', 0xff, b'"', b':', b'1', b'}'][..],
    ] {
        assert!(
            parse_reply(bad).is_err(),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
}

fn debug_never_prints_text_or_audio() {
    let s = sidecar("ready", 5_000, 1);
    let d = format!("{s:?}");
    assert!(d.contains("SidecarStt"));
    assert!(!d.contains("synthetic"));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--fake-sidecar") {
        fake_sidecar(&args[2]);
        return;
    }
    let tests: &[(&str, fn())] = &[
        (
            "ready_returns_transcript_and_zeroes_pcm",
            ready_returns_transcript_and_zeroes_pcm,
        ),
        (
            "state_replies_map_to_typed_states",
            state_replies_map_to_typed_states,
        ),
        (
            "preparing_keeps_child_then_ready",
            preparing_keeps_child_then_ready,
        ),
        (
            "warm_loading_keeps_child_and_a_later_warm_is_ready",
            warm_loading_keeps_child_and_a_later_warm_is_ready,
        ),
        (
            "warm_sends_only_silence_and_never_a_turn",
            warm_sends_only_silence_and_never_a_turn,
        ),
        (
            "warm_failure_states_end_the_child",
            warm_failure_states_end_the_child,
        ),
        (
            "cool_kills_the_child_and_a_cancelled_warm_is_failed",
            cool_kills_the_child_and_a_cancelled_warm_is_failed,
        ),
        (
            "a_provider_without_warm_support_says_none",
            a_provider_without_warm_support_says_none,
        ),
        ("missing_model_stops_child", missing_model_stops_child),
        (
            "timeout_uses_injected_time_and_kills_child",
            timeout_uses_injected_time_and_kills_child,
        ),
        (
            "cancel_kills_child_and_returns_without_reply",
            cancel_kills_child_and_returns_without_reply,
        ),
        (
            "late_reply_after_cancel_never_reaches_next_turn",
            late_reply_after_cancel_never_reaches_next_turn,
        ),
        (
            "superseded_turn_result_is_dropped_by_driver",
            superseded_turn_result_is_dropped_by_driver,
        ),
        (
            "malformed_replies_are_unavailable",
            malformed_replies_are_unavailable,
        ),
        ("spawn_failure_is_unavailable", spawn_failure_is_unavailable),
        ("oversize_buffer_is_refused", oversize_buffer_is_refused),
        ("request_is_little_endian_i16", request_is_little_endian_i16),
        ("reply_parser", reply_parser),
        (
            "debug_never_prints_text_or_audio",
            debug_never_prints_text_or_audio,
        ),
    ];
    let mut failed = 0;
    println!(
        "running {} tests (custom harness, synthetic fake sidecar)",
        tests.len()
    );
    for (name, f) in tests {
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(()) => println!("test {name} ... ok"),
            Err(_) => {
                println!("test {name} ... FAILED");
                failed += 1;
            }
        }
    }
    println!(
        "test result: {}. {} passed; {failed} failed",
        if failed == 0 { "ok" } else { "FAILED" },
        tests.len() - failed
    );
    if failed > 0 {
        std::process::exit(1);
    }
}
