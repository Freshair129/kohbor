//! The closed P-HEALTH projection and its validation (MEASURE-002).
//!
//! `build_payload` is a purpose-built projection: it writes each allowed field by name from typed values and
//! never serialises a bigger object. `validate_payload` is the independent closed-list check: an unknown key,
//! a missing key or a wrong type anywhere rejects the whole event.

use serde_json::{json, Map, Value};

pub const PURPOSE: &str = "P-HEALTH";
/// Raised when the purpose, a field, the recipient, a vendor category or the retention changes (MEASURE-001).
pub const CONSENT_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropReason {
    BadVersion,
    BadValue(&'static str),
    NotJson,
    UnknownField(String),
    MissingField(&'static str),
    WrongType(&'static str),
    BadInstallationId,
    BadTime,
}

macro_rules! closed_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &'static [&'static str] = &[$($text),+];
            pub fn as_str(self) -> &'static str { match self { $(Self::$variant => $text),+ } }
        }
    };
}

closed_enum!(Channel { Stable => "stable", Alpha => "alpha", Lab => "lab" });
closed_enum!(GpuVendor { Nvidia => "nvidia", Amd => "amd", Intel => "intel", Other => "other", Unknown => "unknown" });
closed_enum!(GpuTier { Low => "low", Mid => "mid", High => "high", Unknown => "unknown" });
closed_enum!(RamBucket { Le8 => "le8", R8To16 => "8_16", R16To32 => "16_32", Gt32 => "gt32", Unknown => "unknown" });
closed_enum!(ScreenBucket { Hd => "hd", Fhd => "fhd", Qhd => "qhd", Uhd => "uhd", Other => "other", Unknown => "unknown" });
closed_enum!(CrashModule {
    Host => "host", Overlay => "overlay", Audio => "audio", Gsi => "gsi", Detection => "detection",
    Capture => "capture", Update => "update", Account => "account", Other => "other"
});
closed_enum!(FailureArea { GsiConnect => "gsi_connect", Detection => "detection", Update => "update" });

// Closed code lists (F9). Only these values may leave the PC; the list lives in
// `docs/data/measure-health-events.json` and the Edge Function enforces the same one. A code outside the list
// drops the whole event, so a path, a name or a sentence cannot be carried as a "code".
closed_enum!(CrashCode { Panic3 => "panic_3" });
closed_enum!(FailureReason {
    Timeout => "timeout",
    GsiTimeout3 => "gsi_timeout_3",
    GsiSecretUnavailable => "gsi_secret_unavailable",
    GsiPortUnavailable => "gsi_port_unavailable",
    GsiPortExhausted => "gsi_port_exhausted",
    GsiGameNotFound => "gsi_game_not_found",
    GsiConfigWriteFailed => "gsi_config_write_failed",
    GsiConfigConflict => "gsi_config_conflict",
    UpdateNetwork => "update_network",
    UpdateSignature => "update_signature",
    UpdateBackendUnavailable => "update_backend_unavailable",
    UpdateBadResponse => "update_bad_response",
});

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stat {
    pub median: f64,
    pub p95: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    pub app_version: String,
    pub windows_build: u32,
    pub channel: Channel,
    pub gpu_vendor: GpuVendor,
    pub gpu_tier: GpuTier,
    pub ram_bucket: RamBucket,
    pub screen_bucket: ScreenBucket,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HealthData {
    Crash {
        module: CrashModule,
        code: CrashCode,
    },
    Failure {
        area: FailureArea,
        reason: FailureReason,
    },
    PerfSession {
        cpu_pct: Stat,
        ram_mb: Stat,
        frame_ms: Stat,
        detect_ms: Stat,
    },
}

impl HealthData {
    fn event_name(&self) -> &'static str {
        match self {
            Self::Crash { .. } => "crash",
            Self::Failure { .. } => "failure",
            Self::PerfSession { .. } => "perf_session",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HealthEvent {
    pub context: Context,
    pub data: HealthData,
}

pub(crate) const CONTEXT_KEYS: [&str; 7] = [
    "app_version",
    "windows_build",
    "channel",
    "gpu_vendor",
    "gpu_tier",
    "ram_bucket",
    "screen_bucket",
];
const ENVELOPE_KEYS: [&str; 6] = [
    "event",
    "time",
    "installation_id",
    "consent_version",
    "context",
    "data",
];
const PERF_KEYS: [(&str, f64); 4] = [
    ("cpu_pct", 1000.0),
    ("ram_mb", 262144.0),
    ("frame_ms", 10000.0),
    ("detect_ms", 60000.0),
];

/// `YYYY-MM-DDTHH:MMZ` for a Unix time in seconds (proleptic Gregorian, UTC, seconds dropped).
pub fn utc_minute(epoch_secs: u64) -> String {
    let days = (epoch_secs / 86_400) as i64;
    let rem = epoch_secs % 86_400;
    let (h, m) = (rem / 3600, (rem % 3600) / 60);
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}Z")
}

pub(crate) fn is_version(text: &str) -> bool {
    if text.is_empty() || text.len() > 32 {
        return false;
    }
    let (core, suffix) = match text.split_once('-') {
        Some((c, s)) => (c, Some(s)),
        None => (text, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    let core_ok = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()));
    let suffix_ok = suffix.is_none_or(|s| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.')
    });
    core_ok && suffix_ok
}

pub(crate) fn is_installation_id(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn is_time(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 17
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b'Z'
        && [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15]
            .iter()
            .all(|&i| b[i].is_ascii_digit())
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn stat_json(name: &'static str, s: Stat, max: f64) -> Result<Value, DropReason> {
    let ok = s.median.is_finite()
        && s.p95.is_finite()
        && s.median >= 0.0
        && s.p95 <= max
        && s.p95 >= s.median;
    if !ok {
        return Err(DropReason::BadValue(name));
    }
    Ok(json!({ "median": round1(s.median), "p95": round1(s.p95) }))
}

/// Builds one event body from the closed projection. The result also passes [`validate_payload`].
pub fn build_payload(
    event: &HealthEvent,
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
    if consent_version == 0 {
        return Err(DropReason::BadVersion);
    }
    let c = &event.context;
    if !is_version(&c.app_version) {
        return Err(DropReason::BadVersion);
    }
    if !(10_000..=99_999).contains(&c.windows_build) {
        return Err(DropReason::BadValue("windows_build"));
    }
    let context = json!({
        "app_version": c.app_version,
        "windows_build": c.windows_build,
        "channel": c.channel.as_str(),
        "gpu_vendor": c.gpu_vendor.as_str(),
        "gpu_tier": c.gpu_tier.as_str(),
        "ram_bucket": c.ram_bucket.as_str(),
        "screen_bucket": c.screen_bucket.as_str(),
    });
    let data = match &event.data {
        HealthData::Crash { module, code } => {
            json!({ "module": module.as_str(), "code": code.as_str() })
        }
        HealthData::Failure { area, reason } => {
            json!({ "area": area.as_str(), "reason": reason.as_str() })
        }
        HealthData::PerfSession {
            cpu_pct,
            ram_mb,
            frame_ms,
            detect_ms,
        } => json!({
            "cpu_pct": stat_json("cpu_pct", *cpu_pct, PERF_KEYS[0].1)?,
            "ram_mb": stat_json("ram_mb", *ram_mb, PERF_KEYS[1].1)?,
            "frame_ms": stat_json("frame_ms", *frame_ms, PERF_KEYS[2].1)?,
            "detect_ms": stat_json("detect_ms", *detect_ms, PERF_KEYS[3].1)?,
        }),
    };
    let body = json!({
        "event": event.data.event_name(),
        "time": time,
        "installation_id": installation_id,
        "consent_version": consent_version,
        "context": context,
        "data": data,
    })
    .to_string();
    validate_payload(&body)?;
    Ok(body)
}

pub(crate) fn object<'a>(
    v: &'a Value,
    what: &'static str,
) -> Result<&'a Map<String, Value>, DropReason> {
    v.as_object().ok_or(DropReason::WrongType(what))
}

pub(crate) fn exact_keys(
    map: &Map<String, Value>,
    allowed: &[&'static str],
) -> Result<(), DropReason> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(DropReason::UnknownField(key.clone()));
        }
    }
    for key in allowed {
        if !map.contains_key(*key) {
            return Err(DropReason::MissingField(key));
        }
    }
    Ok(())
}

pub(crate) fn str_in(
    map: &Map<String, Value>,
    key: &'static str,
    allowed: &[&str],
) -> Result<(), DropReason> {
    let s = map[key].as_str().ok_or(DropReason::WrongType(key))?;
    if allowed.contains(&s) {
        Ok(())
    } else {
        Err(DropReason::BadValue(key))
    }
}

fn check_stat(v: &Value, name: &'static str, max: f64) -> Result<(), DropReason> {
    let m = object(v, name)?;
    exact_keys(m, &["median", "p95"])?;
    let median = m["median"].as_f64().ok_or(DropReason::WrongType(name))?;
    let p95 = m["p95"].as_f64().ok_or(DropReason::WrongType(name))?;
    if median >= 0.0 && p95 >= median && p95 <= max {
        Ok(())
    } else {
        Err(DropReason::BadValue(name))
    }
}

pub(crate) fn check_envelope_head(m: &Map<String, Value>) -> Result<(), DropReason> {
    if !is_installation_id(
        m["installation_id"]
            .as_str()
            .ok_or(DropReason::WrongType("installation_id"))?,
    ) {
        return Err(DropReason::BadInstallationId);
    }
    if !is_time(m["time"].as_str().ok_or(DropReason::WrongType("time"))?) {
        return Err(DropReason::BadTime);
    }
    Ok(())
}

/// Closed-list validation of one event body (MEASURE-002). Any unknown field drops the whole event.
pub fn validate_payload(body: &str) -> Result<(), DropReason> {
    let v: Value = serde_json::from_str(body).map_err(|_| DropReason::NotJson)?;
    let m = object(&v, "body")?;
    exact_keys(m, &ENVELOPE_KEYS)?;
    check_envelope_head(m)?;
    if m["consent_version"]
        .as_u64()
        .filter(|n| *n >= 1 && *n <= u64::from(u32::MAX))
        .is_none()
    {
        return Err(DropReason::BadVersion);
    }
    let ctx = object(&m["context"], "context")?;
    exact_keys(ctx, &CONTEXT_KEYS)?;
    if !is_version(
        ctx["app_version"]
            .as_str()
            .ok_or(DropReason::WrongType("app_version"))?,
    ) {
        return Err(DropReason::BadVersion);
    }
    match ctx["windows_build"].as_u64() {
        Some(n) if (10_000..=99_999).contains(&n) => {}
        Some(_) => return Err(DropReason::BadValue("windows_build")),
        None => return Err(DropReason::WrongType("windows_build")),
    }
    str_in(ctx, "channel", Channel::ALL)?;
    str_in(ctx, "gpu_vendor", GpuVendor::ALL)?;
    str_in(ctx, "gpu_tier", GpuTier::ALL)?;
    str_in(ctx, "ram_bucket", RamBucket::ALL)?;
    str_in(ctx, "screen_bucket", ScreenBucket::ALL)?;
    let data = object(&m["data"], "data")?;
    match m["event"].as_str().ok_or(DropReason::WrongType("event"))? {
        "crash" => {
            exact_keys(data, &["module", "code"])?;
            str_in(data, "module", CrashModule::ALL)?;
            str_in(data, "code", CrashCode::ALL)
        }
        "failure" => {
            exact_keys(data, &["area", "reason"])?;
            str_in(data, "area", FailureArea::ALL)?;
            str_in(data, "reason", FailureReason::ALL)
        }
        "perf_session" => {
            exact_keys(data, &["cpu_pct", "ram_mb", "frame_ms", "detect_ms"])?;
            for (name, max) in PERF_KEYS {
                check_stat(&data[name], name, max)?;
            }
            Ok(())
        }
        _ => Err(DropReason::BadValue("event")),
    }
}

/// Closed-list check of a control body: `{"kind":"consent",...}` or `{"kind":"delete",...}`.
pub fn validate_control_body(body: &str) -> Result<(), DropReason> {
    validate_control_for(body, PURPOSE)
}

pub(crate) fn validate_control_for(body: &str, purpose: &str) -> Result<(), DropReason> {
    let v: Value = serde_json::from_str(body).map_err(|_| DropReason::NotJson)?;
    let m = object(&v, "body")?;
    match m.get("kind").and_then(Value::as_str) {
        Some("consent") => {
            exact_keys(
                m,
                &[
                    "kind",
                    "installation_id",
                    "purpose",
                    "state",
                    "consent_version",
                    "time",
                ],
            )?;
            check_envelope_head(m)?;
            str_in(m, "purpose", &[purpose])?;
            str_in(m, "state", &["granted", "revoked"])?;
            if m["consent_version"].as_u64().filter(|n| *n >= 1).is_none() {
                return Err(DropReason::BadVersion);
            }
            Ok(())
        }
        Some("delete") => {
            exact_keys(m, &["kind", "installation_id", "purpose"])?;
            if !is_installation_id(
                m["installation_id"]
                    .as_str()
                    .ok_or(DropReason::WrongType("installation_id"))?,
            ) {
                return Err(DropReason::BadInstallationId);
            }
            str_in(m, "purpose", &[purpose])
        }
        _ => Err(DropReason::BadValue("kind")),
    }
}
