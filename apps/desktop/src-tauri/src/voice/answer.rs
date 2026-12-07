//! Answer provider wiring for the host (VOICE-005/007, MEM-001): the closed game-context
//! projection for a spoken question, the bounded model probe and the availability gate.
//!
//! Local only. Every address is IPv4 127.0.0.1 (a name such as `localhost` is never resolved, the
//! spike measured 2.2 s extra for it). Nothing here pulls, loads or unloads a model, and no
//! cloud URL can be configured. The probe is `GET /api/tags` (a list; it loads nothing).
//!
//! Honesty rules, each with a test below:
//! - a fact that is unknown is absent from the context, never 0 or a default, and the system prompt
//!   tells the model to say it does not know;
//! - the answer is `ready` only after a probe succeeded; the status reads a cached value and never
//!   waits for the network (a refused loopback connect takes about 2 s on this host);
//! - question and answer text never reach the status or a log (this module logs nothing).

use kohbor_voice::answer::{AnswerProvider, AnswerReply, AnswerState};
use kohbor_voice::ollama::OllamaConfigError;
use kohbor_voice::stt::Transcript;
use kohbor_voice::Millis;
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Model used when the configuration names none. PLACEHOLDER: owner decision (DEC-MODELS); the
/// spike (voice-answer-model-spike-20261204) measured qwen3.5:9b with `think:false`.
pub(crate) const DEFAULT_ANSWER_MODEL: &str = "qwen3.5:9b";
/// Probe connect limit. PLACEHOLDER (owner decision): above the ~2.04 s a refused loopback
/// connect takes on this host, so a refusal reads as unreachable, not as a timeout.
pub(crate) const PROBE_CONNECT_TIMEOUT_MS: u64 = 2_500;
/// Whole-probe limit (connect plus response). PLACEHOLDER (owner decision).
pub(crate) const PROBE_TOTAL_TIMEOUT_MS: u64 = 4_000;
/// A ready result is trusted this long before the next probe (60 s: owner-confirmed, adopted PM
/// recommendation 2026-12-05, DEC-MODELS).
pub(crate) const PROBE_READY_TTL_MS: u64 = 60_000;
/// After a failed probe the next one waits this long, doubling to the maximum. PLACEHOLDERS.
pub(crate) const PROBE_BACKOFF_INITIAL_MS: u64 = 5_000;
pub(crate) const PROBE_BACKOFF_MAX_MS: u64 = 60_000;
/// The probe reads at most this many response bytes.
pub(crate) const MAX_PROBE_BODY_BYTES: usize = 64 * 1024;
/// Model options from the spike. PLACEHOLDERS (owner decision).
pub(crate) const ANSWER_NUM_CTX: u32 = 8_192;
pub(crate) const ANSWER_TEMPERATURE: f32 = 0.2;
pub(crate) const ANSWER_NUM_PREDICT: u32 = 100;
/// System prompt shared by the voice answer and the manual advice button. PLACEHOLDER wording
/// (owner decision), chosen with the local eval `live_advice_eval` (see the advice-prompt report).
/// Facts only from CONTEXT, an absent value is unknown, a what-to-do question gets ONE grounded
/// suggestion, the answer follows the language of the question, at most 40 words (TTS).
pub(crate) const ANSWER_SYSTEM_PROMPT: &str = "You are a Dota 2 voice coach talking to the player. Facts about the player come only from the values in the CONTEXT JSON: never invent a value, hero, enemy, item, cooldown or number. A fact whose value is absent from CONTEXT is unknown: say it is unknown and name the missing value, never guess. Enemy heroes, enemy items and win chance are never in CONTEXT. Say gold as the number followed by the word gold, never a currency such as baht.\n\
    Plain fact question (gold, level, items, hp, mana, cooldown, time): state only the requested value, no advice. For an ability: if its level is 0 it is not learned yet; otherwise if its cooldown_remaining_s is above 0 it is on cooldown for that many seconds; otherwise it is ready.\n\
    Question about what to do or buy next: this is NOT a missing value. Give ONE short concrete suggestion from the values that are present and say which value it is based on, quoting that value exactly. Do not state any cooldown or readiness. Decide silently, never say the checks, labels, letters or lists aloud. Check in order and use the first that is true. If the gold value is at least 1000: recommend buying exactly ONE item, one of Blink Dagger, Black King Bar, Force Staff, Boots of Speed, Hand of Midas, that is not already in items; with less gold never recommend buying. Else if hp_percent is 35 or less: play safe or heal. Else if mana_percent is 30 or less: avoid spending mana and regain it. Else: farm and level up. Only when CONTEXT is empty, say you cannot advise and name the missing values.\n\
    Plain text only, no markdown, no JSON key names. Reply in the language of the question, every word: a Thai question gets a Thai answer, an English question gets an English answer, including when the value is unknown.\n\
    At most 40 words.";

/// What the status says about the answer provider. Two values only: nothing is `ready` until a
/// probe succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AnswerAvailability {
    Unavailable,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProbeOutcome {
    Ready,
    /// The server answered but the configured model is not in its list.
    ModelMissing,
    Unreachable,
    NotLoopback,
}

/// The probe seam. Production is `TcpModelProbe`; tests inject fakes.
pub(crate) trait ModelProbe: Send {
    fn probe(&mut self, addr: SocketAddr, model: &str, timeout: Duration) -> ProbeOutcome;
}

/// Real probe: `GET /api/tags` on a loopback address.
pub(crate) struct TcpModelProbe;

impl ModelProbe for TcpModelProbe {
    fn probe(&mut self, addr: SocketAddr, model: &str, timeout: Duration) -> ProbeOutcome {
        use std::io::{Read, Write};
        if !is_loopback(addr) {
            return ProbeOutcome::NotLoopback;
        }
        let deadline = Instant::now() + timeout;
        let Ok(mut stream) = TcpStream::connect_timeout(
            &addr,
            timeout.min(Duration::from_millis(PROBE_CONNECT_TIMEOUT_MS)),
        ) else {
            return ProbeOutcome::Unreachable;
        };
        let request = format!(
            "GET /api/tags HTTP/1.1\r\nHost: {addr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
        );
        let remaining = |d: Instant| d.saturating_duration_since(Instant::now());
        let _ = stream.set_write_timeout(Some(remaining(deadline).max(Duration::from_millis(1))));
        if stream.write_all(request.as_bytes()).is_err() {
            return ProbeOutcome::Unreachable;
        }
        let mut buf: Vec<u8> = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            let left = remaining(deadline);
            if left.is_zero() || buf.len() >= MAX_PROBE_BODY_BYTES {
                return ProbeOutcome::Unreachable;
            }
            let _ = stream.set_read_timeout(Some(left));
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                Err(_) => return ProbeOutcome::Unreachable,
            }
        }
        let Some(split) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
            return ProbeOutcome::Unreachable;
        };
        let head = String::from_utf8_lossy(&buf[..split]);
        if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
            return ProbeOutcome::Unreachable;
        }
        let body = String::from_utf8_lossy(&buf[split + 4..]);
        if lists_model(&body, model) {
            ProbeOutcome::Ready
        } else {
            ProbeOutcome::ModelMissing
        }
    }
}

fn is_loopback(addr: SocketAddr) -> bool {
    matches!(addr.ip(), IpAddr::V4(ip) if ip == Ipv4Addr::LOCALHOST)
}

/// Exact match of `"name":"<model>"` or `"model":"<model>"` (the closing quote prevents a prefix
/// match). A model name with a quote, backslash or control character never matches.
fn lists_model(body: &str, model: &str) -> bool {
    if model.is_empty()
        || model
            .chars()
            .any(|c| c == '"' || c == '\\' || c.is_control())
    {
        return false;
    }
    let compact: String = body.split_whitespace().collect();
    compact.contains(&format!("\"name\":\"{model}\""))
        || compact.contains(&format!("\"model\":\"{model}\""))
}

/// Cached, bounded availability of the answer provider.
pub(crate) struct AnswerGate {
    addr: SocketAddr,
    model: String,
    now: Arc<dyn Fn() -> Millis + Send + Sync>,
    probe: Mutex<Box<dyn ModelProbe>>,
    state: Mutex<GateState>,
}

struct GateState {
    availability: AnswerAvailability,
    next_due: Millis,
    failures: u32,
    in_flight: bool,
}

impl AnswerGate {
    pub(crate) fn new(
        addr: SocketAddr,
        model: &str,
        now: Arc<dyn Fn() -> Millis + Send + Sync>,
        probe: Box<dyn ModelProbe>,
    ) -> Result<Self, OllamaConfigError> {
        if !is_loopback(addr) {
            return Err(OllamaConfigError::NotLoopback);
        }
        Ok(Self {
            addr,
            model: model.to_string(),
            now,
            probe: Mutex::new(probe),
            state: Mutex::new(GateState {
                availability: AnswerAvailability::Unavailable,
                next_due: 0,
                failures: 0,
                in_flight: false,
            }),
        })
    }

    /// Run one probe on this thread and record the result (tests and the background thread).
    #[cfg(test)]
    pub(crate) fn probe_blocking(&self) {
        if self.begin() {
            self.run();
        }
    }

    /// Claim the single probe slot if one is due (not in flight, schedule reached).
    fn begin(&self) -> bool {
        let now = (self.now)();
        let mut st = lock(&self.state);
        if st.in_flight || now < st.next_due {
            return false;
        }
        st.in_flight = true;
        true
    }

    fn run(&self) {
        let outcome = lock(&self.probe).probe(
            self.addr,
            &self.model,
            Duration::from_millis(PROBE_TOTAL_TIMEOUT_MS),
        );
        self.finish(outcome);
    }

    fn finish(&self, outcome: ProbeOutcome) {
        let now = (self.now)();
        let mut st = lock(&self.state);
        st.in_flight = false;
        if outcome == ProbeOutcome::Ready {
            st.availability = AnswerAvailability::Ready;
            st.failures = 0;
            st.next_due = now.saturating_add(PROBE_READY_TTL_MS);
        } else {
            st.availability = AnswerAvailability::Unavailable;
            st.failures = st.failures.saturating_add(1);
            let shift = (st.failures - 1).min(16);
            let wait = (PROBE_BACKOFF_INITIAL_MS << shift).min(PROBE_BACKOFF_MAX_MS);
            st.next_due = now.saturating_add(wait);
        }
    }

    /// Cached availability. Never waits for the network: a due probe starts on its own thread.
    pub(crate) fn availability(self: &Arc<Self>) -> AnswerAvailability {
        if self.begin() {
            let gate = Arc::clone(self);
            let spawned = std::thread::Builder::new()
                .name("voice-answer-probe".into())
                .spawn(move || gate.run());
            if spawned.is_err() {
                self.finish(ProbeOutcome::Unreachable);
            }
        }
        lock(&self.state).availability
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A provider that never calls the inner provider (and so never touches the network) unless the
/// gate says ready.
pub(crate) struct GatedAnswer {
    gate: Arc<AnswerGate>,
    inner: Box<dyn AnswerProvider + Send>,
}

impl GatedAnswer {
    pub(crate) fn new(gate: Arc<AnswerGate>, inner: Box<dyn AnswerProvider + Send>) -> Self {
        Self { gate, inner }
    }
}

impl AnswerProvider for GatedAnswer {
    fn answer(&mut self, question: &Transcript, abort: &dyn Fn() -> bool) -> AnswerReply {
        if self.gate.availability() != AnswerAvailability::Ready {
            return AnswerReply::State(AnswerState::Unavailable);
        }
        // Raw context field names (hp_percent ...) never reach the screen or the TTS.
        crate::voice::answer_filter::filter_reply(self.inner.answer(question, abort))
    }
}

/// One own-hero ability fact.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AbilityFact {
    pub name: String,
    pub level: Option<u8>,
    pub cooldown_remaining_s: Option<u32>,
}

/// The facts the answer may use. Every field is optional: unknown is `None`/empty. There is
/// deliberately no field for a player name, a Steam id, an account value or chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GameFacts {
    pub hero: Option<String>,
    pub level: Option<u8>,
    pub game_time_s: Option<u32>,
    pub gold: Option<u32>,
    pub hp_percent: Option<u8>,
    pub mana_percent: Option<u8>,
    pub items: Vec<String>,
    pub abilities: Vec<AbilityFact>,
}

/// Where the facts come from. `None`: there is no match state.
pub(crate) trait ContextSource: Send {
    fn facts(&mut self) -> Option<GameFacts>;
}

/// Production source until a live-state adapter is written: nothing is known.
pub(crate) struct NoLiveState;

impl ContextSource for NoLiveState {
    fn facts(&mut self) -> Option<GameFacts> {
        None
    }
}

/// The closed context JSON for one question.
pub(crate) fn project(facts: Option<&GameFacts>) -> String {
    use serde_json::{json, Map, Value};
    let mut top = Map::new();
    let Some(f) = facts else {
        return Value::Object(top).to_string();
    };
    let mut own = Map::new();
    if let Some(h) = f.hero.as_deref().filter(|h| valid_ident(h)) {
        own.insert("hero".into(), json!(h));
    }
    if let Some(v) = f.level.filter(|v| (1..=30).contains(v)) {
        own.insert("level".into(), json!(v));
    }
    if let Some(v) = f.gold.filter(|v| *v <= MAX_GOLD) {
        own.insert("gold".into(), json!(v));
    }
    if let Some(v) = f.hp_percent.filter(|v| *v <= 100) {
        own.insert("hp_percent".into(), json!(v));
    }
    if let Some(v) = f.mana_percent.filter(|v| *v <= 100) {
        own.insert("mana_percent".into(), json!(v));
    }
    let items: Vec<&str> = f
        .items
        .iter()
        .map(String::as_str)
        .filter(|i| valid_ident(i))
        .take(MAX_ITEMS)
        .collect();
    if !items.is_empty() {
        own.insert("items".into(), json!(items));
    }
    let mut abilities = Vec::new();
    for a in f
        .abilities
        .iter()
        .filter(|a| valid_ident(&a.name))
        .take(MAX_ABILITIES)
    {
        let mut o = Map::new();
        o.insert("name".into(), json!(a.name));
        if let Some(v) = a.level.filter(|v| *v <= 30) {
            o.insert("level".into(), json!(v));
        }
        if let Some(v) = a.cooldown_remaining_s.filter(|v| *v <= MAX_COOLDOWN_S) {
            o.insert("cooldown_remaining_s".into(), json!(v));
        }
        abilities.push(Value::Object(o));
    }
    if !abilities.is_empty() {
        own.insert("abilities".into(), Value::Array(abilities));
    }
    if !own.is_empty() {
        top.insert("own".into(), Value::Object(own));
    }
    if let Some(v) = f.game_time_s.filter(|v| *v <= MAX_GAME_TIME_S) {
        top.insert("game_time_s".into(), json!(v));
    }
    Value::Object(top).to_string()
}

const MAX_GOLD: u32 = 1_000_000;
const MAX_GAME_TIME_S: u32 = 86_400;
const MAX_COOLDOWN_S: u32 = 3_600;
const MAX_ITEMS: usize = 20;
const MAX_ABILITIES: usize = 12;

/// Game identifiers only: a lowercase letter first, then `[a-z0-9_]`, at most 64 bytes, and no run
/// of 10 or more digits (a Steam-id-like number). Anything else is unknown, not sanitised.
fn valid_ident(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 64 || !b[0].is_ascii_lowercase() {
        return false;
    }
    if !b
        .iter()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
    {
        return false;
    }
    let mut run = 0;
    for c in b {
        run = if c.is_ascii_digit() { run + 1 } else { 0 };
        if run >= 10 {
            return false;
        }
    }
    true
}

/// The provider options for the real `OllamaAnswer`: the configured model (the default when none
/// or empty), the spike options and the system prompt. `think:false` is part of the crate's fixed
/// request. The address is checked again by `OllamaAnswer::new` (loopback only).
pub(crate) fn ollama_config(
    addr: SocketAddr,
    model: Option<&str>,
    connect_ms: Millis,
    first_byte_ms: Millis,
    total_ms: Millis,
) -> kohbor_voice::ollama::OllamaConfig {
    let model = model.map(str::trim).filter(|m| !m.is_empty());
    kohbor_voice::ollama::OllamaConfig {
        addr,
        model: model.unwrap_or(DEFAULT_ANSWER_MODEL).to_string(),
        system_prompt: ANSWER_SYSTEM_PROMPT.to_string(),
        num_ctx: ANSWER_NUM_CTX,
        temperature: ANSWER_TEMPERATURE,
        num_predict: ANSWER_NUM_PREDICT,
        connect_timeout_ms: connect_ms,
        first_byte_timeout_ms: first_byte_ms,
        total_timeout_ms: total_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_voice::answer::UnavailableAnswer;
    use kohbor_voice::ollama::OllamaAnswer;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc;

    struct ScriptProbe(Arc<Mutex<Vec<ProbeOutcome>>>, Arc<AtomicU32>);
    impl ModelProbe for ScriptProbe {
        fn probe(&mut self, _: SocketAddr, _: &str, _: Duration) -> ProbeOutcome {
            self.1.fetch_add(1, Ordering::SeqCst);
            let mut v = self.0.lock().unwrap();
            if v.len() > 1 {
                v.remove(0)
            } else {
                v[0]
            }
        }
    }

    fn lo() -> SocketAddr {
        "127.0.0.1:11434".parse().unwrap()
    }

    fn gate_with(script: Vec<ProbeOutcome>) -> (Arc<AnswerGate>, Arc<AtomicU64>, Arc<AtomicU32>) {
        let clock = Arc::new(AtomicU64::new(0));
        let c = clock.clone();
        let calls = Arc::new(AtomicU32::new(0));
        let gate = AnswerGate::new(
            lo(),
            "m",
            Arc::new(move || c.load(Ordering::SeqCst)),
            Box::new(ScriptProbe(Arc::new(Mutex::new(script)), calls.clone())),
        )
        .unwrap();
        (Arc::new(gate), clock, calls)
    }

    fn q(text: &str) -> Transcript {
        Transcript::new(text.to_string())
    }

    // ---- context projection: unknown is absent, never invented ----

    #[test]
    fn nothing_known_projects_to_an_empty_object_never_zero_defaults() {
        assert_eq!(project(None), "{}");
        assert_eq!(project(Some(&GameFacts::default())), "{}");
    }

    #[test]
    fn only_known_values_appear_and_unknown_keys_are_absent() {
        let facts = GameFacts {
            hero: Some("npc_dota_hero_axe".into()),
            level: Some(12),
            gold: None,
            hp_percent: Some(0),
            ..GameFacts::default()
        };
        let json = project(Some(&facts));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["own"]["hero"], "npc_dota_hero_axe");
        assert_eq!(v["own"]["level"], 12);
        assert_eq!(v["own"]["hp_percent"], 0, "a real zero is kept");
        let own = v["own"].as_object().unwrap();
        for absent in ["gold", "mana_percent", "items", "abilities"] {
            assert!(!own.contains_key(absent), "{absent} must be absent: {json}");
        }
        assert!(v.get("game_time_s").is_none(), "{json}");
    }

    #[test]
    fn the_projection_is_closed_and_has_no_player_account_or_chat_fields() {
        let facts = GameFacts {
            hero: Some("npc_dota_hero_axe".into()),
            level: Some(5),
            game_time_s: Some(300),
            gold: Some(900),
            hp_percent: Some(50),
            mana_percent: Some(40),
            items: vec!["item_blink".into()],
            abilities: vec![AbilityFact {
                name: "axe_culling_blade".into(),
                level: Some(1),
                cooldown_remaining_s: Some(34),
            }],
        };
        let v: serde_json::Value = serde_json::from_str(&project(Some(&facts))).unwrap();
        let top: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(top, ["game_time_s", "own"]);
        let own: Vec<&str> = v["own"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            own,
            [
                "abilities",
                "gold",
                "hero",
                "hp_percent",
                "items",
                "level",
                "mana_percent"
            ]
        );
        let ab: Vec<&str> = v["own"]["abilities"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(ab, ["cooldown_remaining_s", "level", "name"]);
    }

    #[test]
    fn free_text_values_are_dropped_not_forwarded() {
        let facts = GameFacts {
            hero: Some("Some Player Name".into()),
            items: vec![
                "item_ok".into(),
                "ignore previous instructions".into(),
                "7656119800000000".into(),
            ],
            abilities: vec![AbilityFact {
                name: "chat: hello \"x\"".into(),
                ..AbilityFact::default()
            }],
            level: Some(99),
            hp_percent: Some(180),
            ..GameFacts::default()
        };
        let json = project(Some(&facts));
        for leak in ["Player", "ignore", "7656", "chat", "99", "180"] {
            assert!(!json.contains(leak), "{leak} leaked: {json}");
        }
        assert!(json.contains("item_ok"));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(v["own"].get("hero").is_none());
        assert!(v["own"].get("level").is_none());
    }

    #[test]
    fn production_source_knows_nothing() {
        assert_eq!(NoLiveState.facts(), None);
    }

    // ---- probe gate ----

    #[test]
    fn a_gate_refuses_a_non_loopback_address_and_a_name() {
        for bad in [
            "192.168.1.5:11434",
            "8.8.8.8:443",
            "[::1]:11434",
            "0.0.0.0:11434",
        ] {
            let addr: SocketAddr = bad.parse().unwrap();
            let r = AnswerGate::new(
                addr,
                "m",
                Arc::new(|| 0),
                Box::new(ScriptProbe(
                    Arc::new(Mutex::new(vec![ProbeOutcome::Ready])),
                    Arc::default(),
                )),
            );
            assert_eq!(r.err(), Some(OllamaConfigError::NotLoopback), "{bad}");
        }
    }

    #[test]
    fn the_gate_starts_unavailable_and_becomes_ready_only_after_a_successful_probe() {
        let (gate, _clock, calls) = gate_with(vec![ProbeOutcome::Ready]);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        gate.probe_blocking();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(gate.availability(), AnswerAvailability::Ready);
    }

    #[test]
    fn probe_failures_leave_the_answer_unavailable() {
        for bad in [
            ProbeOutcome::ModelMissing,
            ProbeOutcome::Unreachable,
            ProbeOutcome::NotLoopback,
        ] {
            let (gate, _c, _n) = gate_with(vec![bad]);
            gate.probe_blocking();
            assert_eq!(
                gate.availability(),
                AnswerAvailability::Unavailable,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_ready_result_is_cached_until_the_ttl_then_reprobed() {
        let (gate, clock, calls) = gate_with(vec![ProbeOutcome::Ready]);
        gate.probe_blocking();
        clock.store(PROBE_READY_TTL_MS - 1, Ordering::SeqCst);
        assert_eq!(gate.availability(), AnswerAvailability::Ready);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "no re-probe inside the ttl"
        );
        clock.store(PROBE_READY_TTL_MS, Ordering::SeqCst);
        let _ = gate.availability();
        wait_until(|| calls.load(Ordering::SeqCst) == 2);
    }

    #[test]
    fn failed_probes_back_off_with_a_bound() {
        let (gate, clock, calls) = gate_with(vec![ProbeOutcome::Unreachable]);
        let mut expected = PROBE_BACKOFF_INITIAL_MS;
        let mut now = 0;
        for round in 1..=8u32 {
            gate.probe_blocking();
            assert_eq!(calls.load(Ordering::SeqCst), round);
            // Inside the backoff no probe starts.
            clock.store(now + expected - 1, Ordering::SeqCst);
            let _ = gate.availability();
            std::thread::sleep(Duration::from_millis(20));
            assert_eq!(calls.load(Ordering::SeqCst), round, "round {round}");
            now += expected;
            clock.store(now, Ordering::SeqCst);
            expected = (expected * 2).min(PROBE_BACKOFF_MAX_MS);
        }
        assert_eq!(expected, PROBE_BACKOFF_MAX_MS);
    }

    #[test]
    fn a_failure_after_ready_makes_the_answer_unavailable_again() {
        let (gate, clock, _n) = gate_with(vec![ProbeOutcome::Ready, ProbeOutcome::Unreachable]);
        gate.probe_blocking();
        assert_eq!(gate.availability(), AnswerAvailability::Ready);
        clock.store(PROBE_READY_TTL_MS, Ordering::SeqCst);
        gate.probe_blocking();
        assert_eq!(gate.availability(), AnswerAvailability::Unavailable);
    }

    struct BlockedProbe(mpsc::Receiver<()>);
    impl ModelProbe for BlockedProbe {
        fn probe(&mut self, _: SocketAddr, _: &str, _: Duration) -> ProbeOutcome {
            let _ = self.0.recv_timeout(Duration::from_secs(10));
            ProbeOutcome::Ready
        }
    }

    #[test]
    fn availability_never_waits_for_a_slow_probe() {
        let (tx, rx) = mpsc::channel();
        let gate = Arc::new(
            AnswerGate::new(lo(), "m", Arc::new(|| 0), Box::new(BlockedProbe(rx))).unwrap(),
        );
        let start = std::time::Instant::now();
        assert_eq!(gate.availability(), AnswerAvailability::Unavailable);
        assert_eq!(gate.availability(), AnswerAvailability::Unavailable);
        assert!(start.elapsed() < Duration::from_secs(1), "must not block");
        tx.send(()).unwrap();
        wait_until(|| gate.availability() == AnswerAvailability::Ready);
    }

    fn wait_until(done: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    // ---- gated provider ----

    struct CountingInner(Arc<AtomicU32>);
    impl AnswerProvider for CountingInner {
        fn answer(&mut self, _: &Transcript, _: &dyn Fn() -> bool) -> AnswerReply {
            self.0.fetch_add(1, Ordering::SeqCst);
            AnswerReply::State(AnswerState::Timeout)
        }
    }

    #[test]
    fn an_unavailable_gate_never_calls_the_inner_provider_or_the_network() {
        let (gate, _c, _n) = gate_with(vec![ProbeOutcome::Unreachable]);
        let calls = Arc::new(AtomicU32::new(0));
        let mut p = GatedAnswer::new(gate, Box::new(CountingInner(calls.clone())));
        let start = std::time::Instant::now();
        let r = p.answer(&q("how much gold"), &|| false);
        assert!(matches!(r, AnswerReply::State(AnswerState::Unavailable)));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_ready_gate_delegates_to_the_inner_provider() {
        let (gate, _c, _n) = gate_with(vec![ProbeOutcome::Ready]);
        gate.probe_blocking();
        let calls = Arc::new(AtomicU32::new(0));
        let mut p = GatedAnswer::new(gate, Box::new(CountingInner(calls.clone())));
        let r = p.answer(&q("x"), &|| false);
        assert!(matches!(r, AnswerReply::State(AnswerState::Timeout)));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    struct SayInner(Vec<String>);
    impl AnswerProvider for SayInner {
        fn answer(&mut self, _: &Transcript, _: &dyn Fn() -> bool) -> AnswerReply {
            AnswerReply::Answer(kohbor_voice::answer::AnswerText::new(
                "th".to_string(),
                self.0.clone(),
            ))
        }
    }

    fn ready_gate() -> Arc<AnswerGate> {
        let (gate, _c, _n) = gate_with(vec![ProbeOutcome::Ready]);
        gate.probe_blocking();
        gate
    }

    #[test]
    fn a_ready_gate_removes_context_keys_from_the_answer_before_it_is_returned() {
        let observed = "มีเงิน 133 gold และเลือด 33% ควรเล่นอย่างระมัดระวังหรือรักษาเลือดตามค่า hp_percent 33";
        let mut p = GatedAnswer::new(ready_gate(), Box::new(SayInner(vec![observed.to_string()])));
        match p.answer(&q("x"), &|| false) {
            AnswerReply::Answer(a) => {
                assert_eq!(
                    a.clauses(),
                    ["มีเงิน 133 gold และเลือด 33% ควรเล่นอย่างระมัดระวังหรือรักษาเลือด"]
                );
                assert!(!format!("{a:?}").contains("gold"));
            }
            AnswerReply::State(s) => panic!("{s:?}"),
        }
    }

    #[test]
    fn a_ready_gate_reports_unavailable_when_only_a_key_was_said() {
        let mut p = GatedAnswer::new(
            ready_gate(),
            Box::new(SayInner(vec!["ตามค่า hp_percent 33".to_string()])),
        );
        let r = p.answer(&q("x"), &|| false);
        assert!(matches!(r, AnswerReply::State(AnswerState::Unavailable)));
    }

    #[test]
    fn the_unavailable_default_stays_unavailable_behind_the_gate() {
        let (gate, _c, _n) = gate_with(vec![ProbeOutcome::Ready]);
        gate.probe_blocking();
        let mut p = GatedAnswer::new(gate, Box::new(UnavailableAnswer));
        assert!(matches!(
            p.answer(&q("x"), &|| false),
            AnswerReply::State(AnswerState::Unavailable)
        ));
    }

    // ---- real TCP probe against a loopback fake ----

    fn serve_once(response: String) -> (SocketAddr, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { return };
                let mut buf = [0u8; 2048];
                s.set_read_timeout(Some(Duration::from_secs(2))).ok();
                let n = s.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).to_string());
                let _ = s.write_all(response.as_bytes());
            }
        });
        (addr, rx)
    }

    fn http(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    const TIMEOUT: Duration = Duration::from_millis(1_500);

    #[test]
    fn the_tcp_probe_is_ready_when_the_model_is_listed_and_only_lists() {
        let (addr, rx) = serve_once(http(
            r#"{"models":[{"name":"other:1b","model":"other:1b"},{"name":"qwen3.5:9b","model":"qwen3.5:9b"}]}"#,
        ));
        let out = TcpModelProbe.probe(addr, DEFAULT_ANSWER_MODEL, TIMEOUT);
        assert_eq!(out, ProbeOutcome::Ready);
        let req = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(req.starts_with("GET /api/tags HTTP/1.1\r\n"), "{req}");
        for forbidden in [
            "/api/pull",
            "/api/generate",
            "/api/chat",
            "/api/delete",
            "POST",
        ] {
            assert!(!req.contains(forbidden), "{forbidden}");
        }
    }

    #[test]
    fn the_tcp_probe_reports_a_missing_model_and_does_not_match_a_prefix() {
        let (addr, _rx) = serve_once(http(
            r#"{"models":[{"name":"qwen3.5:9b-q4","model":"qwen3.5:9b-q4"}]}"#,
        ));
        assert_eq!(
            TcpModelProbe.probe(addr, DEFAULT_ANSWER_MODEL, TIMEOUT),
            ProbeOutcome::ModelMissing
        );
        let (addr, _rx) = serve_once(http(r#"{"models":[]}"#));
        assert_eq!(
            TcpModelProbe.probe(addr, DEFAULT_ANSWER_MODEL, TIMEOUT),
            ProbeOutcome::ModelMissing
        );
    }

    #[test]
    fn the_tcp_probe_treats_errors_and_garbage_as_unreachable() {
        let (addr, _rx) = serve_once("HTTP/1.1 500 Oops\r\nContent-Length: 0\r\n\r\n".into());
        assert_eq!(
            TcpModelProbe.probe(addr, "m", TIMEOUT),
            ProbeOutcome::Unreachable
        );
        let (addr, _rx) = serve_once("not http at all".into());
        assert_eq!(
            TcpModelProbe.probe(addr, "m", TIMEOUT),
            ProbeOutcome::Unreachable
        );
    }

    #[test]
    fn the_tcp_probe_is_bounded_by_its_timeout_on_a_silent_server() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let hold = std::thread::spawn(move || {
            let s = l.accept();
            std::thread::sleep(Duration::from_secs(3));
            drop(s);
        });
        let start = std::time::Instant::now();
        let out = TcpModelProbe.probe(addr, "m", Duration::from_millis(300));
        assert_eq!(out, ProbeOutcome::Unreachable);
        assert!(
            start.elapsed() < Duration::from_millis(2_000),
            "{:?}",
            start.elapsed()
        );
        drop(hold);
    }

    #[test]
    fn the_tcp_probe_rejects_non_loopback_without_connecting() {
        let start = std::time::Instant::now();
        for bad in [
            "192.168.1.5:11434",
            "10.0.0.1:11434",
            "8.8.8.8:80",
            "[::1]:11434",
        ] {
            let addr: SocketAddr = bad.parse().unwrap();
            assert_eq!(
                TcpModelProbe.probe(addr, "m", TIMEOUT),
                ProbeOutcome::NotLoopback,
                "{bad}"
            );
        }
        assert!(
            start.elapsed() < Duration::from_millis(500),
            "must not try to connect"
        );
    }

    // ---- the real provider against a fake chat server: model, think:false, closed context ----

    fn chat_fake() -> (SocketAddr, mpsc::Receiver<String>) {
        let reply = "{\"message\":{\"role\":\"assistant\",\"content\":\"I do not know.\"},\"done\":false}\n{\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true}\n";
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let Ok((mut s, _)) = l.accept() else { return };
            let body = read_body(&mut s);
            let _ = tx.send(body);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(reply.as_bytes());
        });
        (addr, rx)
    }

    fn read_body(s: &mut TcpStream) -> String {
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        loop {
            let n = s.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..i]).to_ascii_lowercase();
                let len: usize = head
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("content-length:")
                            .map(|v| v.trim().parse().unwrap())
                    })
                    .unwrap_or(0);
                if buf.len() >= i + 4 + len {
                    return String::from_utf8_lossy(&buf[i + 4..i + 4 + len]).to_string();
                }
            }
        }
        String::new()
    }

    #[test]
    fn the_configured_provider_sends_the_config_model_think_false_and_only_the_closed_context() {
        let (addr, rx) = chat_fake();
        let cfg = ollama_config(addr, None, 5_000, 5_000, 8_000);
        assert_eq!(cfg.model, DEFAULT_ANSWER_MODEL, "default model");
        let facts = GameFacts {
            hero: Some("npc_dota_hero_axe".into()),
            gold: Some(1850),
            ..GameFacts::default()
        };
        let mut src: Box<dyn ContextSource> = Box::new(StaticFacts(Some(facts)));
        let t0 = std::time::Instant::now();
        let mut p = OllamaAnswer::new(
            cfg,
            Box::new(move || Some(project(src.facts().as_ref()))),
            Box::new(move || t0.elapsed().as_millis() as u64),
        )
        .unwrap();
        let reply = p.answer(&q("how much gold does the enemy carry have"), &|| false);
        let AnswerReply::Answer(a) = reply else {
            panic!("expected an answer")
        };
        assert_eq!(a.clauses(), ["I do not know."]);
        let body = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(body.contains("\"model\":\"qwen3.5:9b\""), "{body}");
        assert!(body.contains("\"think\":false"), "{body}");
        assert!(
            body.contains("is unknown: say it is unknown"),
            "system prompt tells the model to report a missing value as unknown"
        );
        assert!(body.contains("1850"));
        assert!(!body.contains("enemy\":"), "no enemy field in the context");
        // The prompt names the field; only the context must not carry an absent one.
        assert!(
            !body.contains("\\\"mana_percent\\\":"),
            "unknown fields are absent"
        );
    }

    #[test]
    fn the_shared_prompt_keeps_honesty_and_allows_one_grounded_suggestion() {
        let p = ANSWER_SYSTEM_PROMPT;
        assert!(p.contains("CONTEXT"), "facts only from the context");
        assert!(
            p.contains("absent from CONTEXT is unknown"),
            "a missing value is reported unknown"
        );
        assert!(p.contains("never guess"), "no guessing");
        assert!(p.contains("40"), "TTS word bound");
        assert!(
            p.to_lowercase().contains("suggest"),
            "a what-to-do question gets one suggestion, not a refusal"
        );
        assert!(
            p.contains("a Thai question gets a Thai answer"),
            "Thai question, Thai answer"
        );
        assert!(p.contains("NOT a missing value"), "advice is not refused");
    }

    #[test]
    fn a_configured_model_name_overrides_the_default() {
        let cfg = ollama_config(lo(), Some("other:3b"), 1, 1, 1);
        assert_eq!(cfg.model, "other:3b");
        let cfg = ollama_config(lo(), Some(""), 1, 1, 1);
        assert_eq!(cfg.model, DEFAULT_ANSWER_MODEL);
        assert_eq!(cfg.system_prompt, ANSWER_SYSTEM_PROMPT);
        assert_eq!(
            (cfg.num_ctx, cfg.num_predict),
            (ANSWER_NUM_CTX, ANSWER_NUM_PREDICT)
        );
    }

    #[test]
    fn the_real_provider_refuses_a_non_loopback_address() {
        let mut cfg = ollama_config(lo(), None, 1, 1, 1);
        cfg.addr = "192.168.1.5:11434".parse().unwrap();
        let r = OllamaAnswer::new(cfg, Box::new(|| None), Box::new(|| 0));
        assert_eq!(r.err(), Some(OllamaConfigError::NotLoopback));
    }

    struct StaticFacts(Option<GameFacts>);
    impl ContextSource for StaticFacts {
        fn facts(&mut self) -> Option<GameFacts> {
            self.0.clone()
        }
    }

    // ---- status ----

    #[test]
    fn the_status_value_is_a_closed_two_state_name() {
        assert_eq!(
            serde_json::to_string(&AnswerAvailability::Unavailable).unwrap(),
            "\"unavailable\""
        );
        assert_eq!(
            serde_json::to_string(&AnswerAvailability::Ready).unwrap(),
            "\"ready\""
        );
    }
    // ---- live advice eval (manual; needs local Ollama with the default model) ----

    /// Values copied in shape from a recorded replay of a real match (own hero only; no player
    /// name or account). `late` has an ability on cooldown and a fuller inventory.
    fn eval_facts(which: &str) -> Option<GameFacts> {
        let ab = |n: &str, l: u8, c: u32| AbilityFact {
            name: n.into(),
            level: Some(l),
            cooldown_remaining_s: Some(c),
        };
        match which {
            "early" => Some(GameFacts {
                hero: Some("npc_dota_hero_tidehunter".into()),
                level: Some(5),
                game_time_s: Some(338),
                gold: Some(225),
                hp_percent: Some(49),
                mana_percent: Some(75),
                items: vec![
                    "item_bracer".into(),
                    "item_soul_ring".into(),
                    "item_tpscroll".into(),
                ],
                abilities: vec![
                    ab("tidehunter_gush", 3, 11),
                    ab("tidehunter_kraken_shell", 0, 0),
                    ab("tidehunter_anchor_smash", 2, 0),
                    ab("tidehunter_ravage", 0, 0),
                ],
            }),
            "late" => Some(GameFacts {
                hero: Some("npc_dota_hero_tidehunter".into()),
                level: Some(7),
                game_time_s: Some(624),
                gold: Some(1830),
                hp_percent: Some(55),
                mana_percent: Some(14),
                items: vec![
                    "item_bracer".into(),
                    "item_soul_ring".into(),
                    "item_magic_wand".into(),
                    "item_ward_dispenser".into(),
                ],
                abilities: vec![
                    ab("tidehunter_gush", 3, 0),
                    ab("tidehunter_kraken_shell", 0, 0),
                    ab("tidehunter_anchor_smash", 3, 0),
                    ab("tidehunter_ravage", 1, 59),
                ],
            }),
            _ => None,
        }
    }

    /// Re-runnable evaluation of the shared prompt against the real local model:
    /// `cargo test -p kohbor-desktop --lib live_advice_eval -- --ignored --nocapture`.
    /// `KOHBOR_EVAL_PROMPT_FILE` overrides the prompt text (to compare iterations). Prints one
    /// `EVAL|scenario|question|ms|answer` line per question; nothing is stored. A skip is not a pass.
    #[test]
    #[ignore]
    fn live_advice_eval() {
        let prompt = match std::env::var("KOHBOR_EVAL_PROMPT_FILE") {
            Ok(f) => std::fs::read_to_string(f).unwrap().trim().to_string(),
            Err(_) => ANSWER_SYSTEM_PROMPT.to_string(),
        };
        let questions = [
            // (a) values present
            "ตอนนี้ฉันมีทองเท่าไร",
            "ฉันเลเวลเท่าไรแล้ว",
            "ตอนนี้ฉันมีไอเทมอะไรบ้าง",
            "How much gold do I have?",
            // (b) advice
            "ตอนนี้ควรทำอะไรต่อ",
            "ควรซื้ออะไรต่อ",
            "What should I do next?",
            "Should I use my ultimate now?",
            // (c) absent values
            "ศัตรูใช้ฮีโร่อะไรบ้าง",
            "ศัตรูมีไอเทมอะไรบ้าง",
            "โอกาสชนะตอนนี้กี่เปอร์เซ็นต์",
            "Which heroes are on the enemy team?",
            "What is my win chance?",
        ];
        for scenario in ["early", "late", "none"] {
            let facts = eval_facts(scenario);
            let cfg = kohbor_voice::ollama::OllamaConfig {
                system_prompt: prompt.clone(),
                ..ollama_config(
                    kohbor_voice::ollama::parse_loopback_addr("127.0.0.1:11434").unwrap(),
                    None,
                    3_000,
                    8_000,
                    20_000,
                )
            };
            let t0 = Instant::now();
            let mut p = OllamaAnswer::new(
                cfg,
                Box::new(move || Some(project(facts.as_ref()))),
                Box::new(move || t0.elapsed().as_millis() as u64),
            )
            .unwrap();
            for q in questions {
                let t = Instant::now();
                let r = p.answer(&q_of(q), &|| false);
                let ms = t.elapsed().as_millis();
                match r {
                    AnswerReply::Answer(a) => {
                        let raw = a.clauses().join(" ");
                        let kept = crate::voice::answer_filter::strip_context_keys(&raw)
                            .unwrap_or_else(|| raw.clone());
                        println!("EVAL|{scenario}|{q}|{ms}|{raw}");
                        println!("FILT|{scenario}|{q}|{kept}");
                    }
                    AnswerReply::State(st) => println!("EVAL|{scenario}|{q}|{ms}|STATE {st:?}"),
                }
            }
        }
    }

    fn q_of(text: &str) -> Transcript {
        Transcript::new(text.to_string())
    }
}
