//! MANUAL smoke against a real local Ollama at 127.0.0.1:11434 with the resident qwen3.5:9b.
//! Ignored by default: run with `cargo test -p kohbor-voice --test ollama_live -- --ignored --nocapture`.
//! The context is an invented EXAMPLE, not game data. Prints latency and the answer to the
//! console only; nothing is stored. A skip is not a pass.

use kohbor_voice::answer::*;
use kohbor_voice::ollama::*;
use kohbor_voice::stt::Transcript;
use std::time::Instant;

const CTX: &str = "{\"EXAMPLE\":true,\"own_hero\":{\"level\":12,\"gold\":1850,\"hp\":640,\"hp_max\":1200,\"mana\":300,\"mana_max\":700,\"ult_ready\":false,\"ult_cooldown_s\":34},\"game_time_s\":1260,\"roshan\":\"alive\",\"shop_hints\":[\"EXAMPLE_ITEM_A 1600\",\"EXAMPLE_ITEM_B 2100\"]}";

#[test]
#[ignore]
fn live_smoke() {
    let cfg = OllamaConfig {
        addr: parse_loopback_addr("127.0.0.1:11434").unwrap(),
        model: "qwen3.5:9b".into(),
        system_prompt: "Answer only from the CONTEXT JSON in at most 40 words, in the language of the question. If the context does not contain the value, say it is unknown.".into(),
        num_ctx: 8192,
        temperature: 0.2,
        num_predict: 100,
        connect_timeout_ms: 3000,
        first_byte_timeout_ms: 8000,
        total_timeout_ms: 20000,
    };
    let t0 = Instant::now();
    let mut p = OllamaAnswer::new(
        cfg,
        Box::new(|| Some(CTX.to_string())),
        Box::new(move || t0.elapsed().as_millis() as u64),
    )
    .unwrap();
    for q in [
        "How much gold do I have?",
        "\u{0e09}\u{0e31}\u{0e19}\u{0e21}\u{0e35}\u{0e17}\u{0e2d}\u{0e07}\u{0e40}\u{0e17}\u{0e48}\u{0e32}\u{0e44}\u{0e23}",
        "How much gold does the enemy carry have?",
    ] {
        let t = Instant::now();
        let r = p.answer(&Transcript::new(q.to_string()), &|| false);
        let ms = t.elapsed().as_millis();
        match r {
            AnswerReply::Answer(a) => println!("SMOKE {ms} ms lang={} answer={:?}", a.language(), a.clauses()),
            AnswerReply::State(s) => println!("SMOKE {ms} ms state={s:?}"),
        }
    }
}
