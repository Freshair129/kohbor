//! SidecarTts tests. SYNTHETIC: the "sidecar" is this test binary re-executed with
//! `--fake-sidecar <mode> [heartbeat_path]`; every clause text is a made-up string, no real speech,
//! no model, no device, no audio played. Evidence class: source plus synthetic only.

use kohbor_voice::sidecar::SidecarConfig;
use kohbor_voice::stt::Warmth;
use kohbor_voice::tts::*;
use kohbor_voice::tts_sidecar::*;
use kohbor_voice::turn::Generation;
use std::io::{BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SAMPLES: usize = 100;

// ---------------------------------------------------------------- fake sidecar (child role)

fn ready_header(rate: u32, bytes: usize) -> String {
    format!("{{\"state\":\"ready\",\"sample_rate\":{rate},\"byte_length\":{bytes}}}")
}

/// PCM tagged with the request: sample 0 = text byte length, sample 1 = language (th 1, en 2).
fn tagged_pcm(text_len: usize, lang: &str) -> Vec<u8> {
    let mut v = [7i16; SAMPLES];
    v[0] = text_len as i16;
    v[1] = if lang == "th" { 1 } else { 2 };
    v.iter().flat_map(|s| s.to_le_bytes()).collect()
}

fn fake_sidecar(mode: &str, beat: Option<&str>) {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout();
    let mut first = true;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let f: Vec<&str> = line.trim_end_matches('\n').splitn(3, ' ').collect();
        assert_eq!(f[0], "KTTS1", "bad version");
        let (lang, text) = (f[1], f[2]);
        let good = tagged_pcm(text.len(), lang);
        let ready = |reply: &mut Vec<u8>| {
            reply.extend(ready_header(24_000, good.len()).bytes());
            reply.push(b'\n');
            reply.extend(&good);
        };
        let line = |s: String| {
            let mut v = s.into_bytes();
            v.push(b'\n');
            v
        };
        let hdr = |s: &str| line(format!("{{\"state\":\"{s}\"}}"));
        let mut reply: Vec<u8> = Vec::new();
        match mode {
            "ready" => ready(&mut reply),
            // Ready only for exactly the warm-up shape: Thai, one short word.
            "word_only" if lang == "th" && text == "สวัสดี" => ready(&mut reply),
            "word_only" => reply = hdr("unavailable"),
            "preparing_then_ready" if first => reply = hdr("preparing"),
            "preparing_then_ready" => ready(&mut reply),
            "preparing" | "missing_model" | "device_error" | "timeout" | "unavailable" => {
                reply = hdr(mode)
            }
            "malformed" => reply = line("this is not json".into()),
            "no_rate" => reply = line("{\"state\":\"ready\",\"byte_length\":200}".into()),
            "bad_rate" => reply = line(ready_header(8, 200)),
            "odd_length" => reply = line(ready_header(24_000, 201)),
            "zero_length" => reply = line(ready_header(24_000, 0)),
            "unknown_state" => reply = hdr("banana"),
            "nested" => reply = line("{\"state\":\"unavailable\",\"x\":{\"a\":1}}".into()),
            // Claims more than the bound and never sends it: the host must refuse at the header.
            "oversize" => reply = line(ready_header(24_000, MAX_CLAUSE_PCM_BYTES + 2)),
            "overlong_header" => reply = line("{".repeat(100_000)),
            "truncated" => {
                reply = line(ready_header(24_000, 200));
                reply.extend([1u8; 10]);
                out.write_all(&reply).unwrap();
                out.flush().unwrap();
                std::process::exit(0);
            }
            "exit" => std::process::exit(0),
            // A second, unsolicited reply right behind the first.
            "stray" => {
                ready(&mut reply);
                ready(&mut reply);
            }
            "hang" => loop {
                std::thread::sleep(Duration::from_secs(60));
            },
            "hang_heartbeat" => loop {
                let t = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                let _ = std::fs::write(beat.unwrap(), t.to_string());
                std::thread::sleep(Duration::from_millis(20));
            },
            // Answers 400 ms later, after the host gave up.
            "late" => {
                std::thread::sleep(Duration::from_millis(400));
                ready(&mut reply);
            }
            other => panic!("unknown fake mode {other}"),
        }
        first = false;
        out.write_all(&reply).unwrap();
        out.flush().unwrap();
    }
}

// ---------------------------------------------------------------- helpers (host role)

fn config(mode: &str, beat: Option<&PathBuf>) -> SidecarConfig {
    let mut args: Vec<std::ffi::OsString> = vec!["--fake-sidecar".into(), mode.into()];
    if let Some(b) = beat {
        args.push(b.into());
    }
    SidecarConfig {
        program: std::env::current_exe().unwrap(),
        args,
    }
}

/// Injected clock that advances `step` ms per reading: deterministic timeout, no wall time.
fn stepping(step: u64) -> Box<dyn FnMut() -> u64 + Send> {
    let t = Arc::new(AtomicU64::new(0));
    Box::new(move || t.fetch_add(step, Ordering::SeqCst) + step)
}

fn sidecar(mode: &str, timeout_ms: u64, step: u64) -> SidecarTts {
    SidecarTts::new(config(mode, None), timeout_ms, stepping(step))
}

fn never() -> bool {
    false
}

fn state_of(r: TtsReply) -> TtsState {
    match r {
        TtsReply::State(s) => s,
        TtsReply::Clause(c) => panic!("expected a state, got a clause {c:?}"),
    }
}

fn clause_of(r: TtsReply) -> PcmClause {
    match r {
        TtsReply::Clause(c) => c,
        TtsReply::State(s) => panic!("expected a clause, got {s:?}"),
    }
}

#[derive(Clone, Default)]
struct SharedSink(Arc<Mutex<Vec<(Generation, PcmClause)>>>);
impl ClauseSink for SharedSink {
    fn push(&mut self, g: Generation, c: PcmClause) {
        self.0.lock().unwrap().push((g, c));
    }
}

fn beat_path(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("kohbor-tts-beat-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

// ---------------------------------------------------------------- tests

fn ready_returns_clause_and_keeps_child() {
    let mut s = sidecar("ready", 5_000, 1);
    assert_eq!(s.readiness(), TtsReadiness::Ready);
    let c = clause_of(s.synthesize("synthetic one", "th", &never));
    assert_eq!(c.sample_rate, 24_000);
    assert_eq!(c.samples.len(), SAMPLES);
    assert_eq!(c.samples[0], 13, "text byte length as the child saw it");
    assert_eq!(c.samples[1], 1, "language th");
    assert_eq!(c.samples[2], 7);
    assert!(s.running(), "a ready reply keeps the sidecar loaded");
    let c2 = clause_of(s.synthesize("synthetic", "en", &never));
    assert_eq!((c2.samples[0], c2.samples[1]), (9, 2), "same child, en");
}

fn state_replies_map_to_typed_states() {
    let table = [
        ("preparing", TtsState::Preparing),
        ("missing_model", TtsState::MissingModel),
        (
            "device_error",
            TtsState::Device(kohbor_voice::stt::DeviceError::Missing),
        ),
        ("timeout", TtsState::Timeout),
        ("unavailable", TtsState::Unavailable),
    ];
    for (mode, want) in table {
        let mut s = sidecar(mode, 5_000, 1);
        assert_eq!(
            state_of(s.synthesize("synthetic", "th", &never)),
            want,
            "{mode}"
        );
    }
}

fn preparing_keeps_child_then_ready() {
    let mut s = sidecar("preparing_then_ready", 5_000, 1);
    assert_eq!(
        state_of(s.synthesize("synthetic", "th", &never)),
        TtsState::Preparing
    );
    assert!(s.running(), "preparing keeps the loading child");
    assert_eq!(
        clause_of(s.synthesize("synthetic", "th", &never))
            .samples
            .len(),
        SAMPLES
    );
}

fn warm_loading_keeps_child_and_a_later_warm_is_ready() {
    let mut s = sidecar("preparing_then_ready", 5_000, 1);
    assert_eq!(s.warm(), Some(Warmth::Loading));
    assert!(s.running(), "a loading model keeps its child");
    assert_eq!(s.warm(), Some(Warmth::Ready));
    assert!(s.running(), "the first real clause reuses the same child");
}

fn warm_sends_one_tiny_thai_word_and_discards_the_audio() {
    // The fake answers ready only for the exact warm-up word in Thai.
    let mut s = sidecar("word_only", 5_000, 1);
    assert_eq!(s.warm(), Some(Warmth::Ready));
    assert_eq!(WARM_CLAUSE.chars().count(), 6, "one short word");
    assert!(s.running());
    // A later real clause is not affected by the warm-up (same child, own answer).
    assert_eq!(
        state_of(s.synthesize("synthetic", "en", &never)),
        TtsState::Unavailable
    );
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

fn cool_kills_the_child_and_a_provider_without_warm_support_says_none() {
    let mut s = sidecar("ready", 5_000, 1);
    assert_eq!(s.warm(), Some(Warmth::Ready));
    s.cool();
    assert!(!s.running());
    let mut u = UnavailableTts;
    assert_eq!(u.warm(), None);
    u.cool();
}

fn missing_model_stops_child() {
    let mut s = sidecar("missing_model", 5_000, 1);
    assert_eq!(
        state_of(s.synthesize("synthetic", "th", &never)),
        TtsState::MissingModel
    );
    assert!(!s.running(), "a terminal state ends the child");
}

fn timeout_uses_injected_time_and_kills_child() {
    // 100 ms of injected time per reading, 500 ms limit, hung child: ends fast in wall time.
    let mut s = sidecar("hang", 500, 100);
    let t0 = Instant::now();
    assert_eq!(
        state_of(s.synthesize("synthetic", "th", &never)),
        TtsState::Timeout
    );
    assert!(t0.elapsed() < Duration::from_secs(5), "no wall-time wait");
    assert!(!s.running());
}

fn cancel_mid_clause_with_hung_child_is_non_blocking_and_kills() {
    let beat = beat_path("cancel");
    let provider = SidecarTts::new(config("hang_heartbeat", Some(&beat)), 600_000, stepping(1));
    let fence = TtsFence::new();
    fence.admit(Generation(1));
    let sink = SharedSink::default();
    let (wf, ws, wb) = (fence.clone(), sink.clone(), beat.clone());
    let worker = std::thread::spawn(move || {
        let mut d = TtsDriver::new(
            provider,
            TtsConfig {
                clause_timeout_ms: 600_000,
            },
        );
        let mut ws = ws;
        let mut clock = stepping(1);
        let req = TtsRequest::answer(Generation(1), "th".into(), vec!["synthetic a".into()]);
        let out = d.run(&req, &wf, &mut clock, &mut ws);
        (out, d.stats(), wb)
    });
    // The child is alive and hung inside the clause: its heartbeat file keeps changing.
    let t0 = Instant::now();
    while !beat.exists() && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let a = std::fs::read_to_string(&beat).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let b = std::fs::read_to_string(&beat).unwrap();
    assert_ne!(a, b, "child is alive before the cancel");
    let c0 = Instant::now();
    fence.cancel();
    assert!(
        c0.elapsed() < Duration::from_millis(50),
        "cancel is a store, not a wait"
    );
    let (out, stats, beat) = worker.join().unwrap();
    assert_eq!(out, TtsOutcome::Cancelled);
    assert_eq!(stats.cancelled, 1);
    assert!(
        sink.0.lock().unwrap().is_empty(),
        "nothing reached the sink"
    );
    // The child was killed from a detached path: its heartbeat stops.
    std::thread::sleep(Duration::from_millis(400));
    let x = std::fs::read_to_string(&beat).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let y = std::fs::read_to_string(&beat).unwrap();
    assert_eq!(x, y, "child process is dead after cancel");
    let _ = std::fs::remove_file(&beat);
}

fn cancel_token_returns_promptly_even_if_kill_is_slow() {
    let mut s = sidecar("hang", 600_000, 1);
    let token = s.cancel_token();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        token.cancel();
    });
    let t0 = Instant::now();
    assert_eq!(
        state_of(s.synthesize("synthetic", "th", &never)),
        TtsState::Unavailable,
        "cancel yields no audio"
    );
    h.join().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(3));
    assert!(!s.running());
}

fn malformed_headers_are_unavailable() {
    for mode in [
        "malformed",
        "no_rate",
        "bad_rate",
        "odd_length",
        "zero_length",
        "unknown_state",
        "nested",
        "overlong_header",
        "truncated",
        "exit",
    ] {
        let mut s = sidecar(mode, 5_000, 1);
        assert_eq!(
            state_of(s.synthesize("synthetic", "th", &never)),
            TtsState::Unavailable,
            "mode {mode}"
        );
        assert!(!s.running(), "protocol error ends the child, mode {mode}");
    }
}

fn oversize_pcm_is_refused_at_the_header() {
    let mut s = sidecar("oversize", 600_000, 1);
    let t0 = Instant::now();
    assert_eq!(
        state_of(s.synthesize("synthetic", "th", &never)),
        TtsState::Unavailable
    );
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "did not wait for PCM"
    );
    assert!(!s.running());
    assert_eq!(
        parse_header(ready_header(24_000, MAX_CLAUSE_PCM_BYTES).as_bytes()),
        Ok(ParsedHeader::Ready {
            sample_rate: 24_000,
            byte_length: MAX_CLAUSE_PCM_BYTES
        }),
        "exactly the bound is allowed"
    );
    assert_eq!(
        parse_header(ready_header(24_000, MAX_CLAUSE_PCM_BYTES + 2).as_bytes()),
        Err(HeaderError::Oversize)
    );
}

fn stray_second_reply_is_a_protocol_error() {
    let mut s = sidecar("stray", 5_000, 1);
    let _ = s.synthesize("synthetic", "th", &never);
    // Give the stray reply time to arrive, then the next call must not take it as its own.
    std::thread::sleep(Duration::from_millis(200));
    let r = s.synthesize("synthetic two!", "th", &never);
    // Either a fresh child answered with its own tag, or the call failed: never the stale clause.
    match r {
        TtsReply::Clause(c) => assert_eq!(c.samples[0], 14, "own answer, not the stale one"),
        TtsReply::State(s) => assert_eq!(s, TtsState::Unavailable),
    }
}

fn supersede_drops_late_audio_before_the_sink() {
    let provider = sidecar("late", 600_000, 1);
    let fence = TtsFence::new();
    fence.admit(Generation(1));
    let f2 = fence.clone();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        f2.admit(Generation(2)); // a newer speak supersedes generation 1
    });
    let mut d = TtsDriver::new(
        provider,
        TtsConfig {
            clause_timeout_ms: 600_000,
        },
    );
    let mut sink = SharedSink::default();
    let mut clock = stepping(1);
    let req = TtsRequest::answer(Generation(1), "th".into(), vec!["synthetic old".into()]);
    let out = d.run(&req, &fence, &mut clock, &mut sink);
    h.join().unwrap();
    assert_eq!(out, TtsOutcome::Cancelled);
    assert!(
        sink.0.lock().unwrap().is_empty(),
        "late audio never reached the sink"
    );
    assert_eq!(d.stats().clauses_dropped, 1);
    assert_eq!(d.stats().clauses_delivered, 0);
    // Past the old child's 400 ms reply time, generation 2 runs on a fresh child: only its own audio.
    std::thread::sleep(Duration::from_millis(500));
    let req2 = TtsRequest::answer(Generation(2), "en".into(), vec!["synthetic new!".into()]);
    let out2 = d.run(&req2, &fence, &mut clock, &mut sink);
    assert_eq!(out2, TtsOutcome::Completed { clauses: 1 });
    let got = sink.0.lock().unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, Generation(2));
    assert_eq!((got[0].1.samples[0], got[0].1.samples[1]), (14, 2));
}

fn spawn_failure_is_unavailable() {
    let cfg = SidecarConfig {
        program: std::env::temp_dir().join("kohbor-no-such-tts-sidecar-binary"),
        args: vec![],
    };
    let mut s = SidecarTts::new(cfg, 5_000, stepping(1));
    assert_eq!(
        state_of(s.synthesize("synthetic", "th", &never)),
        TtsState::Unavailable
    );
}

fn request_encoding() {
    assert_eq!(
        encode_request("th", "synthetic").unwrap(),
        b"KTTS1 th synthetic\n"
    );
    assert_eq!(
        encode_request("en", "a\nb\r\tc").unwrap(),
        b"KTTS1 en a b  c\n",
        "control characters cannot break the one-line framing"
    );
    let thai = "\u{0e2a}\u{0e27}\u{0e31}\u{0e2a}";
    assert_eq!(
        encode_request("th", thai).unwrap(),
        format!("KTTS1 th {thai}\n").into_bytes()
    );
    assert_eq!(encode_request("fr", "x"), Err(TtsRequestError::BadLanguage));
    assert_eq!(encode_request("th", " \n "), Err(TtsRequestError::Empty));
    let max = "a".repeat(MAX_CLAUSE_BYTES);
    assert!(encode_request("en", &max).is_ok());
    let big = "a".repeat(MAX_CLAUSE_BYTES + 1);
    assert_eq!(
        encode_request("en", &big),
        Err(TtsRequestError::TextTooLong)
    );
    // refused requests never spawn anything
    let mut s = sidecar("ready", 5_000, 1);
    assert_eq!(
        state_of(s.synthesize(&big, "en", &never)),
        TtsState::Unavailable
    );
    assert!(!s.running());
}

fn header_parser() {
    assert_eq!(
        parse_header(br#"{"state":"preparing","ms":12,"ok":true,"w":"x"}"#),
        Ok(ParsedHeader::State(TtsState::Preparing))
    );
    assert_eq!(
        parse_header(br#" { "byte_length" : 4 , "sample_rate" : 16000 , "state" : "ready" } "#),
        Ok(ParsedHeader::Ready {
            sample_rate: 16_000,
            byte_length: 4
        })
    );
    for bad in [
        &br#""#[..],
        br#"[1]"#,
        br#"{}"#,
        br#"{"state":"ready"}"#,
        br#"{"state":"ready","sample_rate":24000,"byte_length":-2}"#,
        br#"{"state":"ready","sample_rate":24000.5,"byte_length":2}"#,
        br#"{"state":"ready","sample_rate":24000,"byte_length":99999999999999999999}"#,
        br#"{"state":"preparing"} trailing"#,
        br#"{"state":"pre\u0070aring"}"#,
        &[b'{', b'"', 0xff, b'"', b':', b'1', b'}'][..],
    ] {
        assert!(
            parse_header(bad).is_err(),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
}

fn debug_never_prints_text_or_audio() {
    let s = sidecar("ready", 5_000, 1);
    let d = format!("{s:?}");
    assert!(d.contains("SidecarTts"));
    assert!(!d.contains("synthetic"));
    let p = ParsedHeader::State(TtsState::Preparing);
    assert!(format!("{p:?}").contains("Preparing"));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--fake-sidecar") {
        fake_sidecar(&args[2], args.get(3).map(String::as_str));
        return;
    }
    let tests: &[(&str, fn())] = &[
        (
            "ready_returns_clause_and_keeps_child",
            ready_returns_clause_and_keeps_child,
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
            "warm_sends_one_tiny_thai_word_and_discards_the_audio",
            warm_sends_one_tiny_thai_word_and_discards_the_audio,
        ),
        (
            "warm_failure_states_end_the_child",
            warm_failure_states_end_the_child,
        ),
        (
            "cool_kills_the_child_and_a_provider_without_warm_support_says_none",
            cool_kills_the_child_and_a_provider_without_warm_support_says_none,
        ),
        ("missing_model_stops_child", missing_model_stops_child),
        (
            "timeout_uses_injected_time_and_kills_child",
            timeout_uses_injected_time_and_kills_child,
        ),
        (
            "cancel_mid_clause_with_hung_child_is_non_blocking_and_kills",
            cancel_mid_clause_with_hung_child_is_non_blocking_and_kills,
        ),
        (
            "cancel_token_returns_promptly_even_if_kill_is_slow",
            cancel_token_returns_promptly_even_if_kill_is_slow,
        ),
        (
            "malformed_headers_are_unavailable",
            malformed_headers_are_unavailable,
        ),
        (
            "oversize_pcm_is_refused_at_the_header",
            oversize_pcm_is_refused_at_the_header,
        ),
        (
            "stray_second_reply_is_a_protocol_error",
            stray_second_reply_is_a_protocol_error,
        ),
        (
            "supersede_drops_late_audio_before_the_sink",
            supersede_drops_late_audio_before_the_sink,
        ),
        ("spawn_failure_is_unavailable", spawn_failure_is_unavailable),
        ("request_encoding", request_encoding),
        ("header_parser", header_parser),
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
