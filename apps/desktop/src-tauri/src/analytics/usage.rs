use super::ids;
use super::providers::anthropic::Usage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MONTH_FILE_COUNT: usize = 24;
const MAX_LEGACY_BYTES: u64 = 128 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ActionKind {
    ChatQuestion,
    Report,
    ConnectionTest,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Route {
    ByokCloud,
    ByokLoopback,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RequestStatus {
    Success,
    StreamInvalid,
    #[serde(rename = "http_401")]
    Http401,
    #[serde(rename = "http_403")]
    Http403,
    #[serde(rename = "http_400")]
    Http400,
    #[serde(rename = "http_402")]
    Http402,
    #[serde(rename = "http_404")]
    Http404,
    RateLimitSpendCap,
    RateLimited,
    Overloaded,
    LocalProgramUnavailable,
    NetworkTls,
    Cancelled,
    Refusal,
    MaxTokens,
    StreamError,
}

impl RequestStatus {
    pub(crate) fn from_code(code: &str) -> Self {
        match code {
            "success" => Self::Success,
            "stream_invalid" => Self::StreamInvalid,
            "http_401" => Self::Http401,
            "http_403" => Self::Http403,
            "http_400" => Self::Http400,
            "http_402" => Self::Http402,
            "http_404" => Self::Http404,
            "rate_limit_spend_cap" => Self::RateLimitSpendCap,
            "rate_limited" => Self::RateLimited,
            "overloaded" => Self::Overloaded,
            "local_program_unavailable" => Self::LocalProgramUnavailable,
            "network_tls" => Self::NetworkTls,
            "cancelled" => Self::Cancelled,
            "refusal" => Self::Refusal,
            "max_tokens" => Self::MaxTokens,
            _ => Self::StreamError,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StopReason {
    End,
    ToolCall,
    MaxTokens,
    Refusal,
    Unknown,
}

impl StopReason {
    pub(crate) fn from_provider(value: Option<&str>) -> Self {
        match value {
            Some("end_turn" | "stop" | "stop_sequence") => Self::End,
            Some("tool_use" | "tool_calls" | "function_call") => Self::ToolCall,
            Some("max_tokens" | "length") => Self::MaxTokens,
            Some("refusal") => Self::Refusal,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CostSource {
    VendorReported,
    RateCard,
    None,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CostReason {
    NoVerifiedRate,
    UsageNotReported,
    LocalModel,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContextEstimate {
    pub(crate) digest_tokens: u64,
    pub(crate) history_tokens: u64,
    pub(crate) history_messages_sent: u64,
    pub(crate) history_messages_total: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct UsageLine {
    pub(crate) v: u8,
    pub(crate) call_id: String,
    pub(crate) action_id: String,
    pub(crate) seq: u32,
    pub(crate) attempt: u16,
    pub(crate) action_kind: ActionKind,
    pub(crate) surface: Surface,
    pub(crate) route: Route,
    pub(crate) provider: String,
    pub(crate) model_requested: String,
    pub(crate) model_reported: Option<String>,
    pub(crate) started_at_ms: u64,
    pub(crate) first_byte_ms: Option<u64>,
    pub(crate) duration_ms: Option<u64>,
    pub(crate) status: RequestStatus,
    pub(crate) stop_reason: StopReason,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
    pub(crate) cache_read_tokens: Option<u64>,
    pub(crate) cache_write_tokens: Option<u64>,
    pub(crate) reasoning_tokens: Option<u64>,
    pub(crate) tool_calls: BTreeMap<String, u32>,
    pub(crate) bytes_sent: u64,
    pub(crate) bytes_received: u64,
    pub(crate) context_est: ContextEstimate,
    pub(crate) rate_card_version: Option<u32>,
    pub(crate) cost_nano_usd: Option<u64>,
    pub(crate) cost_source: CostSource,
    pub(crate) cost_reason: Option<CostReason>,
    pub(crate) fx_version: Option<u32>,
    pub(crate) prompt_version: Option<u32>,
    pub(crate) knowledge_version: Option<u32>,
    pub(crate) app_version: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Surface {
    AnalyticsChat,
}

pub(crate) struct RequestAudit<'a> {
    pub(crate) action_id: &'a str,
    pub(crate) action_kind: ActionKind,
    pub(crate) route: Route,
    pub(crate) provider: &'a str,
    pub(crate) model_requested: &'a str,
}

pub(crate) struct RequestObservation {
    pub(crate) call_id: String,
    pub(crate) seq: u32,
    pub(crate) attempt: u16,
    pub(crate) started_at_ms: u64,
    pub(crate) first_byte_ms: Option<u64>,
    pub(crate) duration_ms: Option<u64>,
    pub(crate) status: RequestStatus,
    pub(crate) stop_reason: StopReason,
    pub(crate) tool_calls: BTreeMap<String, u32>,
    pub(crate) bytes_sent: u64,
    pub(crate) bytes_received: u64,
    pub(crate) context_est: ContextEstimate,
    pub(crate) prompt_version: Option<u32>,
    pub(crate) knowledge_version: Option<u32>,
}

pub(crate) fn from_request(
    request: &RequestAudit<'_>,
    observation: RequestObservation,
    usage: &Usage,
) -> UsageLine {
    let has_tokens = usage.input_tokens.is_some()
        || usage.output_tokens.is_some()
        || usage.cache_read_input_tokens.is_some()
        || usage.cache_creation_input_tokens.is_some();
    UsageLine {
        v: 1,
        call_id: observation.call_id,
        action_id: request.action_id.to_owned(),
        seq: observation.seq,
        attempt: observation.attempt,
        action_kind: request.action_kind,
        surface: Surface::AnalyticsChat,
        route: request.route,
        provider: request.provider.to_owned(),
        model_requested: request.model_requested.to_owned(),
        model_reported: None,
        started_at_ms: observation.started_at_ms,
        first_byte_ms: observation.first_byte_ms,
        duration_ms: observation.duration_ms,
        status: observation.status,
        stop_reason: observation.stop_reason,
        input_tokens: usage.input_tokens,
        output_tokens: usage.output_tokens,
        cache_read_tokens: usage.cache_read_input_tokens,
        cache_write_tokens: usage.cache_creation_input_tokens,
        reasoning_tokens: None,
        tool_calls: observation.tool_calls,
        bytes_sent: observation.bytes_sent,
        bytes_received: observation.bytes_received,
        context_est: observation.context_est,
        rate_card_version: None,
        cost_nano_usd: None,
        cost_source: CostSource::None,
        cost_reason: Some(if request.route == Route::ByokLoopback {
            CostReason::LocalModel
        } else if has_tokens {
            CostReason::NoVerifiedRate
        } else {
            CostReason::UsageNotReported
        }),
        fx_version: None,
        prompt_version: observation.prompt_version,
        knowledge_version: observation.knowledge_version,
        app_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct LegacyLedgerRow {
    #[serde(default)]
    time_unix_ms: u64,
    #[serde(default = "default_provider")]
    provider: String,
    #[serde(default = "default_endpoint_class")]
    endpoint_class: String,
    model: String,
    bytes_sent: u64,
    bytes_received: u64,
    input_tokens: Option<u64>,
    cache_read_tokens: Option<u64>,
    cache_creation_tokens: Option<u64>,
    output_tokens: Option<u64>,
    status: String,
}

fn default_provider() -> String {
    "anthropic".into()
}

fn default_endpoint_class() -> String {
    "cloud".into()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActionUsage {
    pub(crate) calls: u64,
    pub(crate) input: Option<u64>,
    pub(crate) output: Option<u64>,
    pub(crate) cache_read: Option<u64>,
    pub(crate) cache_write: Option<u64>,
    pub(crate) cost_nano_usd: Option<u64>,
    pub(crate) cost_complete: bool,
}

impl ActionUsage {
    pub(crate) fn message_projection(&self) -> Value {
        json!({
            "calls": self.calls,
            "input": self.input,
            "output": self.output,
            "cache_read": self.cache_read,
            "cache_write": self.cache_write,
            "cost_nano_usd": self.cost_nano_usd
        })
    }
}

pub(crate) fn action_usage(root: &Path, action_id: &str) -> Result<ActionUsage, &'static str> {
    let rows = read_all(root)?;
    let rows = rows
        .into_iter()
        .filter_map(|value| parse_v1(&value).ok())
        .filter(|row| row.action_id == action_id)
        .collect::<Vec<_>>();
    Ok(aggregate(&rows))
}

pub(crate) fn ledger_rows(
    root: &Path,
    limit: usize,
) -> Result<Vec<LegacyLedgerRowView>, &'static str> {
    let rows = read_all(root)?;
    let mut rows = rows
        .into_iter()
        .filter_map(|value| map_to_legacy(&value).ok())
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| std::cmp::Reverse(row.time_unix_ms));
    rows.truncate(limit);
    Ok(rows)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct LegacyLedgerRowView {
    pub(crate) time_unix_ms: u64,
    pub(crate) provider: String,
    pub(crate) endpoint_class: String,
    pub(crate) model: String,
    pub(crate) bytes_sent: u64,
    pub(crate) bytes_received: u64,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) cache_read_tokens: Option<u64>,
    pub(crate) cache_creation_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
    pub(crate) status: String,
}

pub(crate) fn append(root: &Path, row: &UsageLine) -> Result<(), &'static str> {
    let directory = root.join("usage");
    fs::create_dir_all(&directory).map_err(|_| "ledger_write_failed")?;
    let month_path = directory.join(format!("{}.jsonl", month_for(row.started_at_ms)));
    let value = serde_json::to_value(row).map_err(|_| "ledger_write_failed")?;
    parse_v1(&value)?;
    let existing = read_file_lines_lossy(&month_path)?;
    for value_on_disk in &existing {
        if value_on_disk.get("v").and_then(Value::as_u64) == Some(1)
            && value_on_disk.get("call_id").and_then(Value::as_str) == Some(row.call_id.as_str())
        {
            if value_on_disk != &value {
                return Err("ledger_invalid");
            }
            retain_months(&directory, Some(month_for(row.started_at_ms).as_str()))?;
            return Ok(());
        }
    }
    append_value(&month_path, &value)?;
    retain_months(&directory, Some(month_for(row.started_at_ms).as_str()))
}

pub(crate) fn migrate_legacy(root: &Path) -> Result<(), &'static str> {
    let path = root.join("ledger.json");
    let bytes = match fs::read(&path) {
        Ok(bytes) if bytes.len() as u64 <= MAX_LEGACY_BYTES => bytes,
        Ok(_) => return Err("ledger_invalid"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("storage_unavailable"),
    };
    let legacy: Vec<Value> = serde_json::from_slice(&bytes).map_err(|_| "ledger_invalid")?;
    let mut expected = Vec::with_capacity(legacy.len());
    for value in legacy {
        let row = legacy_row(&value)?;
        let mut value = value;
        value
            .as_object_mut()
            .ok_or("ledger_invalid")?
            .insert("v".into(), Value::from(0));
        // Validate the whole row before writing any new file.
        let _ = row;
        expected.push(value);
    }

    write_missing_legacy_rows(root, &expected)?;
    verify_legacy_rows(root, &expected)?;
    let directory = root.join("usage");
    if directory.exists() {
        retain_months(&directory, None)?;
    }
    fs::remove_file(path).map_err(|_| "ledger_write_failed")
}

fn write_missing_legacy_rows(root: &Path, expected: &[Value]) -> Result<(), &'static str> {
    let directory = root.join("usage");
    fs::create_dir_all(&directory).map_err(|_| "ledger_write_failed")?;
    let mut existing_counts = legacy_counts(&directory)?;
    let mut expected_counts = HashMap::<String, usize>::new();
    for value in expected {
        let key = canonical_line(value)?;
        let expected_count = expected_counts.entry(key.clone()).or_default();
        *expected_count += 1;
        let present = existing_counts.entry(key).or_default();
        if *present < *expected_count {
            let timestamp = legacy_row(value)?.time_unix_ms;
            let path = directory.join(format!("{}.jsonl", month_for(timestamp)));
            append_value(&path, value)?;
            *present += 1;
        }
    }
    Ok(())
}

fn verify_legacy_rows(root: &Path, expected: &[Value]) -> Result<(), &'static str> {
    let directory = root.join("usage");
    let existing = legacy_counts(&directory)?;
    let mut needed = HashMap::<String, usize>::new();
    for value in expected {
        *needed.entry(canonical_line(value)?).or_default() += 1;
    }
    if needed
        .iter()
        .any(|(key, count)| existing.get(key).copied().unwrap_or_default() < *count)
    {
        return Err("ledger_invalid");
    }
    Ok(())
}

fn legacy_counts(directory: &Path) -> Result<HashMap<String, usize>, &'static str> {
    let mut counts = HashMap::new();
    if !directory.exists() {
        return Ok(counts);
    }
    for path in month_paths(directory)? {
        for value in read_file_lines_lossy(&path)? {
            if value.get("v").and_then(Value::as_u64) == Some(0) {
                let key = canonical_line(&value)?;
                *counts.entry(key).or_default() += 1;
            }
        }
    }
    Ok(counts)
}

fn legacy_row(value: &Value) -> Result<LegacyLedgerRow, &'static str> {
    let mut value = value.clone();
    if let Some(object) = value.as_object_mut() {
        object.remove("v");
    }
    let row: LegacyLedgerRow = serde_json::from_value(value).map_err(|_| "ledger_invalid")?;
    if !super::store::valid_provider_id(&row.provider)
        || super::providers::registry::validate_model_id(&row.model).is_err()
    {
        return Err("ledger_invalid");
    }
    Ok(row)
}

fn map_to_legacy(value: &Value) -> Result<LegacyLedgerRowView, &'static str> {
    if value.get("v").and_then(Value::as_u64) == Some(0) {
        let mut legacy = value.clone();
        legacy.as_object_mut().ok_or("ledger_invalid")?.remove("v");
        let row: LegacyLedgerRow = serde_json::from_value(legacy).map_err(|_| "ledger_invalid")?;
        return Ok(LegacyLedgerRowView {
            time_unix_ms: row.time_unix_ms,
            provider: row.provider,
            endpoint_class: row.endpoint_class,
            model: row.model,
            bytes_sent: row.bytes_sent,
            bytes_received: row.bytes_received,
            input_tokens: row.input_tokens,
            cache_read_tokens: row.cache_read_tokens,
            cache_creation_tokens: row.cache_creation_tokens,
            output_tokens: row.output_tokens,
            status: row.status,
        });
    }
    let row = parse_v1(value)?;
    Ok(LegacyLedgerRowView {
        time_unix_ms: row.started_at_ms,
        provider: row.provider,
        endpoint_class: if row.route == Route::ByokLoopback {
            "loopback".into()
        } else {
            "cloud".into()
        },
        model: row.model_requested,
        bytes_sent: row.bytes_sent,
        bytes_received: row.bytes_received,
        input_tokens: row.input_tokens,
        cache_read_tokens: row.cache_read_tokens,
        cache_creation_tokens: row.cache_write_tokens,
        output_tokens: row.output_tokens,
        status: serde_json::to_value(row.status)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "stream_error".into()),
    })
}

fn parse_v1(value: &Value) -> Result<UsageLine, &'static str> {
    let row: UsageLine = serde_json::from_value(value.clone()).map_err(|_| "ledger_invalid")?;
    if row.v != 1
        || !ids::is_uuid_v7(&row.call_id)
        || !ids::is_uuid_v7(&row.action_id)
        || !super::store::valid_provider_id(&row.provider)
        || (!row.model_requested.is_empty()
            && super::providers::registry::validate_model_id(&row.model_requested).is_err())
        || (row.model_requested.is_empty() && row.action_kind != ActionKind::ConnectionTest)
        || row
            .tool_calls
            .iter()
            .any(|(name, count)| !allowed_tool_name(name) || *count == 0)
    {
        return Err("ledger_invalid");
    }
    Ok(row)
}

fn allowed_tool_name(value: &str) -> bool {
    matches!(
        value,
        "get_deaths"
            | "get_hero_card"
            | "get_hero_series"
            | "get_items"
            | "get_lane"
            | "get_objectives"
            | "get_phase_stats"
            | "get_teamfight"
            | "read_saved_analysis"
            | "write_note"
    )
}

fn aggregate(rows: &[UsageLine]) -> ActionUsage {
    fn complete_sum(values: impl Iterator<Item = Option<u64>>, count: usize) -> Option<u64> {
        let mut total = 0_u64;
        let mut seen = 0_usize;
        for value in values.flatten() {
            total = total.saturating_add(value);
            seen += 1;
        }
        (count > 0 && seen == count).then_some(total)
    }

    let calls = rows.len() as u64;
    let count = rows.len();
    let cost_complete = count > 0 && rows.iter().all(|row| row.cost_nano_usd.is_some());
    ActionUsage {
        calls,
        input: complete_sum(rows.iter().map(|row| row.input_tokens), count),
        output: complete_sum(rows.iter().map(|row| row.output_tokens), count),
        cache_read: complete_sum(rows.iter().map(|row| row.cache_read_tokens), count),
        cache_write: complete_sum(rows.iter().map(|row| row.cache_write_tokens), count),
        cost_nano_usd: cost_complete.then(|| {
            rows.iter()
                .filter_map(|row| row.cost_nano_usd)
                .fold(0_u64, u64::saturating_add)
        }),
        cost_complete,
    }
}

pub(crate) fn all_action_usage(
    root: &Path,
    action_ids: &[String],
) -> Result<HashMap<String, ActionUsage>, &'static str> {
    let rows = read_all(root)?
        .into_iter()
        .filter_map(|value| parse_v1(&value).ok())
        .collect::<Vec<_>>();
    Ok(action_ids
        .iter()
        .map(|id| {
            let matching = rows
                .iter()
                .filter(|row| row.action_id == *id)
                .cloned()
                .collect::<Vec<_>>();
            (id.clone(), aggregate(&matching))
        })
        .collect())
}

fn read_all(root: &Path) -> Result<Vec<Value>, &'static str> {
    let directory = root.join("usage");
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut values = Vec::new();
    for path in month_paths(&directory)? {
        values.extend(read_file_lines_lossy(&path)?);
    }
    Ok(values)
}

fn month_paths(directory: &Path) -> Result<Vec<PathBuf>, &'static str> {
    let mut paths = Vec::new();
    let entries = fs::read_dir(directory).map_err(|_| "storage_unavailable")?;
    for entry in entries {
        let entry = entry.map_err(|_| "storage_unavailable")?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let stem = name.strip_suffix(".jsonl").unwrap_or_default();
        if valid_month(stem) && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

#[cfg(test)]
fn read_file_lines(path: &Path) -> Result<Vec<Value>, &'static str> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("storage_unavailable"),
    };
    let complete_len = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |index| index + 1);
    let mut values = Vec::new();
    for line in bytes[..complete_len].split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_slice(line).map_err(|_| "ledger_invalid")?;
        if value.get("v").and_then(Value::as_u64) == Some(1) {
            parse_v1(&value)?;
        } else if value.get("v").and_then(Value::as_u64) == Some(0) {
            let _ = map_to_legacy(&value)?;
        } else {
            return Err("ledger_invalid");
        }
        values.push(value);
    }
    Ok(values)
}

fn read_file_lines_lossy(path: &Path) -> Result<Vec<Value>, &'static str> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("storage_unavailable"),
    };
    let complete_len = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |index| index + 1);
    let mut values = Vec::new();
    let mut skipped = 0_usize;
    for line in bytes[..complete_len].split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(line) else {
            skipped += 1;
            continue;
        };
        let valid = match value.get("v").and_then(Value::as_u64) {
            Some(1) => parse_v1(&value).is_ok(),
            Some(0) => map_to_legacy(&value).is_ok(),
            _ => false,
        };
        if valid {
            values.push(value);
        } else {
            skipped += 1;
        }
    }
    if skipped > 0 {
        crate::log_warn!(
            "analytics",
            "usage_lines_skipped",
            "invalid usage lines were skipped during a read"
        );
    }
    Ok(values)
}

fn append_value(path: &Path, value: &Value) -> Result<(), &'static str> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| "ledger_write_failed")?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| "ledger_write_failed")?;
    repair_tail(&mut file)?;
    file.seek(SeekFrom::End(0))
        .map_err(|_| "ledger_write_failed")?;
    let mut bytes = serde_json::to_vec(value).map_err(|_| "ledger_write_failed")?;
    bytes.push(b'\n');
    file.write_all(&bytes).map_err(|_| "ledger_write_failed")?;
    file.flush().map_err(|_| "ledger_write_failed")?;
    file.sync_all().map_err(|_| "ledger_write_failed")
}

fn repair_tail(file: &mut File) -> Result<(), &'static str> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(0))
        .map_err(|_| "ledger_write_failed")?;
    file.read_to_end(&mut bytes)
        .map_err(|_| "ledger_write_failed")?;
    if !bytes.is_empty() && bytes.last() != Some(&b'\n') {
        let length = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |index| index as u64 + 1);
        file.set_len(length).map_err(|_| "ledger_write_failed")?;
    }
    Ok(())
}

fn retain_months(directory: &Path, protected_month: Option<&str>) -> Result<(), &'static str> {
    let mut paths = month_paths(directory)?;
    let excess = paths.len().saturating_sub(MONTH_FILE_COUNT);
    let protected_path = protected_month.map(|month| directory.join(format!("{month}.jsonl")));
    let mut removed = 0_usize;
    for path in paths.drain(..) {
        if removed >= excess {
            break;
        }
        if protected_path
            .as_ref()
            .is_some_and(|protected| protected == &path)
        {
            continue;
        }
        fs::remove_file(path).map_err(|_| "ledger_write_failed")?;
        removed += 1;
    }
    Ok(())
}

fn canonical_line(value: &Value) -> Result<String, &'static str> {
    serde_json::to_string(value).map_err(|_| "ledger_invalid")
}

fn valid_month(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7
        && bytes[4] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..].iter().all(u8::is_ascii_digit)
        && std::str::from_utf8(&bytes[5..])
            .ok()
            .and_then(|month| month.parse::<u8>().ok())
            .is_some_and(|month| (1..=12).contains(&month))
}

fn month_for(unix_ms: u64) -> String {
    let days = (unix_ms / 86_400_000) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!("{year:04}-{month:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("kohbor-usage-{label}-{stamp}"));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn usage_line(action_id: &str, call_id: &str, at: u64) -> UsageLine {
        let request = RequestAudit {
            action_id,
            action_kind: ActionKind::ChatQuestion,
            route: Route::ByokCloud,
            provider: "anthropic",
            model_requested: "claude-opus-5-5",
        };
        from_request(
            &request,
            RequestObservation {
                call_id: call_id.into(),
                seq: 0,
                attempt: 0,
                started_at_ms: at,
                first_byte_ms: Some(1),
                duration_ms: Some(5),
                status: RequestStatus::Success,
                stop_reason: StopReason::End,
                tool_calls: BTreeMap::new(),
                bytes_sent: 10,
                bytes_received: 20,
                context_est: ContextEstimate {
                    digest_tokens: 30,
                    history_tokens: 0,
                    history_messages_sent: 0,
                    history_messages_total: 0,
                },
                prompt_version: Some(4),
                knowledge_version: Some(6),
            },
            &Usage {
                input_tokens: Some(4),
                cache_read_input_tokens: None,
                cache_creation_input_tokens: None,
                output_tokens: Some(2),
            },
        )
    }

    #[test]
    fn serialized_usage_has_only_the_closed_contract_keys() {
        let line = usage_line(
            "018f5e3d-7a00-7000-8000-000000000001",
            "018f5e3d-7a00-7000-8000-000000000002",
            1_767_225_600_123,
        );
        let value = serde_json::to_value(line).unwrap();
        let allowed = [
            "v",
            "call_id",
            "action_id",
            "seq",
            "attempt",
            "action_kind",
            "surface",
            "route",
            "provider",
            "model_requested",
            "model_reported",
            "started_at_ms",
            "first_byte_ms",
            "duration_ms",
            "status",
            "stop_reason",
            "input_tokens",
            "output_tokens",
            "cache_read_tokens",
            "cache_write_tokens",
            "reasoning_tokens",
            "tool_calls",
            "bytes_sent",
            "bytes_received",
            "context_est",
            "rate_card_version",
            "cost_nano_usd",
            "cost_source",
            "cost_reason",
            "fx_version",
            "prompt_version",
            "knowledge_version",
            "app_version",
        ];
        let keys = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), allowed.len());
        assert!(keys.iter().all(|key| allowed.contains(key)));
        let context_keys = value["context_est"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(context_keys.len(), 4);
        assert!(context_keys.iter().all(|key| [
            "digest_tokens",
            "history_tokens",
            "history_messages_sent",
            "history_messages_total"
        ]
        .contains(key)));
    }

    #[test]
    fn http_status_codes_keep_the_existing_ledger_spelling() {
        assert_eq!(
            serde_json::to_value(RequestStatus::Http401).unwrap(),
            json!("http_401")
        );
        assert_eq!(
            serde_json::to_value(RequestStatus::Http403).unwrap(),
            json!("http_403")
        );
        assert_eq!(
            serde_json::to_value(RequestStatus::Http400).unwrap(),
            json!("http_400")
        );
        assert_eq!(
            serde_json::to_value(RequestStatus::Http402).unwrap(),
            json!("http_402")
        );
        assert_eq!(
            serde_json::to_value(RequestStatus::Http404).unwrap(),
            json!("http_404")
        );
    }

    #[test]
    fn usage_rejects_unknown_tool_names_and_non_uuid_ids() {
        let root = temp_root("closed-values");
        let mut line = usage_line(
            "018f5e3d-7a00-7000-8000-000000000001",
            "018f5e3d-7a00-7000-8000-000000000002",
            1_767_225_600_123,
        );
        line.tool_calls.insert("tool-marker".into(), 1);
        assert_eq!(append(&root, &line), Err("ledger_invalid"));
        line.tool_calls.clear();
        line.call_id = "not-a-uuid".into();
        assert_eq!(append(&root, &line), Err("ledger_invalid"));
        assert!(!root.join("usage/2026-01.jsonl").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn provider_and_model_are_validated_before_append() {
        let root = temp_root("provider-model-validation");
        let action_id = "018f5e3d-7a00-7000-8000-000000000001";
        let call_id = "018f5e3d-7a00-7000-8000-000000000002";
        let mut line = usage_line(action_id, call_id, 1_767_225_600_123);
        line.provider = "not-a-provider".into();
        assert_eq!(append(&root, &line), Err("ledger_invalid"));
        line = usage_line(action_id, call_id, 1_767_225_600_123);
        line.model_requested = "model with spaces".into();
        assert_eq!(append(&root, &line), Err("ledger_invalid"));
        assert!(!root.join("usage/2026-01.jsonl").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn request_markers_never_enter_the_usage_file() {
        let root = temp_root("markers");
        let line = usage_line(
            "018f5e3d-7a00-7000-8000-000000000001",
            "018f5e3d-7a00-7000-8000-000000000002",
            1_767_225_600_123,
        );
        append(&root, &line).unwrap();
        let raw = fs::read_to_string(root.join("usage/2026-01.jsonl")).unwrap();
        assert!(!raw.contains("question-marker"));
        assert!(!raw.contains("key-marker"));
        assert!(!raw.contains("endpoint-marker"));
        assert!(!raw.contains("match-marker"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn torn_tail_is_ignored_and_repaired_by_the_next_append() {
        let root = temp_root("torn");
        let path = root.join("usage/2026-01.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"{\"v\":1,\"broken\":").unwrap();
        assert!(read_file_lines(&path).unwrap().is_empty());
        let line = usage_line(
            "018f5e3d-7a00-7000-8000-000000000001",
            "018f5e3d-7a00-7000-8000-000000000002",
            1_767_225_600_123,
        );
        append(&root, &line).unwrap();
        let rows = read_file_lines(&path).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["call_id"], line.call_id);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn malformed_complete_lines_are_skipped_and_preserved_on_append() {
        let root = temp_root("bad-line-preserved");
        let path = root.join("usage/2026-01.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bad_line = b"{\"v\":1,\"unknown\":true}\n";
        fs::write(&path, bad_line).unwrap();
        let line = usage_line(
            "018f5e3d-7a00-7000-8000-000000000001",
            "018f5e3d-7a00-7000-8000-000000000002",
            1_767_225_600_123,
        );

        append(&root, &line).unwrap();
        let raw = fs::read(&path).unwrap();
        assert!(raw.starts_with(bad_line));
        assert_eq!(read_all(&root).unwrap().len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn migration_is_idempotent_after_rows_are_written_but_before_old_file_removal() {
        let root = temp_root("migration-retry");
        let ledger = json!([
            {"time_unix_ms":1_767_225_600_123u64,"provider":"anthropic","endpoint_class":"cloud","model":"claude-opus-5-5","bytes_sent":10,"bytes_received":20,"input_tokens":4,"cache_read_tokens":null,"cache_creation_tokens":null,"output_tokens":2,"status":"success"},
            {"time_unix_ms":1_767_225_600_123u64,"provider":"anthropic","endpoint_class":"cloud","model":"claude-opus-5-5","bytes_sent":10,"bytes_received":20,"input_tokens":4,"cache_read_tokens":null,"cache_creation_tokens":null,"output_tokens":2,"status":"success"}
        ]);
        fs::write(
            root.join("ledger.json"),
            serde_json::to_vec(&ledger).unwrap(),
        )
        .unwrap();
        let expected = ledger
            .as_array()
            .unwrap()
            .iter()
            .cloned()
            .map(|mut value| {
                value
                    .as_object_mut()
                    .unwrap()
                    .insert("v".into(), Value::from(0));
                value
            })
            .collect::<Vec<_>>();

        write_missing_legacy_rows(&root, &expected).unwrap(); // Simulates the crash boundary.
        migrate_legacy(&root).unwrap();
        let rows = read_file_lines(&root.join("usage/2026-01.jsonl")).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(!root.join("ledger.json").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn malformed_legacy_file_stays_in_place() {
        let root = temp_root("malformed-legacy");
        let path = root.join("ledger.json");
        fs::write(&path, b"not json").unwrap();
        assert_eq!(migrate_legacy(&root), Err("ledger_invalid"));
        assert!(path.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn month_names_follow_started_at_utc_and_keep_twenty_four_months() {
        assert_eq!(month_for(1_767_225_600_123), "2026-01");
        let root = temp_root("retention");
        for month in 1..=25 {
            let year = 2025 + (month - 1) / 12;
            let month = (month - 1) % 12 + 1;
            let name = format!("{year}-{month:02}.jsonl");
            fs::write(root.join(&name), b"{}\n").unwrap();
        }
        retain_months(&root, None).unwrap();
        assert_eq!(month_paths(&root).unwrap().len(), 24);
        assert!(!root.join("2025-01.jsonl").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn append_keeps_the_new_month_when_the_clock_moves_back() {
        let root = temp_root("retention-backwards-clock");
        let directory = root.join("usage");
        fs::create_dir_all(&directory).unwrap();
        for index in 0..24 {
            let month_index = 2 + index;
            let year = 2026 + (month_index - 1) / 12;
            let month = (month_index - 1) % 12 + 1;
            fs::write(directory.join(format!("{year}-{month:02}.jsonl")), b"{}\n").unwrap();
        }
        let line = usage_line(
            "018f5e3d-7a00-7000-8000-000000000001",
            "018f5e3d-7a00-7000-8000-000000000002",
            1_767_225_600_123,
        );

        append(&root, &line).unwrap();

        assert_eq!(month_paths(&directory).unwrap().len(), 24);
        assert!(directory.join("2026-01.jsonl").exists());
        assert!(!directory.join("2026-02.jsonl").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ledger_migration_retains_only_twenty_four_month_files() {
        let root = temp_root("migration-retention");
        let mut legacy = Vec::new();
        let mut timestamp = 1_704_067_200_000_u64;
        let mut previous_month = String::new();
        while legacy.len() < 25 {
            let month = month_for(timestamp);
            if month != previous_month {
                legacy.push(json!({
                    "time_unix_ms": timestamp,
                    "provider": "anthropic",
                    "endpoint_class": "cloud",
                    "model": "claude-opus-5-5",
                    "bytes_sent": 10,
                    "bytes_received": 20,
                    "input_tokens": null,
                    "cache_read_tokens": null,
                    "cache_creation_tokens": null,
                    "output_tokens": null,
                    "status": "success"
                }));
                previous_month = month;
            }
            timestamp = timestamp.saturating_add(86_400_000);
        }
        let oldest_month = month_for(
            legacy[0]["time_unix_ms"]
                .as_u64()
                .expect("legacy timestamp is an integer"),
        );
        fs::write(
            root.join("ledger.json"),
            serde_json::to_vec(&legacy).unwrap(),
        )
        .unwrap();

        migrate_legacy(&root).unwrap();

        assert!(!root.join("ledger.json").exists());
        assert_eq!(month_paths(&root.join("usage")).unwrap().len(), 24);
        assert!(!root
            .join("usage")
            .join(format!("{oldest_month}.jsonl"))
            .exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ledger_rows_mix_v0_and_v1_in_newest_order_with_a_two_hundred_row_limit() {
        let root = temp_root("mixed-ledger-limit");
        let path = root.join("usage/2026-01.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let base = 1_767_225_600_123_u64;
        let action_id = "018f5e3d-7a00-7000-8000-000000000001";
        for index in 0..101_u64 {
            append_value(
                &path,
                &json!({
                    "v": 0,
                    "time_unix_ms": base + index * 1_000,
                    "provider": "anthropic",
                    "endpoint_class": "cloud",
                    "model": "claude-opus-5-5",
                    "bytes_sent": 10,
                    "bytes_received": 20,
                    "input_tokens": null,
                    "cache_read_tokens": null,
                    "cache_creation_tokens": null,
                    "output_tokens": null,
                    "status": "success"
                }),
            )
            .unwrap();
        }
        for index in 101..201_u64 {
            let mut line = usage_line(
                action_id,
                &ids::uuid_v7_at(base + index * 1_000).unwrap(),
                base + index * 1_000,
            );
            line.call_id = ids::uuid_v7_at(base + index * 1_000).unwrap();
            let value = serde_json::to_value(line).unwrap();
            append_value(&path, &value).unwrap();
        }

        let rows = ledger_rows(&root, 200).unwrap();

        assert_eq!(rows.len(), 200);
        assert_eq!(rows[0].time_unix_ms, base + 200_000);
        assert_eq!(rows[0].provider, "anthropic");
        assert_eq!(rows[199].time_unix_ms, base + 1_000);
        let _ = fs::remove_dir_all(root);
    }
}
