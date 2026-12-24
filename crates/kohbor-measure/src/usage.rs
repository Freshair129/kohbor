//! P-USAGE: how much the app is used (days, run length, time per page, modules on or off, AI totals).
//!
//! The closed list lives in `docs/data/measure-usage-events.json`; `supabase/functions/measure-usage` checks the
//! same list on the server. Consent, the send gate, the queue, revoke and delete are the shared engine.
//!
//! [`UsageCollector`] is the only way the app counts anything: while the purpose is off nothing is counted, so
//! nothing gathered before consent can be sent later, and switching off throws the running counts away.
//! No key codes, pointer positions, typed text, match or hardware data: the types cannot carry them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::engine::{random_installation_id, Limits, Measure, Persisted, RecordOutcome, Rules};
use crate::retention::RetentionCheck;
use crate::spec::{
    check_envelope_head, exact_keys, is_installation_id, is_time, is_version, object, str_in,
    utc_minute, validate_control_for, Channel, DropReason,
};

pub const USAGE_PURPOSE: &str = "P-USAGE";
/// Raised when a field, the recipient or the retention of P-USAGE changes.
pub const USAGE_CONSENT_VERSION: u32 = 1;

pub const USAGE_RULES: Rules = Rules {
    purpose: USAGE_PURPOSE,
    consent_version: USAGE_CONSENT_VERSION,
    validate_event: validate_usage_payload,
    validate_control: validate_usage_control_body,
};

/// Ids of countable controls and priced models. Empty until the app ships those lists.
const CONTROLS: [&str; 0] = [];
const MODELS: [&str; 0] = [];

const MINUTES_MAX: u64 = 1440;
const SECONDS_MAX: u64 = 86_400;
const CONTROL_IDS_MAX: usize = 100;
const CONTROL_COUNT_MAX: u64 = 9999;
const COUNT_MAX: u64 = 100_000;
const TOKENS_MAX: u64 = 10_000_000_000;
const COST_MAX: u64 = 1_000_000_000_000_000;
const MS_MAX: u64 = 3_600_000;
const DURATION_MIN_CALLS: u64 = 5;

macro_rules! names {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $(#[serde(rename = $text)] $variant),+ }
        impl $name {
            pub const ALL: &'static [&'static str] = &[$($text),+];
            pub fn as_str(self) -> &'static str { match self { $(Self::$variant => $text),+ } }
        }
    };
}

names!(Page {
    Overview => "overview", Live => "live", Packs => "packs", Insights => "insights", Gamedata => "gamedata",
    Store => "store", Status => "status", Logs => "logs", Settings => "settings", Account => "account",
    Overlay => "overlay"
});
names!(Module {
    AudioAlerts => "audio_alerts", Packs => "packs", Account => "account", Gsi => "gsi",
    Analytics => "analytics", Gamedata => "gamedata", CaptureVision => "capture_vision",
    OverlayUi => "overlay_ui", Voice => "voice", Measure => "measure", Update => "update"
});
names!(AiRoute { ByokCloud => "byok_cloud", ByokLoopback => "byok_loopback" });
names!(AiProvider {
    Anthropic => "anthropic", Openai => "openai", Openrouter => "openrouter", Gemini => "gemini",
    Grok => "grok", Deepseek => "deepseek", Qwen => "qwen", Ollama => "ollama", Litellm => "litellm",
    Custom => "custom"
});
names!(AiTool {
    GetDeaths => "get_deaths", GetHeroCard => "get_hero_card", GetHeroSeries => "get_hero_series",
    GetItems => "get_items", GetLane => "get_lane", GetObjectives => "get_objectives",
    GetPhaseStats => "get_phase_stats", GetTeamfight => "get_teamfight", WriteNote => "write_note"
});

const SURFACE: &str = "analytics_chat";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageContext {
    pub app_version: String,
    pub channel: Channel,
}

/// One day of AI use for one route, provider and model. `None` means unknown, never zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiUsageDay {
    pub day: String,
    pub route: AiRoute,
    pub provider: AiProvider,
    pub actions: u64,
    pub calls: u64,
    pub calls_failed: u64,
    pub calls_cancelled: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub cost_nano_usd: Option<u64>,
    pub cost_complete: bool,
    pub digest_tokens_est: Option<u64>,
    pub history_tokens_est: Option<u64>,
    pub tool_calls: BTreeMap<AiTool, u64>,
    /// (median, p95); only with at least five calls.
    pub duration_ms: Option<(u64, u64)>,
    pub first_byte_ms_median: Option<u64>,
    pub prompt_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageData {
    ActiveDay {
        day: String,
    },
    AppRun {
        minutes: u64,
    },
    FirstRun {
        day: String,
    },
    PageDay {
        day: String,
        page: Page,
        seconds: u64,
    },
    ModuleDay {
        day: String,
        modules: BTreeMap<Module, bool>,
    },
    AiUsageDay(Box<AiUsageDay>),
}

impl UsageData {
    fn event_name(&self) -> &'static str {
        match self {
            Self::ActiveDay { .. } => "active_day",
            Self::AppRun { .. } => "app_run",
            Self::FirstRun { .. } => "first_run",
            Self::PageDay { .. } => "page_day",
            Self::ModuleDay { .. } => "module_day",
            Self::AiUsageDay(_) => "ai_usage_day",
        }
    }

    fn json(&self) -> Value {
        match self {
            Self::ActiveDay { day } | Self::FirstRun { day } => json!({ "day": day }),
            Self::AppRun { minutes } => json!({ "minutes": minutes }),
            // No control registry yet: the map stays empty.
            Self::PageDay { day, page, seconds } => {
                json!({ "day": day, "page": page.as_str(), "seconds": seconds, "controls": {} })
            }
            Self::ModuleDay { day, modules } => {
                let modules: Map<String, Value> = modules
                    .iter()
                    .map(|(m, on)| (m.as_str().to_owned(), json!(if *on { "on" } else { "off" })))
                    .collect();
                json!({ "day": day, "modules": modules })
            }
            Self::AiUsageDay(a) => {
                let tools: Map<String, Value> = a
                    .tool_calls
                    .iter()
                    .map(|(t, n)| (t.as_str().to_owned(), json!(n)))
                    .collect();
                json!({
                    "day": a.day, "surface": SURFACE, "route": a.route.as_str(),
                    "provider": a.provider.as_str(), "model": "other",
                    "actions": a.actions, "calls": a.calls, "calls_failed": a.calls_failed,
                    "calls_cancelled": a.calls_cancelled, "input_tokens": a.input_tokens,
                    "output_tokens": a.output_tokens, "cache_read_tokens": a.cache_read_tokens,
                    "cache_write_tokens": a.cache_write_tokens, "reasoning_tokens": a.reasoning_tokens,
                    "cost_nano_usd": a.cost_nano_usd, "cost_complete": a.cost_complete,
                    "digest_tokens_est": a.digest_tokens_est, "history_tokens_est": a.history_tokens_est,
                    "tool_calls": tools,
                    "duration_ms": a.duration_ms.map(|(median, p95)| json!({ "median": median, "p95": p95 })),
                    "first_byte_ms_median": a.first_byte_ms_median, "prompt_version": a.prompt_version,
                })
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageEvent {
    pub context: UsageContext,
    pub data: UsageData,
}

/// `YYYY-MM-DD` of a Unix time, UTC.
pub fn utc_day(epoch_secs: u64) -> String {
    utc_minute(epoch_secs)[..10].to_owned()
}

pub fn build_usage_payload(
    event: &UsageEvent,
    time: &str,
    installation_id: &str,
    consent_version: u32,
) -> Result<String, DropReason> {
    if !is_installation_id(installation_id) {
        return Err(DropReason::BadInstallationId);
    }
    if !is_time(time) {
        return Err(DropReason::BadTime);
    }
    let body = json!({
        "event": event.data.event_name(),
        "time": time,
        "installation_id": installation_id,
        "consent_version": consent_version,
        "context": { "app_version": event.context.app_version, "channel": event.context.channel.as_str() },
        "data": event.data.json(),
    })
    .to_string();
    validate_usage_payload(&body)?;
    Ok(body)
}

fn is_day(v: &Value) -> bool {
    let Some(text) = v.as_str() else { return false };
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    if ![0, 1, 2, 3, 5, 6, 8, 9]
        .iter()
        .all(|&i| b[i].is_ascii_digit())
    {
        return false;
    }
    let num = |range: std::ops::Range<usize>| text[range].parse::<u32>().unwrap_or(0);
    let (y, m, d) = (num(0..4), num(5..7), num(8..10));
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    d >= 1 && d <= last
}

fn int(v: &Value, name: &'static str, min: u64, max: u64) -> Result<u64, DropReason> {
    let n = v.as_u64().ok_or(DropReason::WrongType(name))?;
    if n >= min && n <= max {
        Ok(n)
    } else {
        Err(DropReason::BadValue(name))
    }
}

fn int_or_null(v: &Value, name: &'static str, max: u64) -> Result<(), DropReason> {
    if v.is_null() {
        Ok(())
    } else {
        int(v, name, 0, max).map(drop)
    }
}

/// An object whose keys are all in `keys` and whose values are integers in range.
fn count_map(
    v: &Value,
    name: &'static str,
    keys: &[&str],
    max_keys: usize,
    min: u64,
    max: u64,
) -> Result<(), DropReason> {
    let map = object(v, name)?;
    if map.len() > max_keys {
        return Err(DropReason::BadValue(name));
    }
    for (key, n) in map {
        if !keys.contains(&key.as_str()) {
            return Err(DropReason::UnknownField(key.clone()));
        }
        int(n, name, min, max)?;
    }
    Ok(())
}

const AI_KEYS: [&str; 22] = [
    "day",
    "surface",
    "route",
    "provider",
    "model",
    "actions",
    "calls",
    "calls_failed",
    "calls_cancelled",
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_write_tokens",
    "reasoning_tokens",
    "cost_nano_usd",
    "cost_complete",
    "digest_tokens_est",
    "history_tokens_est",
    "tool_calls",
    "duration_ms",
    "first_byte_ms_median",
    "prompt_version",
];

fn check_ai(d: &Map<String, Value>) -> Result<(), DropReason> {
    exact_keys(d, &AI_KEYS)?;
    str_in(d, "surface", &[SURFACE])?;
    str_in(d, "route", AiRoute::ALL)?;
    str_in(d, "provider", AiProvider::ALL)?;
    let model = d["model"].as_str().ok_or(DropReason::WrongType("model"))?;
    if model != "other" && !MODELS.contains(&model) {
        return Err(DropReason::BadValue("model"));
    }
    int(&d["actions"], "actions", 0, COUNT_MAX)?;
    let calls = int(&d["calls"], "calls", 0, COUNT_MAX)?;
    let failed = int(&d["calls_failed"], "calls_failed", 0, COUNT_MAX)?;
    let cancelled = int(&d["calls_cancelled"], "calls_cancelled", 0, COUNT_MAX)?;
    if failed + cancelled > calls {
        return Err(DropReason::BadValue("calls"));
    }
    for name in [
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
        "digest_tokens_est",
        "history_tokens_est",
    ] {
        int_or_null(&d[name], name, TOKENS_MAX)?;
    }
    int_or_null(&d["cost_nano_usd"], "cost_nano_usd", COST_MAX)?;
    if !d["cost_complete"].is_boolean() {
        return Err(DropReason::WrongType("cost_complete"));
    }
    count_map(
        &d["tool_calls"],
        "tool_calls",
        AiTool::ALL,
        AiTool::ALL.len(),
        0,
        COUNT_MAX,
    )?;
    if !d["duration_ms"].is_null() {
        let s = object(&d["duration_ms"], "duration_ms")?;
        exact_keys(s, &["median", "p95"])?;
        let median = int(&s["median"], "duration_ms", 0, MS_MAX)?;
        int(&s["p95"], "duration_ms", median, MS_MAX)?;
        if calls < DURATION_MIN_CALLS {
            return Err(DropReason::BadValue("duration_ms"));
        }
    }
    int_or_null(&d["first_byte_ms_median"], "first_byte_ms_median", MS_MAX)?;
    let prompt = d["prompt_version"]
        .as_str()
        .ok_or(DropReason::WrongType("prompt_version"))?;
    let ok = (1..=32).contains(&prompt.len())
        && prompt
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if ok {
        Ok(())
    } else {
        Err(DropReason::BadValue("prompt_version"))
    }
}

/// Closed-list validation of one P-USAGE event body. Any unknown field drops the whole event.
pub fn validate_usage_payload(body: &str) -> Result<(), DropReason> {
    let v: Value = serde_json::from_str(body).map_err(|_| DropReason::NotJson)?;
    let m = object(&v, "body")?;
    exact_keys(
        m,
        &[
            "event",
            "time",
            "installation_id",
            "consent_version",
            "context",
            "data",
        ],
    )?;
    check_envelope_head(m)?;
    int(&m["consent_version"], "consent_version", 1, 1_000_000)?;
    let ctx = object(&m["context"], "context")?;
    exact_keys(ctx, &["app_version", "channel"])?;
    let version = ctx["app_version"]
        .as_str()
        .ok_or(DropReason::WrongType("app_version"))?;
    if !is_version(version) {
        return Err(DropReason::BadVersion);
    }
    str_in(ctx, "channel", Channel::ALL)?;
    let d = object(&m["data"], "data")?;
    let event = m["event"].as_str().ok_or(DropReason::WrongType("event"))?;
    let day = |d: &Map<String, Value>| {
        if is_day(&d["day"]) {
            Ok(())
        } else {
            Err(DropReason::BadValue("day"))
        }
    };
    match event {
        "active_day" | "first_run" => {
            exact_keys(d, &["day"])?;
            day(d)
        }
        "app_run" => {
            exact_keys(d, &["minutes"])?;
            int(&d["minutes"], "minutes", 1, MINUTES_MAX).map(drop)
        }
        "page_day" => {
            exact_keys(d, &["day", "page", "seconds", "controls"])?;
            day(d)?;
            str_in(d, "page", Page::ALL)?;
            int(&d["seconds"], "seconds", 1, SECONDS_MAX)?;
            count_map(
                &d["controls"],
                "controls",
                &CONTROLS,
                CONTROL_IDS_MAX,
                1,
                CONTROL_COUNT_MAX,
            )
        }
        "module_day" => {
            exact_keys(d, &["day", "modules"])?;
            day(d)?;
            let modules = object(&d["modules"], "modules")?;
            for (key, state) in modules {
                if !Module::ALL.contains(&key.as_str()) {
                    return Err(DropReason::UnknownField(key.clone()));
                }
                if !matches!(state.as_str(), Some("on" | "off")) {
                    return Err(DropReason::BadValue("modules"));
                }
            }
            Ok(())
        }
        "ai_usage_day" => {
            check_ai(d)?;
            day(d)
        }
        _ => Err(DropReason::BadValue("event")),
    }
}

pub fn validate_usage_control_body(body: &str) -> Result<(), DropReason> {
    validate_control_for(body, USAGE_PURPOSE)
}

/// The running counts of one UTC day and of the current run. The host stores it as JSON between runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageTally {
    day: String,
    /// The version that did the counting, so a day reported after an update keeps its own version.
    app_version: String,
    page_seconds: BTreeMap<Page, u64>,
    modules: BTreeMap<Module, bool>,
    run_seconds: u64,
    active_reported: String,
    first_run_reported: bool,
}

impl UsageTally {
    /// Missing or corrupt input is an empty tally.
    pub fn load(json: Option<&str>) -> Self {
        json.and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("tally serialises")
    }
}

/// The P-USAGE engine and its tally. Every counting method does nothing while the purpose is off.
pub struct UsageCollector {
    measure: Measure,
    tally: UsageTally,
    context: UsageContext,
}

impl UsageCollector {
    pub fn open(
        stored_state: Option<&str>,
        stored_tally: Option<&str>,
        context: UsageContext,
        retention: Option<RetentionCheck>,
    ) -> Self {
        let persisted = Persisted::load_for(&USAGE_RULES, stored_state, random_installation_id);
        let measure = Measure::with_rules(
            USAGE_RULES,
            persisted,
            Limits::default(),
            retention,
            Box::new(random_installation_id),
        );
        let tally = if measure.is_on() {
            UsageTally::load(stored_tally)
        } else {
            UsageTally::default()
        };
        Self {
            measure,
            tally,
            context,
        }
    }

    /// Consent, sending and the sent-log. Use [`Self::revoke`] to switch off, so the counts go too.
    pub fn engine(&mut self) -> &mut Measure {
        &mut self.measure
    }

    pub fn tally(&self) -> &UsageTally {
        &self.tally
    }

    pub fn revoke(&mut self, delete: bool, now_secs: u64) {
        self.measure.revoke(delete, now_secs);
        // `first_run` stays reported for the same id; a deleted id starts over.
        let first_run_reported = self.tally.first_run_reported && !delete;
        self.tally = UsageTally {
            first_run_reported,
            ..UsageTally::default()
        };
    }

    /// Call once at start, after consent. Reports the previous run's length and, when the host knows this is
    /// the first start ever on this PC, the first-run day. An unknown first start is not guessed.
    pub fn start_run(&mut self, now_secs: u64, first_ever: bool) {
        if !self.measure.is_on() {
            return;
        }
        let minutes = (self.tally.run_seconds / 60).min(MINUTES_MAX);
        self.tally.run_seconds = 0;
        if minutes > 0 {
            let version = self.tally.app_version.clone();
            self.emit(Some(version), UsageData::AppRun { minutes }, now_secs);
        }
        self.roll(now_secs);
        if first_ever && !self.tally.first_run_reported {
            let day = utc_day(now_secs);
            let outcome = self.emit(None, UsageData::FirstRun { day }, now_secs);
            self.tally.first_run_reported = outcome == Some(RecordOutcome::Queued);
        }
    }

    /// The app has been running for `seconds` more.
    pub fn add_run_seconds(&mut self, seconds: u64, now_secs: u64) {
        if !self.measure.is_on() {
            return;
        }
        self.roll(now_secs);
        self.tally.run_seconds = self.tally.run_seconds.saturating_add(seconds);
    }

    /// `page` has been in front for `seconds` more.
    pub fn add_page_seconds(&mut self, page: Page, seconds: u64, now_secs: u64) {
        if !self.measure.is_on() || seconds == 0 {
            return;
        }
        self.roll(now_secs);
        let total = self.tally.page_seconds.entry(page).or_insert(0);
        *total = total.saturating_add(seconds).min(SECONDS_MAX);
    }

    pub fn set_module(&mut self, module: Module, on: bool, now_secs: u64) {
        if !self.measure.is_on() {
            return;
        }
        self.roll(now_secs);
        self.tally.modules.insert(module, on);
    }

    pub fn record_ai_day(&mut self, day: AiUsageDay, now_secs: u64) -> Option<RecordOutcome> {
        self.emit(None, UsageData::AiUsageDay(Box::new(day)), now_secs)
    }

    /// Closes a finished day into its events and marks the current day active. A clock that went back does
    /// not reopen a day.
    pub fn roll(&mut self, now_secs: u64) {
        if !self.measure.is_on() {
            return;
        }
        let today = utc_day(now_secs);
        if self.tally.day < today {
            if !self.tally.day.is_empty() {
                let day = std::mem::replace(&mut self.tally.day, today.clone());
                let version = self.tally.app_version.clone();
                for (page, seconds) in std::mem::take(&mut self.tally.page_seconds) {
                    let data = UsageData::PageDay {
                        day: day.clone(),
                        page,
                        seconds,
                    };
                    self.emit(Some(version.clone()), data, now_secs);
                }
                if !self.tally.modules.is_empty() {
                    let data = UsageData::ModuleDay {
                        day,
                        modules: self.tally.modules.clone(),
                    };
                    self.emit(Some(version), data, now_secs);
                }
            }
            self.tally.day = today.clone();
            self.tally.app_version = self.context.app_version.clone();
        }
        if self.tally.active_reported < today {
            let data = UsageData::ActiveDay { day: today.clone() };
            if self.emit(None, data, now_secs) == Some(RecordOutcome::Queued) {
                self.tally.active_reported = today;
            }
        }
    }

    fn emit(
        &mut self,
        app_version: Option<String>,
        data: UsageData,
        now_secs: u64,
    ) -> Option<RecordOutcome> {
        let mut context = self.context.clone();
        if let Some(version) = app_version {
            context.app_version = version;
        }
        let event = UsageEvent { context, data };
        Some(self.measure.record_with(now_secs, |time, id, version| {
            build_usage_payload(&event, time, id, version)
        }))
    }
}
