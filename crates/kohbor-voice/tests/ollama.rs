//! OllamaAnswer tests against a fake Ollama built from std::net::TcpListener.
//! SYNTHETIC: every question, context and answer below is a made-up string; no model, no real
//! Ollama. Evidence class: source plus synthetic only.

use kohbor_voice::answer::*;
use kohbor_voice::ollama::*;
use kohbor_voice::stt::Transcript;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SYSTEM: &str = "SYS answer only from the context, else say unknown";
const CTX: &str = "{\"EXAMPLE\":true,\"own\":{\"gold\":1850}}";

fn config(addr: SocketAddr) -> OllamaConfig {
    OllamaConfig {
        addr,
        model: "qwen3.5:9b".into(),
        system_prompt: SYSTEM.into(),
        num_ctx: 8192,
        temperature: 0.2,
        num_predict: 100,
        connect_timeout_ms: 5000,
        first_byte_timeout_ms: 1500,
        total_timeout_ms: 4000,
    }
}

fn clock() -> Box<dyn FnMut() -> u64 + Send> {
    let t0 = Instant::now();
    Box::new(move || t0.elapsed().as_millis() as u64)
}

fn provider(cfg: OllamaConfig) -> OllamaAnswer {
    OllamaAnswer::new(cfg, Box::new(|| Some(CTX.to_string())), clock()).unwrap()
}

fn ask(p: &mut OllamaAnswer, q: &str) -> AnswerReply {
    p.answer(&Transcript::new(q.to_string()), &|| false)
}

/// Read one request: head text and body (Content-Length).
fn read_request(s: &mut TcpStream) -> (String, Vec<u8>) {
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = s.read(&mut tmp).unwrap();
        assert!(n > 0, "client closed before the request head");
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8(buf[..end].to_vec()).unwrap();
    let len: usize = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse().unwrap())
        })
        .unwrap_or(0);
    while buf.len() < end + len {
        let n = s.read(&mut tmp).unwrap();
        assert!(n > 0, "client closed inside the body");
        buf.extend_from_slice(&tmp[..n]);
    }
    (head, buf[end..end + len].to_vec())
}

/// Spawn a one-connection-at-a-time fake server; `handler` runs per connection.
fn serve<F>(handler: F) -> SocketAddr
where
    F: Fn(TcpStream) + Send + Sync + 'static,
{
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let h = Arc::new(handler);
    thread::spawn(move || {
        for s in l.incoming() {
            let Ok(s) = s else { return };
            let h = h.clone();
            thread::spawn(move || h(s));
        }
    });
    addr
}

fn line(content: &str, done: bool) -> String {
    format!(
        "{{\"model\":\"qwen3.5:9b\",\"created_at\":\"2026-12-04T00:00:00Z\",\"message\":{{\"role\":\"assistant\",\"content\":\"{content}\"}},\"done\":{done}}}\n"
    )
}

fn final_line() -> String {
    "{\"model\":\"qwen3.5:9b\",\"created_at\":\"x\",\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"done_reason\":\"stop\",\"total_duration\":123,\"eval_count\":7}\n".to_string()
}

fn ndjson_answer() -> String {
    format!(
        "{}{}{}{}",
        line("You have ", false),
        line("1850 \\u0e01\\u0e32 gold", false),
        line(" \\\"ok\\\"\\nnext", false),
        final_line()
    )
}

fn expect_answer(r: AnswerReply) -> (String, Vec<String>) {
    match r {
        AnswerReply::Answer(a) => (a.language().to_string(), a.clauses().to_vec()),
        AnswerReply::State(s) => panic!("expected answer, got state {s:?}"),
    }
}

fn expect_state(r: AnswerReply) -> AnswerState {
    match r {
        AnswerReply::State(s) => s,
        AnswerReply::Answer(a) => panic!("expected a state, got an answer: {a:?}"),
    }
}

const EXPECTED_TEXT: &str = "You have 1850 \u{0e01}\u{0e32} gold \"ok\"\nnext";

fn content_length_server(body: String) -> SocketAddr {
    serve(move |mut s| {
        let _ = read_request(&mut s);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let _ = s.write_all(head.as_bytes());
        let _ = s.write_all(body.as_bytes());
    })
}

#[test]
fn streamed_answer_assembled_from_content_length_body() {
    let addr = content_length_server(ndjson_answer());
    let mut p = provider(config(addr));
    let (lang, clauses) = expect_answer(ask(&mut p, "how much gold do I have"));
    assert_eq!(lang, "en");
    assert_eq!(clauses.concat(), EXPECTED_TEXT);
    assert!(!clauses.is_empty());
}

#[test]
fn streamed_answer_assembled_from_chunked_body_split_mid_line() {
    let body = ndjson_answer();
    let addr = serve(move |mut s| {
        let _ = read_request(&mut s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
        // Chunk sizes unrelated to line boundaries, 7 bytes each.
        for piece in body.as_bytes().chunks(7) {
            let _ = s.write_all(format!("{:x}\r\n", piece.len()).as_bytes());
            let _ = s.write_all(piece);
            let _ = s.write_all(b"\r\n");
            let _ = s.flush();
        }
        let _ = s.write_all(b"0\r\n\r\n");
    });
    let mut p = provider(config(addr));
    let (_, clauses) = expect_answer(ask(&mut p, "how much gold do I have"));
    assert_eq!(clauses.concat(), EXPECTED_TEXT);
}

#[test]
fn done_line_ends_the_call_even_if_the_server_keeps_the_socket_open() {
    let body = ndjson_answer();
    let addr = serve(move |mut s| {
        let _ = read_request(&mut s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
        let _ = s.write_all(format!("{:x}\r\n{}\r\n", body.len(), body).as_bytes());
        thread::sleep(Duration::from_secs(5)); // no terminating chunk
    });
    let mut p = provider(config(addr));
    let t = Instant::now();
    let (_, clauses) = expect_answer(ask(&mut p, "q"));
    assert_eq!(clauses.concat(), EXPECTED_TEXT);
    assert!(t.elapsed() < Duration::from_secs(2));
}

#[test]
fn thai_question_gets_thai_language_tag() {
    let addr = content_length_server(format!(
        "{}{}",
        line("\\u0e44\\u0e21\\u0e48\\u0e17\\u0e23\\u0e32\\u0e1a", false),
        final_line()
    ));
    let mut p = provider(config(addr));
    let (lang, clauses) = expect_answer(ask(
        &mut p,
        "\u{0e17}\u{0e2d}\u{0e07}\u{0e40}\u{0e17}\u{0e48}\u{0e32}\u{0e44}\u{0e23}",
    ));
    assert_eq!(lang, "th");
    assert_eq!(
        clauses.concat(),
        "\u{0e44}\u{0e21}\u{0e48}\u{0e17}\u{0e23}\u{0e32}\u{0e1a}"
    );
}

#[test]
fn http_404_is_missing_model() {
    let addr = serve(|mut s| {
        let _ = read_request(&mut s);
        let body = "{\"error\":\"model 'qwen3.5:9b' not found\"}";
        let _ = s.write_all(
            format!(
                "HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
    });
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::MissingModel);
}

#[test]
fn error_line_in_a_200_stream_is_missing_model_or_unavailable() {
    let addr = content_length_server(
        "{\"error\":\"model \\\"x\\\" not found, try pulling it first\"}\n".into(),
    );
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::MissingModel);
    let addr = content_length_server("{\"error\":\"something else broke\"}\n".into());
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
}

#[test]
fn other_http_errors_are_unavailable() {
    let addr = serve(|mut s| {
        let _ = read_request(&mut s);
        let _ = s.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n");
    });
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
}

#[test]
fn refused_connection_is_unavailable() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    drop(l);
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
}

#[test]
fn first_byte_timeout_is_timeout() {
    let addr = serve(|mut s| {
        let _ = read_request(&mut s);
        thread::sleep(Duration::from_secs(3));
    });
    let mut cfg = config(addr);
    cfg.first_byte_timeout_ms = 300;
    let mut p = provider(cfg);
    let t = Instant::now();
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Timeout);
    let e = t.elapsed();
    assert!(
        e >= Duration::from_millis(250) && e < Duration::from_millis(1500),
        "{e:?}"
    );
}

#[test]
fn total_timeout_is_timeout_when_the_stream_never_finishes() {
    let addr = serve(|mut s| {
        let _ = read_request(&mut s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
        let l = line("tick ", false);
        for _ in 0..200 {
            if s.write_all(format!("{:x}\r\n{}\r\n", l.len(), l).as_bytes())
                .is_err()
            {
                return;
            }
            thread::sleep(Duration::from_millis(40));
        }
    });
    let mut cfg = config(addr);
    cfg.total_timeout_ms = 600;
    let mut p = provider(cfg);
    let t = Instant::now();
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Timeout);
    let e = t.elapsed();
    assert!(
        e >= Duration::from_millis(500) && e < Duration::from_millis(2000),
        "{e:?}"
    );
}

/// A server that streams forever and reports when it sees the client gone.
fn endless_server() -> (SocketAddr, mpsc::Receiver<&'static str>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let addr = serve(move |mut s| {
        let _ = read_request(&mut s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
        let l = line("tick ", false);
        let _ = tx.lock().unwrap().send("streaming");
        for _ in 0..500 {
            if s.write_all(format!("{:x}\r\n{}\r\n", l.len(), l).as_bytes())
                .is_err()
            {
                let _ = tx.lock().unwrap().send("client-gone");
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = tx.lock().unwrap().send("server-gave-up");
    });
    (addr, rx)
}

#[test]
fn cancel_handle_mid_stream_returns_fast_and_closes_the_socket() {
    let (addr, rx) = endless_server();
    let mut cfg = config(addr);
    cfg.total_timeout_ms = 30_000;
    cfg.first_byte_timeout_ms = 30_000;
    let mut p = provider(cfg);
    let h = p.cancel_handle();
    let canceller = thread::spawn(move || {
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok("streaming"));
        thread::sleep(Duration::from_millis(150));
        let t = Instant::now();
        h.cancel();
        assert!(
            t.elapsed() < Duration::from_millis(50),
            "cancel must not block"
        );
        rx
    });
    let t = Instant::now();
    let r = ask(&mut p, "q");
    let e = t.elapsed();
    assert_eq!(expect_state(r), AnswerState::Unavailable);
    assert!(e < Duration::from_millis(1000), "{e:?}");
    let rx = canceller.join().unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok("client-gone"));
}

#[test]
fn abort_closure_mid_stream_stops_the_call() {
    let (addr, rx) = endless_server();
    let mut cfg = config(addr);
    cfg.total_timeout_ms = 30_000;
    cfg.first_byte_timeout_ms = 30_000;
    let mut p = provider(cfg);
    let t0 = Instant::now();
    let r = p.answer(&Transcript::new("q".into()), &|| {
        t0.elapsed() > Duration::from_millis(300)
    });
    assert_eq!(expect_state(r), AnswerState::Unavailable);
    assert!(t0.elapsed() < Duration::from_millis(1500));
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)), Ok("streaming"));
    assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok("client-gone"));
}

#[test]
fn oversize_response_is_bounded() {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let addr = serve(move |mut s| {
        let _ = read_request(&mut s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
        let l = line(&"a".repeat(4000), false);
        let mut sent = 0usize;
        for _ in 0..2000 {
            if s.write_all(format!("{:x}\r\n{}\r\n", l.len(), l).as_bytes())
                .is_err()
            {
                break;
            }
            sent += l.len();
            thread::sleep(Duration::from_millis(1));
        }
        let _ = tx.lock().unwrap().send(sent);
    });
    let mut p = provider(config(addr));
    let r = ask(&mut p, "q");
    assert_eq!(expect_state(r), AnswerState::Unavailable);
    let sent = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        sent < 1_000_000,
        "the client kept reading: server sent {sent} bytes"
    );
}

#[test]
fn oversize_content_length_is_refused() {
    let addr = serve(|mut s| {
        let _ = read_request(&mut s);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 999999999\r\n\r\n");
        thread::sleep(Duration::from_secs(2));
    });
    let mut p = provider(config(addr));
    let t = Instant::now();
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
    assert!(t.elapsed() < Duration::from_millis(1000));
}

#[test]
fn non_loopback_address_is_refused_with_a_typed_error() {
    let ctx = || -> Box<dyn FnMut() -> Option<String> + Send> { Box::new(|| Some(CTX.into())) };
    for a in [
        "192.0.2.1:11434",
        "127.0.0.2:11434",
        "0.0.0.0:11434",
        "[::1]:11434",
        "8.8.8.8:11434",
    ] {
        let addr: SocketAddr = a.parse().unwrap();
        let r = OllamaAnswer::new(config(addr), ctx(), clock());
        assert_eq!(r.err(), Some(OllamaConfigError::NotLoopback), "{a}");
    }
    let ok: SocketAddr = "127.0.0.1:11434".parse().unwrap();
    assert!(OllamaAnswer::new(config(ok), ctx(), clock()).is_ok());
}

#[test]
fn address_strings_parse_only_as_ip_literals_never_names() {
    assert_eq!(
        parse_loopback_addr("127.0.0.1:11434").unwrap(),
        "127.0.0.1:11434".parse::<SocketAddr>().unwrap()
    );
    assert_eq!(
        parse_loopback_addr("localhost:11434"),
        Err(OllamaConfigError::BadAddress)
    );
    assert_eq!(
        parse_loopback_addr("example.com:80"),
        Err(OllamaConfigError::BadAddress)
    );
    assert_eq!(
        parse_loopback_addr("10.0.0.5:11434"),
        Err(OllamaConfigError::NotLoopback)
    );
    assert_eq!(
        parse_loopback_addr("[::1]:11434"),
        Err(OllamaConfigError::NotLoopback)
    );
    assert_eq!(parse_loopback_addr(""), Err(OllamaConfigError::BadAddress));
}

#[test]
fn bad_options_are_refused() {
    let a: SocketAddr = "127.0.0.1:11434".parse().unwrap();
    let mk = |f: &dyn Fn(&mut OllamaConfig)| {
        let mut c = config(a);
        f(&mut c);
        OllamaAnswer::new(c, Box::new(|| None), clock()).err()
    };
    assert_eq!(
        mk(&|c| c.model = String::new()),
        Some(OllamaConfigError::EmptyModel)
    );
    assert_eq!(mk(&|c| c.num_ctx = 0), Some(OllamaConfigError::BadOption));
    assert_eq!(
        mk(&|c| c.num_predict = 0),
        Some(OllamaConfigError::BadOption)
    );
    assert_eq!(
        mk(&|c| c.temperature = f32::NAN),
        Some(OllamaConfigError::BadOption)
    );
    assert_eq!(
        mk(&|c| c.temperature = -1.0),
        Some(OllamaConfigError::BadOption)
    );
    assert_eq!(
        mk(&|c| c.total_timeout_ms = 0),
        Some(OllamaConfigError::BadOption)
    );
    assert_eq!(
        mk(&|c| c.first_byte_timeout_ms = 0),
        Some(OllamaConfigError::BadOption)
    );
    assert_eq!(
        mk(&|c| c.connect_timeout_ms = 0),
        Some(OllamaConfigError::BadOption)
    );
}

#[test]
fn request_is_the_fixed_template_with_no_extra_fields_or_headers() {
    let seen: Arc<Mutex<Option<(String, String)>>> = Arc::new(Mutex::new(None));
    let seen2 = seen.clone();
    let body = ndjson_answer();
    let addr = serve(move |mut s| {
        let (head, b) = read_request(&mut s);
        *seen2.lock().unwrap() = Some((head, String::from_utf8(b).unwrap()));
        let _ = s.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
    });
    let mut p = provider(config(addr));
    let q = "what \"gold\"\n\u{0e17}\u{0e2d}\u{0e07}\\ \u{1}?";
    let _ = expect_answer(ask(&mut p, q));
    let (head, body) = seen.lock().unwrap().clone().unwrap();
    let lower = head.to_ascii_lowercase();
    assert!(head.starts_with("POST /api/chat HTTP/1.1\r\n"), "{head}");
    assert!(
        lower.contains(&format!("host: 127.0.0.1:{}\r\n", addr.port())),
        "{head}"
    );
    assert!(lower.contains("content-type: application/json\r\n"));
    assert!(
        !lower.contains("authorization") && !lower.contains("cookie") && !lower.contains("api-key")
    );
    let names: Vec<String> = head
        .lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|l| l.split(':').next().unwrap().to_ascii_lowercase())
        .collect();
    for n in &names {
        assert!(
            [
                "host",
                "content-type",
                "content-length",
                "connection",
                "accept"
            ]
            .contains(&n.as_str()),
            "unexpected header {n}"
        );
    }
    let user = format!(
        "CONTEXT:\\n{}\\n\\nQUESTION:\\n{}",
        CTX.replace('"', "\\\""),
        "what \\\"gold\\\"\\n\u{0e17}\u{0e2d}\u{0e07}\\\\ \\u0001?"
    );
    let expected = format!(
        "{{\"model\":\"qwen3.5:9b\",\"stream\":true,\"think\":false,\"options\":{{\"num_ctx\":8192,\"temperature\":0.2,\"num_predict\":100}},\"messages\":[{{\"role\":\"system\",\"content\":\"{SYSTEM}\"}},{{\"role\":\"user\",\"content\":\"{user}\"}}]}}"
    );
    assert_eq!(body, expected);
}

#[test]
fn missing_context_sends_nothing() {
    let hits = Arc::new(Mutex::new(0u32));
    let h2 = hits.clone();
    let addr = serve(move |_s| {
        *h2.lock().unwrap() += 1;
    });
    let mut p = OllamaAnswer::new(config(addr), Box::new(|| None), clock()).unwrap();
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(*hits.lock().unwrap(), 0);
}

#[test]
fn empty_or_truncated_answers_are_unavailable() {
    // done, but no content at all
    let addr = content_length_server(final_line());
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
    // content, then the body ends without a done line
    let addr = content_length_server(line("partial ", false));
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
    // not JSON
    let addr = content_length_server("hello\n".into());
    let mut p = provider(config(addr));
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
}

#[test]
fn late_result_of_a_superseded_call_is_dropped() {
    // Call 1: the server answers LATE only after the client has been cancelled. Call 2 on the same
    // provider must see only its own answer.
    let n = Arc::new(Mutex::new(0u32));
    let n2 = n.clone();
    let addr = serve(move |mut s| {
        let _ = read_request(&mut s);
        let me = {
            let mut g = n2.lock().unwrap();
            *g += 1;
            *g
        };
        let text = if me == 1 { "LATE" } else { "FRESH" };
        if me == 1 {
            thread::sleep(Duration::from_millis(500));
        }
        let body = format!("{}{}", line(text, false), final_line());
        let _ = s.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        let _ = s.shutdown(Shutdown::Write);
    });
    let mut p = provider(config(addr));
    let h = p.cancel_handle();
    let c = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        h.cancel();
    });
    assert_eq!(expect_state(ask(&mut p, "first")), AnswerState::Unavailable);
    c.join().unwrap();
    let (_, clauses) = expect_answer(ask(&mut p, "second"));
    assert_eq!(clauses.concat(), "FRESH");
    thread::sleep(Duration::from_millis(600)); // the late reply of call 1 has now been sent
    assert_eq!(*n.lock().unwrap(), 2);
}

#[test]
fn a_cancel_before_the_call_does_not_poison_the_next_call() {
    let addr = content_length_server(ndjson_answer());
    let mut p = provider(config(addr));
    p.cancel_handle().cancel();
    let (_, clauses) = expect_answer(ask(&mut p, "q"));
    assert_eq!(clauses.concat(), EXPECTED_TEXT);
}

#[test]
fn debug_output_never_contains_text() {
    let addr = content_length_server(ndjson_answer());
    let mut p = provider(config(addr));
    let dbg = format!("{p:?}");
    for secret in [SYSTEM, CTX, "gold"] {
        assert!(!dbg.contains(secret), "{dbg}");
    }
    assert!(dbg.contains("127.0.0.1"));
    let r = ask(&mut p, "SECRETQUESTION gold");
    let dbg = format!("{r:?}");
    assert!(!dbg.contains("1850") && !dbg.contains("SECRET"), "{dbg}");
    let cfg_dbg = format!("{:?}", config(addr));
    assert!(!cfg_dbg.contains(SYSTEM), "{cfg_dbg}");
}

#[test]
fn oversize_question_or_context_is_refused_before_connecting() {
    let hits = Arc::new(Mutex::new(0u32));
    let h2 = hits.clone();
    let addr = serve(move |_s| {
        *h2.lock().unwrap() += 1;
    });
    let mut p = provider(config(addr));
    assert_eq!(
        expect_state(ask(&mut p, &"q".repeat(100_000))),
        AnswerState::Unavailable
    );
    let mut p = OllamaAnswer::new(
        config(addr),
        Box::new(|| Some("x".repeat(1_000_000))),
        clock(),
    )
    .unwrap();
    assert_eq!(expect_state(ask(&mut p, "q")), AnswerState::Unavailable);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(*hits.lock().unwrap(), 0);
}
