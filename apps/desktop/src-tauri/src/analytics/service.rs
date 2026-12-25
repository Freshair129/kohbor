use super::coach_review::{CoachReviewSession, ReviewCandidate, ReviewHero};
use super::context::{
    build_context_blocks, report_stale_reasons, ContextBlocks, HISTORY_ESTIMATED_BYTES_PER_TOKEN,
    HISTORY_TOKEN_BUDGET, PROMPT_VERSION,
};
use super::conversations::MessageStatus;
use super::ids;
use super::knowledge::{self, KnowledgeInput, KNOWLEDGE_VERSION};
use super::lane_expectation::{self, CalibrationLane};
use super::lane_history::{records_from_digest, LaneHistoryStore};
use super::protocol::{
    finalize_tool_blocks, retry_delay_ms, ApiError, Model, OutgoingRequest, ParsedMessage,
    RequestInput, Usage,
};
use super::providers::endpoint::Endpoint;
use super::providers::openai_compat::RequestInput as OpenAiRequestInput;
use super::providers::{
    AnthropicAdapter, NeutralEvent, OpenAiCompatAdapter, ToolsMode, WireAdapter,
};
use super::store::{AnalyticsPreferences, AnalyticsStore, StoredAiReport};
use super::tools::{self, ToolContext};
use super::transport::{Cancellation, Transport, TransportError};
use super::usage::{
    self, ActionKind, ContextEstimate, RequestAudit, RequestObservation, RequestStatus, Route,
    StopReason,
};
use crate::match_history::MatchEntry;
use crate::replay_library::{ReplayBundle, ReplayLibrary};
use crate::util::lock;
use crate::util::unix_ms as now_ms;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

const MAX_TOOL_ROUNDS: u8 = 8;

fn tool_round_limit_reached(rounds: u8) -> bool {
    rounds > MAX_TOOL_ROUNDS
}

fn tool_call_rejected(error: &ApiError) -> bool {
    matches!(error, ApiError::BadRequest(message) if {
        let lowered = message.to_ascii_lowercase();
        lowered.contains("tool") || lowered.contains("function_call")
    })
}

#[derive(Clone)]
pub(crate) struct AnalyticsService {
    store: AnalyticsStore,
    lane_history: LaneHistoryStore,
    coach_review: Arc<Mutex<Option<CoachReviewSession>>>,
    transport: Arc<dyn Transport>,
    active: Arc<Mutex<HashMap<String, Cancellation>>>,
}

pub(crate) struct PreparedChat {
    request_id: String,
    action_id: String,
    match_id: String,
    provider_id: String,
    key: String,
    endpoint: Endpoint,
    model: String,
    tools_mode: ToolsMode,
    tool_defs: Vec<Value>,
    context: ContextBlocks,
    digest: Value,
    bundle: Option<ReplayBundle>,
    bundle_hash: String,
    own_hero: Option<String>,
    question: String,
    selected_hero: Option<String>,
    scrubber_time_s: Option<f64>,
    report: bool,
    action_kind: ActionKind,
    history: Vec<Value>,
    history_prefix_len: usize,
    cancellation: Cancellation,
}

// Boxing a variant would change the shape matched by callers; the value is short-lived.
#[allow(clippy::large_enum_variant)]
pub(crate) enum ReportPreparation {
    Cached(StoredAiReport),
    Request(PreparedChat),
}

#[derive(Clone, Debug)]
pub(crate) struct ChatOptions {
    pub(crate) match_id: String,
    pub(crate) question: String,
    pub(crate) selected_hero: Option<String>,
    pub(crate) scrubber_time_s: Option<f64>,
}

impl AnalyticsService {
    pub(crate) fn open(
        data_dir: &Path,
        install_key: Option<[u8; 32]>,
        transport: Arc<dyn Transport>,
    ) -> Self {
        Self {
            store: AnalyticsStore::open(data_dir, install_key),
            lane_history: LaneHistoryStore::open(&data_dir.join("analytics"), install_key),
            coach_review: Arc::new(Mutex::new(None)),
            transport,
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub(crate) fn store(&self) -> &AnalyticsStore {
        &self.store
    }

    pub(crate) fn delete_match_data_for_match(&self, match_id: &str) -> Result<bool, &'static str> {
        let match_key = self.store.match_key(match_id)?;
        self.store.delete_match_data_by_key(&match_key)
    }

    pub(crate) fn delete_orphan_match_data(&self, orphan_key: &str) -> Result<bool, &'static str> {
        self.store.delete_match_data_by_key(orphan_key)
    }

    pub(crate) fn orphan_analysis_keys(
        &self,
        library: &ReplayLibrary,
    ) -> Result<Vec<String>, &'static str> {
        let library_matches = library.list().map_err(|_| "library_unavailable")?;
        let library_match_keys = library_matches
            .matches
            .iter()
            .map(|entry| self.store.match_key(&entry.match_id))
            .collect::<Result<Vec<_>, _>>()?;
        self.store.orphan_match_keys(&library_match_keys)
    }

    pub(crate) fn clear_lane_history(&self) -> Result<(), &'static str> {
        self.lane_history.clear()?;
        *lock(&self.coach_review) = None;
        Ok(())
    }

    fn capture_lane_history(&self, bundle_hash: &str, digest: &Value, own_hero: Option<&str>) {
        if own_hero.is_none() {
            return;
        }
        let records = records_from_digest(digest, own_hero);
        if records.is_empty() {
            return;
        }
        if let Err(error) = self.lane_history.append_bundle(bundle_hash, &records) {
            crate::log_warn!(
                "analytics",
                "lane_history_write_failed",
                "lane history could not be saved"
            );
            let _ = error;
        }
    }

    fn lane_history_records(&self) -> Vec<super::lane_history::LaneHistoryRecord> {
        match self.lane_history.records() {
            Ok(records) => records,
            Err(_) => {
                crate::log_warn!(
                    "analytics",
                    "lane_history_read_failed",
                    "lane history could not be read"
                );
                Vec::new()
            }
        }
    }
    pub(crate) fn preferences(&self) -> Result<AnalyticsPreferences, &'static str> {
        self.store.preferences()
    }
    pub(crate) fn key_status(&self) -> Result<Value, &'static str> {
        let settings = self.store.preferences()?;
        let endpoint = self
            .store
            .provider_endpoint(&settings.provider, &settings)?;
        let mut status = self.store.key_status_for(&settings.provider)?;
        if let Some(object) = status.as_object_mut() {
            object.insert("requires_key".into(), json!(!endpoint.is_loopback()));
        }
        Ok(status)
    }
    pub(crate) fn set_key(&self, key: &str) -> Result<(), &'static str> {
        self.cancel_all();
        self.store.set_key(key)?;
        let mut settings = self.store.preferences()?;
        settings.ai_on = false;
        self.store.write_preferences(&settings)
    }
    pub(crate) fn delete_key(&self) -> Result<(), &'static str> {
        self.cancel_all();
        self.store.delete_key()?;
        let mut settings = self.store.preferences()?;
        settings.ai_on = false;
        self.store.write_preferences(&settings)
    }
    pub(crate) fn set_consent(&self, consent: bool) -> Result<AnalyticsPreferences, &'static str> {
        let current = self.store.preferences()?;
        let settings = self
            .store
            .set_provider_consent(&current.provider, consent)?;
        if !consent {
            self.cancel_all();
        }
        Ok(settings)
    }

    pub(crate) fn set_provider_key(&self, provider: &str, key: &str) -> Result<(), &'static str> {
        self.cancel_all();
        self.store.set_provider_key(provider, key)?;
        let mut settings = self.store.preferences()?;
        settings.ai_on = false;
        self.store.write_preferences(&settings)
    }

    pub(crate) fn delete_provider_key(&self, provider: &str) -> Result<(), &'static str> {
        self.cancel_all();
        self.store.delete_provider_key(provider)?;
        let mut settings = self.store.preferences()?;
        settings.ai_on = false;
        self.store.write_preferences(&settings)
    }

    pub(crate) fn fetch_models(&self, provider: &str) -> Result<Vec<String>, &'static str> {
        if provider == "anthropic" {
            return Err("model_list_closed");
        }
        let settings = self.store.preferences()?;
        let endpoint = self.store.provider_endpoint(provider, &settings)?;
        let consent = settings
            .provider_consents
            .get(provider)
            .is_some_and(|record| {
                record.origin == endpoint.origin()
                    && record.text_version == super::store::CONSENT_TEXT_VERSION
                    && record.granted_at_unix_ms > 0
            });
        if !consent {
            return Err("consent_required");
        }
        let key = self.store.read_provider_key(provider)?.unwrap_or_default();
        if !endpoint.is_loopback() && key.is_empty() {
            return Err("key_required");
        }
        let spec = super::providers::registry::spec(provider);
        let (header_name, prefix, models_path) = if let Some(spec) = spec {
            (spec.auth_header, spec.auth_prefix, spec.models_path)
        } else if provider.starts_with("custom-") {
            (Some("Authorization"), "Bearer ", "/models")
        } else {
            return Err("provider_not_allowed");
        };
        let mut headers = vec![("accept".to_owned(), "application/json".to_owned())];
        if !key.is_empty() {
            if let Some(name) = header_name {
                let header_value = String::from_utf8(key).map_err(|_| "key_invalid")?;
                headers.push((name.to_owned(), format!("{prefix}{header_value}")));
            }
        }
        let request_endpoint = endpoint.request_endpoint(models_path);
        let action_id = ids::uuid_v7()?;
        let call_id = ids::uuid_v7()?;
        let started_at_ms = now_ms();
        let started = Instant::now();
        let sent = headers
            .iter()
            .map(|(name, value)| name.len() as u64 + value.len() as u64 + 4)
            .sum::<u64>();
        let request_result =
            self.transport
                .get(&request_endpoint, &headers, &Cancellation::default());
        let (result, status, received) = match request_result {
            Err(error) => {
                let code = match error {
                    TransportError::Cancelled => "cancelled",
                    TransportError::TooLarge => "model_list_too_large",
                    TransportError::Tls | TransportError::Network | TransportError::Timeout => {
                        if endpoint.is_loopback() {
                            "local_program_unavailable"
                        } else {
                            "model_list_unavailable"
                        }
                    }
                    TransportError::NotSent => "model_list_unavailable",
                };
                let status = match error {
                    TransportError::Cancelled => RequestStatus::Cancelled,
                    TransportError::TooLarge => RequestStatus::StreamInvalid,
                    TransportError::Tls | TransportError::Network | TransportError::Timeout
                        if endpoint.is_loopback() =>
                    {
                        RequestStatus::LocalProgramUnavailable
                    }
                    _ => RequestStatus::NetworkTls,
                };
                (Err(code), status, 0)
            }
            Ok(response) if (300..400).contains(&response.status) => (
                Err("redirect_refused"),
                RequestStatus::StreamError,
                response.bytes_received,
            ),
            Ok(response) if !(200..300).contains(&response.status) => {
                let status = match response.status {
                    400 => RequestStatus::Http400,
                    401 => RequestStatus::Http401,
                    402 => RequestStatus::Http402,
                    403 => RequestStatus::Http403,
                    404 => RequestStatus::Http404,
                    429 => RequestStatus::RateLimited,
                    _ => RequestStatus::StreamError,
                };
                (
                    Err("model_list_unavailable"),
                    status,
                    response.bytes_received,
                )
            }
            Ok(response) => {
                let parsed = super::providers::registry::parse_model_list(&response.body);
                let status = if parsed.is_ok() {
                    RequestStatus::Success
                } else {
                    RequestStatus::StreamInvalid
                };
                (parsed, status, response.bytes_received)
            }
        };
        let request = RequestAudit {
            action_id: &action_id,
            action_kind: ActionKind::ConnectionTest,
            route: if endpoint.is_loopback() {
                Route::ByokLoopback
            } else {
                Route::ByokCloud
            },
            provider,
            model_requested: if provider == settings.provider {
                &settings.model
            } else {
                ""
            },
        };
        let usage_line = usage::from_request(
            &request,
            RequestObservation {
                call_id,
                seq: 0,
                attempt: 0,
                started_at_ms,
                first_byte_ms: None,
                duration_ms: Some(elapsed_ms(started)),
                status,
                stop_reason: StopReason::Unknown,
                tool_calls: Default::default(),
                bytes_sent: sent,
                bytes_received: received,
                context_est: ContextEstimate {
                    digest_tokens: 0,
                    history_tokens: 0,
                    history_messages_sent: 0,
                    history_messages_total: 0,
                },
                prompt_version: None,
                knowledge_version: None,
            },
            &Usage::default(),
        );
        if let Err(code) = self.store.append_usage(&usage_line) {
            crate::log_warn!(
                "analytics",
                "usage_write_failed",
                "connection test completed without a usage line"
            );
            let _ = code;
        }
        result
    }

    pub(crate) fn set_provider_endpoint(
        &self,
        provider: &str,
        endpoint: &str,
    ) -> Result<AnalyticsPreferences, &'static str> {
        self.cancel_all();
        self.store.set_provider_endpoint(provider, endpoint)
    }

    pub(crate) fn register_custom_endpoint(
        &self,
        endpoint: &str,
    ) -> Result<(String, AnalyticsPreferences), &'static str> {
        self.cancel_all();
        self.store.register_custom_endpoint(endpoint)
    }

    pub(crate) fn set_provider_verified(
        &self,
        provider: &str,
        evidence_sha256: &str,
    ) -> Result<AnalyticsPreferences, &'static str> {
        self.store.set_provider_verified(provider, evidence_sha256)
    }
    pub(crate) fn patch_preferences(
        &self,
        patch: &Value,
    ) -> Result<AnalyticsPreferences, &'static str> {
        let object = patch.as_object().ok_or("settings_patch_invalid")?;
        let mut settings = self.store.preferences()?;
        for (key, value) in object {
            match key.as_str() {
                "ai_on" => {
                    let enabled = value.as_bool().ok_or("settings_patch_invalid")?;
                    if enabled {
                        let endpoint = self
                            .store
                            .provider_endpoint(&settings.provider, &settings)?;
                        if !settings.consent
                            || (!endpoint.is_loopback()
                                && self.store.read_provider_key(&settings.provider)?.is_none())
                            || settings.model.is_empty()
                        {
                            return Err("ai_gate_closed");
                        }
                    }
                    settings.ai_on = enabled;
                    if !enabled {
                        self.cancel_all();
                    }
                }
                "model" => {
                    let model = value.as_str().ok_or("settings_patch_invalid")?;
                    if settings.provider == "anthropic" {
                        Model::parse(model)?;
                    } else if !model.is_empty() {
                        super::providers::registry::validate_model_id(model)?;
                    }
                    settings.model = model.to_owned();
                }
                "provider" => {
                    let provider = value.as_str().ok_or("settings_patch_invalid")?;
                    self.store.provider_endpoint(provider, &settings)?;
                    if settings.provider != provider {
                        self.cancel_all();
                        settings.provider = provider.to_owned();
                        settings.model = if provider == "anthropic" {
                            "claude-opus-5-5".into()
                        } else {
                            String::new()
                        };
                        settings.ai_on = false;
                        settings.consent = false;
                    }
                }
                "show_untested" => {
                    settings.show_untested = value.as_bool().ok_or("settings_patch_invalid")?;
                }
                "tools_mode" => {
                    let mode = value.as_str().ok_or("settings_patch_invalid")?;
                    if !matches!(mode, "unknown" | "supported" | "unsupported") {
                        return Err("settings_patch_invalid");
                    }
                    settings
                        .tools_modes
                        .insert(settings.provider.clone(), mode.to_owned());
                }
                "keep_newest" => {
                    settings.keep_newest =
                        usize::try_from(value.as_u64().ok_or("settings_patch_invalid")?)
                            .map_err(|_| "settings_patch_invalid")?
                }
                "max_bytes" => {
                    settings.max_bytes = value.as_u64().ok_or("settings_patch_invalid")?
                }
                "auto_analyse" => {
                    settings.auto_analyse = value.as_bool().ok_or("settings_patch_invalid")?
                }
                _ => return Err("settings_patch_invalid"),
            }
        }
        self.store.write_preferences(&settings)?;
        self.store.preferences()
    }

    pub(crate) fn prepare_chat(
        &self,
        library: &ReplayLibrary,
        history_entries: &[MatchEntry],
        opendota_entries: &[MatchEntry],
        options: ChatOptions,
    ) -> Result<PreparedChat, &'static str> {
        self.prepare_request(library, history_entries, opendota_entries, options, false)
    }

    pub(crate) fn start_new_chat_from_summary(
        &self,
        match_id: &str,
        summary: &str,
    ) -> Result<String, &'static str> {
        if !lock(&self.active).is_empty() {
            return Err("chat_active");
        }
        self.store.start_new_chat_from_summary(match_id, summary)
    }

    #[allow(clippy::too_many_arguments)] // flat argument list is the established call shape here; a params struct would change every call site
    pub(crate) fn prepare_report(
        &self,
        library: &ReplayLibrary,
        history_entries: &[MatchEntry],
        opendota_entries: &[MatchEntry],
        match_id: String,
        selected_hero: Option<String>,
        scrubber_time_s: Option<f64>,
        regenerate: bool,
    ) -> Result<ReportPreparation, &'static str> {
        let prepared = self.prepare_request(library, history_entries, opendota_entries, ChatOptions {
            match_id,
            question: "Write the saved match analysis described by RULES v2. Analyze lanes, the mid and late phases, key teamfights, and what the selected hero could change. Cite each claim.".into(),
            selected_hero,
            scrubber_time_s,
        }, true)?;
        let cache_key = report_cache_key(
            &prepared.bundle_hash,
            &prepared.model,
            PROMPT_VERSION,
            KNOWLEDGE_VERSION,
        );
        if !regenerate {
            if let Ok(reports) = self.store.list_ai_reports(&prepared.match_id) {
                for summary in reports {
                    if summary.meta.cache_key == cache_key
                        && report_stale_reasons(
                            &summary.meta,
                            &prepared.bundle_hash,
                            KNOWLEDGE_VERSION,
                            prepared.own_hero.as_deref(),
                        )
                        .is_empty()
                    {
                        if let Ok(report) =
                            self.store.read_ai_report(&prepared.match_id, &summary.id)
                        {
                            lock(&self.active).remove(&prepared.request_id);
                            return Ok(ReportPreparation::Cached(report));
                        }
                    }
                }
            }
        }
        Ok(ReportPreparation::Request(prepared))
    }

    fn prepare_request(
        &self,
        library: &ReplayLibrary,
        history_entries: &[MatchEntry],
        opendota_entries: &[MatchEntry],
        options: ChatOptions,
        report: bool,
    ) -> Result<PreparedChat, &'static str> {
        let settings = self.store.preferences()?;
        if !settings.ai_on {
            return Err("ai_off");
        }
        if !settings.consent {
            return Err("consent_required");
        }
        let endpoint = self
            .store
            .provider_endpoint(&settings.provider, &settings)?;
        if settings.provider == "anthropic" {
            Model::parse(&settings.model)?;
        } else {
            super::providers::registry::validate_model_id(&settings.model)?;
        }
        let key = match self.store.read_provider_key(&settings.provider)? {
            Some(bytes) => String::from_utf8(bytes).map_err(|_| "key_invalid")?,
            None if endpoint.is_loopback() => String::new(),
            None => return Err("key_required"),
        };
        if options.question.trim().is_empty() || options.question.len() > 8 * 1024 {
            return Err("question_invalid");
        }
        let gsi = find_gsi_match(&self.store, &options.match_id, history_entries);
        let own_hero = gsi
            .and_then(|entry| entry.hero.clone())
            .or_else(|| self.store.own_hero(&options.match_id));
        let bundle = library.open_bundle(&options.match_id).ok();
        let (mut digest, bundle_hash) = if let Some(bundle) = bundle.as_ref() {
            let bundle_hash = knowledge::bundle_hash(&bundle.manifest)?;
            let match_key = self.store.match_key(&options.match_id).ok();
            let lane_history = self.lane_history_records();
            let digest = knowledge::build_with_sources(
                &KnowledgeInput {
                    manifest: &bundle.manifest,
                    match_data: &bundle.match_data,
                    world: &bundle.world,
                },
                match_key.as_deref(),
                history_entries,
                opendota_entries,
                &lane_history,
                own_hero.as_deref(),
            )?;
            log_match_result_conflict(&digest);
            self.capture_lane_history(&bundle_hash, &digest, own_hero.as_deref());
            let bytes = knowledge::canonical_bytes(&digest)?;
            self.store.write_knowledge(
                &options.match_id,
                &bundle_hash,
                KNOWLEDGE_VERSION,
                &bytes,
            )?;
            (digest, bundle_hash)
        } else {
            if report {
                return Err("replay_removed");
            }
            let (meta, digest) = self
                .store
                .read_latest_knowledge(&options.match_id)?
                .ok_or("bundle_unavailable")?;
            (digest, meta.bundle_hash)
        };
        knowledge::remove_personal_fields(&mut digest);
        let viewer = knowledge::session_viewer(&digest, own_hero.as_deref(), gsi);
        let notes = self
            .store
            .list_notes(&options.match_id, &summary_markdown(&digest))?;
        let current_own = viewer
            .get("own_hero")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let latest_report = self
            .store
            .list_ai_reports(&options.match_id)
            .ok()
            .and_then(|reports| reports.first().cloned())
            .and_then(|summary| {
                self.store
                    .read_ai_report(&options.match_id, &summary.id)
                    .ok()
                    .map(|mut report| {
                        report.meta.stale = !report_stale_reasons(
                            &report.meta,
                            &bundle_hash,
                            KNOWLEDGE_VERSION,
                            current_own.as_deref(),
                        )
                        .is_empty();
                        report
                    })
            });
        let tools_mode = match settings
            .tools_modes
            .get(&settings.provider)
            .map(String::as_str)
        {
            Some("supported") => ToolsMode::Supported,
            Some("unsupported") => ToolsMode::Unsupported,
            _ if settings.provider == "anthropic" => ToolsMode::Supported,
            _ => ToolsMode::Unknown,
        };
        let tools_available = tools_mode == ToolsMode::Supported && settings.provider != "qwen";
        let mut tool_defs = tools::definitions(tools_available);
        if report {
            tool_defs.retain(|tool| tool.get("name").and_then(Value::as_str) != Some("write_note"));
        }
        let context = build_context_blocks(
            &digest,
            Some(&viewer),
            &notes,
            latest_report.as_ref(),
            tools_available,
        )?;
        let selected_hero = options
            .selected_hero
            .as_deref()
            .and_then(|selected| {
                digest
                    .get("heroes")
                    .and_then(Value::as_array)
                    .and_then(|heroes| {
                        heroes
                            .iter()
                            .find(|hero| hero.get("id").and_then(Value::as_str) == Some(selected))
                    })
            })
            .and_then(|hero| hero.get("hero").and_then(Value::as_str))
            .map(str::to_owned)
            .or_else(|| {
                current_own
                    .as_deref()
                    .and_then(|id| {
                        digest
                            .get("heroes")
                            .and_then(Value::as_array)
                            .and_then(|heroes| {
                                heroes
                                    .iter()
                                    .find(|hero| hero.get("id").and_then(Value::as_str) == Some(id))
                            })
                    })
                    .and_then(|hero| hero.get("hero").and_then(Value::as_str))
                    .map(str::to_owned)
            });
        let history = if report {
            Vec::new()
        } else {
            self.store.chat(&options.match_id)?
        };
        let history_prefix_len = history.len();
        let request_history = history_for_request(
            &history,
            &settings.provider,
            &settings.model,
            history_prefix_len,
        )?;
        if estimate_history_tokens(&request_history) > HISTORY_TOKEN_BUDGET {
            return Err("history_budget_exceeded");
        }
        let bytes = crate::secrets::random::<16>().ok_or("request_id_unavailable")?;
        let request_id = bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let action_id = ids::uuid_v7()?;
        let cancellation = Cancellation::default();
        lock(&self.active).insert(request_id.clone(), cancellation.clone());
        Ok(PreparedChat {
            request_id,
            action_id,
            match_id: options.match_id,
            provider_id: settings.provider.clone(),
            key,
            endpoint,
            model: settings.model.clone(),
            tools_mode,
            tool_defs,
            context,
            digest,
            bundle,
            bundle_hash,
            own_hero: current_own,
            question: options.question,
            selected_hero,
            scrubber_time_s: options.scrubber_time_s,
            report,
            action_kind: if report {
                ActionKind::Report
            } else {
                ActionKind::ChatQuestion
            },
            history,
            history_prefix_len,
            cancellation,
        })
    }

    pub(crate) fn spawn_chat(&self, prepared: PreparedChat, app: tauri::AppHandle) {
        let match_barrier = app.state::<crate::AppState>().match_active.clone();
        self.spawn_chat_with_barrier(prepared, app, match_barrier);
    }

    fn spawn_chat_with_barrier(
        &self,
        prepared: PreparedChat,
        app: tauri::AppHandle,
        match_barrier: Arc<dyn Fn() -> bool + Send + Sync>,
    ) {
        if !prepared.report
            && self
                .store
                .append_user_message(
                    &prepared.match_id,
                    &prepared.action_id,
                    &prepared.question,
                    prepared.scrubber_time_s,
                    prepared.selected_hero.clone(),
                    &prepared.provider_id,
                    &prepared.model,
                )
                .is_err()
        {
            lock(&self.active).remove(&prepared.request_id);
            self.complete_error(
                &prepared.request_id,
                ApiError::Stream("chat_storage_failed".into()),
                None,
                Some(&prepared.cancellation),
                &app,
            );
            return;
        }
        let service = self.clone();
        let request_id = prepared.request_id.clone();
        let failed_action = (!prepared.report).then(|| {
            (
                prepared.match_id.clone(),
                prepared.action_id.clone(),
                prepared.provider_id.clone(),
                prepared.model.clone(),
            )
        });
        let thread_request_id = request_id.clone();
        let thread_app = app.clone();
        let spawned = thread::Builder::new()
            .name("analytics-claude-chat".to_owned())
            .spawn(move || {
                let stop_monitor = Arc::new(AtomicBool::new(false));
                let monitor = watch_match_barrier(
                    prepared.cancellation.clone(),
                    match_barrier,
                    service.transport.clone(),
                    stop_monitor.clone(),
                );
                if monitor.is_err() {
                    prepared
                        .cancellation
                        .cancel_if_barrier_monitor_unavailable();
                }
                service.run_chat(prepared, &thread_app);
                stop_monitor.store(true, Ordering::Release);
                if let Ok(monitor) = monitor {
                    let _ = monitor.join();
                }
                lock(&service.active).remove(&thread_request_id);
            });
        if spawned.is_err() {
            if let Some((match_id, action_id, provider, model)) = failed_action {
                let _ = self.store.finish_chat_action(
                    &match_id,
                    &action_id,
                    "",
                    MessageStatus::Failed,
                    &provider,
                    &model,
                    Vec::new(),
                );
            }
            lock(&self.active).remove(&request_id);
            let _ = app.emit(
                "analytics://complete",
                json!({"request_id":request_id,"error":ApiError::NetworkTls.renderer_text()}),
            );
        }
    }

    fn build_request(
        &self,
        prepared: &PreparedChat,
        history: &[Value],
        question: Option<&str>,
        anthropic_static: Option<&super::providers::anthropic::StaticRequestParts>,
        include_anthropic_tools: bool,
    ) -> Result<OutgoingRequest, &'static str> {
        let history = history_for_request(
            history,
            &prepared.provider_id,
            &prepared.model,
            prepared.history_prefix_len,
        )?;
        let volatile = question
            .map(|_| format_volatile(prepared.scrubber_time_s, prepared.selected_hero.as_deref()));
        if prepared.provider_id == "anthropic" {
            let input = RequestInput {
                key: &prepared.key,
                model: Model::parse(&prepared.model)?,
                rules: &prepared.context.rules,
                digest: &prepared.context.digest,
                session: &prepared.context.session,
                question,
                volatile: volatile.as_deref().unwrap_or(""),
                history: &history,
                tools: &prepared.tool_defs,
            };
            if let Some(static_parts) = anthropic_static {
                super::providers::anthropic::build_request_with_static(
                    &input,
                    static_parts,
                    include_anthropic_tools,
                )
            } else {
                AnthropicAdapter.build(&input)
            }
        } else {
            OpenAiCompatAdapter.build(&OpenAiRequestInput {
                provider: &prepared.provider_id,
                model: &prepared.model,
                key: (!prepared.key.is_empty()).then_some(prepared.key.as_str()),
                rules: &prepared.context.rules,
                digest: &prepared.context.digest,
                session: &prepared.context.session,
                question,
                volatile: volatile.as_deref().unwrap_or(""),
                history: &history,
                tools: &prepared.tool_defs,
                tools_mode: prepared.tools_mode,
            })
        }
    }

    fn anthropic_static_parts(
        &self,
        prepared: &PreparedChat,
    ) -> Result<Option<super::providers::anthropic::StaticRequestParts>, &'static str> {
        if prepared.provider_id != "anthropic" {
            return Ok(None);
        }
        let input = RequestInput {
            key: &prepared.key,
            model: Model::parse(&prepared.model)?,
            rules: &prepared.context.rules,
            digest: &prepared.context.digest,
            session: &prepared.context.session,
            question: None,
            volatile: "",
            history: &[],
            tools: &prepared.tool_defs,
        };
        super::providers::anthropic::static_request_parts(&input).map(Some)
    }

    fn tool_rejection_fallback_request(
        &self,
        prepared: &PreparedChat,
        prior_history: &[Value],
        anthropic_static: Option<&super::providers::anthropic::StaticRequestParts>,
    ) -> Result<OutgoingRequest, &'static str> {
        self.build_request(
            prepared,
            prior_history,
            Some(&prepared.question),
            anthropic_static,
            false,
        )
    }

    fn prepare_tool_rejection_fallback(
        &self,
        rejected: &ApiError,
        prepared: &mut PreparedChat,
        prior_history: &[Value],
    ) -> Result<
        (
            OutgoingRequest,
            Option<super::providers::anthropic::StaticRequestParts>,
        ),
        &'static str,
    > {
        if !tool_call_rejected(rejected) || prepared.tools_mode == ToolsMode::Unsupported {
            return Err("tool_rejection_not_applicable");
        }

        prepared.tools_mode = ToolsMode::Unsupported;
        prepared.tool_defs.clear();
        let mut session: Value =
            serde_json::from_str(&prepared.context.session).map_err(|_| "context_invalid")?;
        session["tool_support"] = Value::from(
            "provider rejected tool calling; answer from the digest only and state when a needed detail cannot be looked up",
        );
        prepared.context.session =
            serde_json::to_string(&session).map_err(|_| "context_invalid")?;

        let anthropic_static = self.anthropic_static_parts(prepared)?;
        let fallback = self.tool_rejection_fallback_request(
            prepared,
            prior_history,
            anthropic_static.as_ref(),
        )?;
        let body: Value = serde_json::from_slice(&fallback.body).map_err(|_| "request_invalid")?;
        let messages = body
            .get("messages")
            .and_then(Value::as_array)
            .ok_or("request_invalid")?;
        prepared.history = messages
            .iter()
            .cloned()
            .map(|message| chat_entry(&prepared.provider_id, &prepared.model, message))
            .collect();
        prepared.history_prefix_len = 0;
        Ok((fallback, anthropic_static))
    }

    fn context_estimate(
        &self,
        prepared: &PreparedChat,
        history: &[Value],
    ) -> Result<ContextEstimate, &'static str> {
        let projected = history_for_request(
            history,
            &prepared.provider_id,
            &prepared.model,
            prepared.history_prefix_len,
        )?;
        Ok(ContextEstimate {
            digest_tokens: (prepared.context.digest.len() / HISTORY_ESTIMATED_BYTES_PER_TOKEN)
                as u64,
            history_tokens: estimate_history_tokens(&projected) as u64,
            history_messages_sent: projected.len() as u64,
            history_messages_total: history.len() as u64,
        })
    }

    pub(crate) fn cancel(&self, request_id: &str) {
        if let Some(cancellation) = lock(&self.active).get(request_id) {
            cancellation.cancel();
        }
        self.transport.cancel_current();
    }

    pub(crate) fn cancel_all(&self) {
        for cancellation in lock(&self.active).values() {
            cancellation.cancel();
        }
        self.transport.cancel_current();
    }

    fn remember_tools_mode(&self, provider: &str, mode: &str) -> Result<(), &'static str> {
        if !matches!(mode, "unknown" | "supported" | "unsupported") {
            return Err("settings_patch_invalid");
        }
        let mut settings = self.store.preferences()?;
        settings
            .tools_modes
            .insert(provider.to_owned(), mode.to_owned());
        self.store.write_preferences(&settings)
    }

    pub(crate) fn list_notes(
        &self,
        library: &ReplayLibrary,
        match_id: &str,
        history: &[MatchEntry],
        opendota_history: &[MatchEntry],
    ) -> Result<Vec<super::store::NoteRow>, &'static str> {
        let summary = self.system_summary(library, match_id, history, opendota_history);
        self.store.list_notes(match_id, &summary)
    }

    pub(crate) fn lane_calibration_report(&self) -> Result<Value, &'static str> {
        Ok(self.lane_history.calibration_report()?.unwrap_or_else(|| {
            json!({
                "available":false,
                "reason":"calibration_not_run"
            })
        }))
    }

    pub(crate) fn run_lane_calibration(
        &self,
        library: &ReplayLibrary,
        local_history: &[MatchEntry],
        opendota_history: &[MatchEntry],
    ) -> Result<Value, &'static str> {
        if self.lane_history.calibration_report()?.is_some() {
            return Err("lane_calibration_already_exists");
        }
        let mut bundle_index = Vec::new();
        for entry in library.list()?.matches {
            if !matches!(entry.status, crate::replay_library::ReplayStatus::Ready) {
                continue;
            }
            let Ok(bundle) = library.open_bundle(&entry.match_id) else {
                continue;
            };
            let game_mode = bundle
                .match_data
                .pointer("/meta/game_mode")
                .and_then(Value::as_u64);
            if !lane_expectation::is_standard_mode(game_mode) {
                continue;
            }
            let hash = knowledge::bundle_hash(&bundle.manifest)?;
            bundle_index.push((
                entry.match_id,
                hash,
                entry.parse_time_unix_ms.unwrap_or(entry.created_at_unix_ms),
            ));
        }
        bundle_index.sort_by_key(|(_, _, analysis_time)| *analysis_time);
        let bundle_hashes = bundle_index
            .iter()
            .map(|(_, hash, _)| hash.clone())
            .collect::<Vec<_>>();
        let mut lanes = Vec::<CalibrationLane>::new();
        for (match_id, expected_hash, _) in bundle_index {
            let bundle = library
                .open_bundle(&match_id)
                .map_err(|_| "calibration_bundle_unavailable")?;
            if knowledge::bundle_hash(&bundle.manifest)? != expected_hash {
                return Err("calibration_bundle_changed");
            }
            let gsi = find_gsi_match(&self.store, &match_id, local_history);
            let own_hero = gsi
                .and_then(|entry| entry.hero.clone())
                .or_else(|| self.store.own_hero(&match_id));
            let match_key = self.store.match_key(&match_id).ok();
            let digest = knowledge::build_with_sources(
                &KnowledgeInput {
                    manifest: &bundle.manifest,
                    match_data: &bundle.match_data,
                    world: &bundle.world,
                },
                match_key.as_deref(),
                local_history,
                opendota_history,
                &[],
                own_hero.as_deref(),
            )?;
            let winner = digest
                .pointer("/meta/result/winner")
                .and_then(Value::as_str)
                .map(str::to_owned);
            for lane in digest
                .get("lanes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(score) = lane.pointer("/score/value").and_then(Value::as_f64) else {
                    continue;
                };
                let Some(name) = lane.get("lane").and_then(Value::as_str) else {
                    continue;
                };
                lanes.push(CalibrationLane {
                    bundle_hash: expected_hash.clone(),
                    lane: name.to_owned(),
                    shape: lane
                        .get("shape")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_owned(),
                    score,
                    components: lane
                        .pointer("/score/components")
                        .cloned()
                        .unwrap_or(Value::Null),
                    components_used: lane
                        .pointer("/score/components_used")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect(),
                    raw_outcome: lane
                        .get("outcome")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    winner: winner.clone(),
                });
            }
        }
        let report = lane_expectation::calibration_report(&lanes, &bundle_hashes)?;
        let bytes = serde_json::to_vec(&report).map_err(|_| "calibration_serialization_failed")?;
        self.lane_history.write_calibration_report(&bytes)?;
        Ok(report)
    }

    pub(crate) fn start_lane_coach_review(
        &self,
        library: &ReplayLibrary,
        local_history: &[MatchEntry],
        opendota_history: &[MatchEntry],
    ) -> Result<Value, &'static str> {
        let calibration = self
            .lane_history
            .calibration_report()?
            .ok_or("lane_calibration_required")?;
        let calibration_hashes = calibration
            .get("bundle_hashes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<BTreeSet<_>>();
        let mut entries = library.list()?.matches;
        entries.sort_by_key(|entry| entry.parse_time_unix_ms.unwrap_or(entry.created_at_unix_ms));
        let lane_history = self.lane_history_records();
        let mut candidates = Vec::new();
        for entry in entries {
            if !matches!(entry.status, crate::replay_library::ReplayStatus::Ready) {
                continue;
            }
            let Ok(bundle) = library.open_bundle(&entry.match_id) else {
                continue;
            };
            let mode = bundle
                .match_data
                .pointer("/meta/game_mode")
                .and_then(Value::as_u64);
            if !lane_expectation::is_standard_mode(mode) {
                continue;
            }
            let hash = knowledge::bundle_hash(&bundle.manifest)?;
            if calibration_hashes.contains(hash.as_str()) {
                continue;
            }
            let gsi = find_gsi_match(&self.store, &entry.match_id, local_history);
            let own_hero = gsi
                .and_then(|history| history.hero.clone())
                .or_else(|| self.store.own_hero(&entry.match_id));
            let match_key = self.store.match_key(&entry.match_id).ok();
            let digest = knowledge::build_with_sources(
                &KnowledgeInput {
                    manifest: &bundle.manifest,
                    match_data: &bundle.match_data,
                    world: &bundle.world,
                },
                match_key.as_deref(),
                local_history,
                opendota_history,
                &lane_history,
                own_hero.as_deref(),
            )?;
            let patch = digest
                .pointer("/meta/patch")
                .and_then(Value::as_str)
                .map(str::to_owned);
            for lane in digest
                .get("lanes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let has_expert = lane
                    .pointer("/expectation/sources")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .any(|source| {
                        matches!(
                            source.get("kind").and_then(Value::as_str),
                            Some("expert_pair" | "expert_tags")
                        )
                    });
                if !has_expert {
                    continue;
                }
                let Some(table_tier) = lane
                    .pointer("/expectation/expert_tier")
                    .and_then(Value::as_f64)
                else {
                    continue;
                };
                let Some(model_verdict) = lane.pointer("/verdict/label").and_then(Value::as_str)
                else {
                    continue;
                };
                let heroes = |side: &str| {
                    lane.get(side)
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(|hero| ReviewHero {
                            hero: hero
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("— ไม่ทราบ")
                                .to_owned(),
                            role: hero.get("role").and_then(Value::as_str).map(str::to_owned),
                        })
                        .collect::<Vec<_>>()
                };
                let score = lane.get("score").cloned().unwrap_or(Value::Null);
                let raw = json!({
                    "score":score.get("value").cloned().unwrap_or(Value::Null),
                    "components":score.get("components").cloned().unwrap_or(Value::Null),
                    "components_used":score.get("components_used").cloned().unwrap_or(Value::Null),
                    "nw_diff_10":lane.get("nw_diff_10").cloned().unwrap_or(Value::Null),
                    "xp_diff_10":lane.get("xp_diff_10").cloned().unwrap_or(Value::Null),
                    "lh_10":lane.get("lh_10").cloned().unwrap_or(Value::Null),
                    "dn_10":lane.get("dn_10").cloned().unwrap_or(Value::Null),
                    "deaths_to_10":score.get("deaths_to_10").cloned().unwrap_or(Value::Null),
                    "t1_hp_pct":score.get("t1_hp_pct").cloned().unwrap_or(Value::Null),
                    "raw_outcome":lane.get("outcome").cloned().unwrap_or(Value::Null),
                    "trial_label":lane.get("label").cloned().unwrap_or(Value::Null)
                });
                candidates.push(ReviewCandidate {
                    bundle_hash: hash.clone(),
                    lane: lane
                        .get("lane")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_owned(),
                    patch: patch.clone(),
                    shape: lane
                        .get("shape")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_owned(),
                    radiant: heroes("radiant"),
                    dire: heroes("dire"),
                    raw,
                    expectation: lane.get("expectation").cloned().unwrap_or(Value::Null),
                    table_tier,
                    model_verdict: model_verdict.to_owned(),
                    constants_version: lane
                        .pointer("/constants/version")
                        .and_then(Value::as_u64)
                        .and_then(|value| u32::try_from(value).ok())
                        .unwrap_or(0),
                    constants_hash: lane
                        .pointer("/constants/hash")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                });
            }
        }
        let required = lane_expectation::config_integer("/sampling/coach_review_lanes");
        let session = CoachReviewSession::start(candidates, required)?;
        let current = session.current();
        *lock(&self.coach_review) = Some(session);
        Ok(current)
    }

    pub(crate) fn lane_coach_review_current(&self) -> Result<Value, &'static str> {
        lock(&self.coach_review)
            .as_ref()
            .map(CoachReviewSession::current)
            .ok_or("coach_review_not_started")
    }

    pub(crate) fn lane_coach_review_submit_blind(&self, tier: i32) -> Result<Value, &'static str> {
        lock(&self.coach_review)
            .as_mut()
            .ok_or("coach_review_not_started")?
            .submit_blind(tier)
    }

    pub(crate) fn lane_coach_review_submit_half_blind(
        &self,
        verdict: &str,
    ) -> Result<Value, &'static str> {
        lock(&self.coach_review)
            .as_mut()
            .ok_or("coach_review_not_started")?
            .submit_half_blind(verdict)
    }

    pub(crate) fn lane_coach_review_next(&self) -> Result<Value, &'static str> {
        lock(&self.coach_review)
            .as_mut()
            .ok_or("coach_review_not_started")?
            .next()
    }

    pub(crate) fn lane_coach_review_export(&self) -> Result<Value, &'static str> {
        lock(&self.coach_review)
            .as_ref()
            .ok_or("coach_review_not_started")?
            .export()
    }

    pub(crate) fn knowledge_snapshot(
        &self,
        library: &ReplayLibrary,
        match_id: &str,
        history: &[MatchEntry],
        opendota_history: &[MatchEntry],
    ) -> Result<Value, &'static str> {
        let mut timing = SnapshotTiming::start();
        let gsi = find_gsi_match(&self.store, match_id, history);
        let own_hero = gsi
            .and_then(|entry| entry.hero.clone())
            .or_else(|| self.store.own_hero(match_id));
        timing.mark("prep");
        let opened = library.open_bundle(match_id);
        timing.mark("open_bundle");
        let (mut digest, bundle_hash, bundle_available, personal_averages) = match opened {
            Ok(bundle) => {
                let bundle_hash = knowledge::bundle_hash(&bundle.manifest)?;
                let match_key = self.store.match_key(match_id).ok();
                let lane_history = self.lane_history_records();
                let digest = knowledge::build_with_sources(
                    &KnowledgeInput {
                        manifest: &bundle.manifest,
                        match_data: &bundle.match_data,
                        world: &bundle.world,
                    },
                    match_key.as_deref(),
                    history,
                    opendota_history,
                    &lane_history,
                    own_hero.as_deref(),
                )?;
                let personal_averages = lane_expectation::personal_averages(&digest, &lane_history);
                timing.mark("build_digest");
                self.capture_lane_history(&bundle_hash, &digest, own_hero.as_deref());
                log_match_result_conflict(&digest);
                timing.mark("capture_lane_history");
                let bytes = knowledge::canonical_bytes(&digest)?;
                self.store
                    .write_knowledge(match_id, &bundle_hash, KNOWLEDGE_VERSION, &bytes)?;
                timing.mark("write_knowledge");
                (digest, bundle_hash, true, personal_averages)
            }
            Err(_) => {
                let (meta, digest) = self
                    .store
                    .read_latest_knowledge(match_id)?
                    .ok_or("bundle_unavailable")?;
                let lane_history = self.lane_history_records();
                let personal_averages = lane_expectation::personal_averages(&digest, &lane_history);
                (digest, meta.bundle_hash, false, personal_averages)
            }
        };
        knowledge::remove_personal_fields(&mut digest);
        let note_index = self
            .store
            .list_notes(match_id, &summary_markdown(&digest))?;
        let history_tokens = self
            .store
            .chat(match_id)
            .ok()
            .and_then(|history| {
                let preferences = self.store.preferences().ok()?;
                let projected = history_for_request(
                    &history,
                    &preferences.provider,
                    &preferences.model,
                    history.len(),
                )
                .ok()?;
                Some(estimate_history_tokens(&projected))
            })
            .unwrap_or(0);
        let viewer = knowledge::session_viewer(&digest, own_hero.as_deref(), gsi);
        let own = viewer.get("own_hero").and_then(Value::as_str);
        let reports = self
            .store
            .list_ai_reports(match_id)?
            .into_iter()
            .map(|summary| {
                let reasons =
                    report_stale_reasons(&summary.meta, &bundle_hash, KNOWLEDGE_VERSION, own);
                let mut meta = serde_json::to_value(&summary.meta).unwrap_or(Value::Null);
                meta["stale"] = json!(!reasons.is_empty());
                json!({"id":summary.id,"meta":meta,"stale_reasons":reasons})
            })
            .collect::<Vec<_>>();
        timing.mark("tail");
        timing.finish(bundle_available);
        Ok(json!({
            "digest":digest,
            "bundle_hash":bundle_hash,
            "bundle_available":bundle_available,
            "own_hero_id":own,
            "viewer":viewer,
            "personal_averages":personal_averages,
            "notes":note_index,
            "reports":reports,
            "chat_history_estimated_tokens":history_tokens,
            "chat_history_token_budget":HISTORY_TOKEN_BUDGET,
            "chat_history_over_budget":history_tokens>HISTORY_TOKEN_BUDGET,
            "provisional_threshold_label":"เกณฑ์ชั่วคราว",
            "report_cost_estimate_usd":null,
            "report_cost_reason":"provider token pricing is not verified in this build"
        }))
    }

    pub(crate) fn read_saved_analysis(
        &self,
        match_id: &str,
        id: &str,
    ) -> Result<Value, &'static str> {
        if let Ok(report) = self.store.read_ai_report(match_id, id) {
            return Ok(
                json!({"id":report.id,"kind":"ai_report","markdown":report.markdown,"meta":report.meta}),
            );
        }
        let markdown = self.store.read_note(match_id, id)?;
        Ok(json!({"id":id,"kind":"note","markdown":markdown}))
    }

    pub(crate) fn system_summary(
        &self,
        library: &ReplayLibrary,
        match_id: &str,
        history: &[MatchEntry],
        opendota_history: &[MatchEntry],
    ) -> String {
        if let Ok(bundle) = library.open_bundle(match_id) {
            let gsi = find_gsi_match(&self.store, match_id, history);
            let own_hero = gsi
                .and_then(|entry| entry.hero.clone())
                .or_else(|| self.store.own_hero(match_id));
            let match_key = self.store.match_key(match_id).ok();
            let lane_history = self.lane_history_records();
            if let Ok(digest) = knowledge::build_with_sources(
                &KnowledgeInput {
                    manifest: &bundle.manifest,
                    match_data: &bundle.match_data,
                    world: &bundle.world,
                },
                match_key.as_deref(),
                history,
                opendota_history,
                &lane_history,
                own_hero.as_deref(),
            ) {
                if let Ok(hash) = knowledge::bundle_hash(&bundle.manifest) {
                    self.capture_lane_history(&hash, &digest, own_hero.as_deref());
                }
                if let (Ok(hash), Ok(bytes)) = (
                    knowledge::bundle_hash(&bundle.manifest),
                    knowledge::canonical_bytes(&digest),
                ) {
                    let _ = self
                        .store
                        .write_knowledge(match_id, &hash, KNOWLEDGE_VERSION, &bytes);
                    return summary_markdown(&digest);
                }
            }
        }
        self.store
            .read_latest_knowledge(match_id)
            .ok()
            .flatten()
            .map(|(_, mut digest)| {
                knowledge::remove_personal_fields(&mut digest);
                summary_markdown(&digest)
            })
            .unwrap_or_else(|| {
                "# สรุปแมตช์\n\nรีเพลย์ถูกนำออกจากคลังแล้ว และยังไม่มี digest ที่จัดเก็บไว้.".to_owned()
            })
    }

    fn run_chat(&self, mut prepared: PreparedChat, app: &tauri::AppHandle) {
        let mut usage_total = UsageTotal::default();
        let mut bytes_sent = 0_u64;
        let mut bytes_received = 0_u64;
        let mut display_text = String::new();
        let prior_history = prepared.history.clone();
        let mut anthropic_static = match self.anthropic_static_parts(&prepared) {
            Ok(parts) => parts,
            Err(code) => {
                if !prepared.report {
                    let _ = self.store.finish_chat_action(
                        &prepared.match_id,
                        &prepared.action_id,
                        "",
                        MessageStatus::Failed,
                        &prepared.provider_id,
                        &prepared.model,
                        Vec::new(),
                    );
                }
                self.complete_error(
                    &prepared.request_id,
                    ApiError::Stream(code.into()),
                    None,
                    Some(&prepared.cancellation),
                    app,
                );
                return;
            }
        };
        let first = self.build_request(
            &prepared,
            &prepared.history,
            Some(&prepared.question),
            anthropic_static.as_ref(),
            true,
        );
        let mut outgoing = match first {
            Ok(request) => request,
            Err(code) => {
                if !prepared.report {
                    let _ = self.store.finish_chat_action(
                        &prepared.match_id,
                        &prepared.action_id,
                        "",
                        MessageStatus::Failed,
                        &prepared.provider_id,
                        &prepared.model,
                        Vec::new(),
                    );
                }
                self.complete_error(
                    &prepared.request_id,
                    ApiError::Stream(code.into()),
                    None,
                    Some(&prepared.cancellation),
                    app,
                );
                return;
            }
        };
        let Some(user_message) = serde_json::from_slice::<Value>(&outgoing.body)
            .ok()
            .and_then(|body| {
                body.get("messages")
                    .and_then(Value::as_array)
                    .and_then(|messages| messages.last())
                    .cloned()
            })
        else {
            if !prepared.report {
                let _ = self.store.finish_chat_action(
                    &prepared.match_id,
                    &prepared.action_id,
                    "",
                    MessageStatus::Failed,
                    &prepared.provider_id,
                    &prepared.model,
                    Vec::new(),
                );
            }
            self.complete_error(
                &prepared.request_id,
                ApiError::Stream("request_serialization_failed".into()),
                None,
                Some(&prepared.cancellation),
                app,
            );
            return;
        };
        prepared.history.push(chat_entry(
            &prepared.provider_id,
            &prepared.model,
            user_message,
        ));
        let mut tool_rounds = 0_u8;
        let mut final_error: Option<ApiError>;
        let mut created_notes = Vec::new();
        let mut report_markdown = String::new();
        let mut total_tool_calls = 0_u32;
        let mut request_seq = 0_u32;
        let mut next_attempt = 0_u16;
        'conversation: loop {
            if prepared.cancellation.is_cancelled() {
                final_error = Some(ApiError::Cancelled);
                break;
            }
            let context_est = match self.context_estimate(&prepared, &prepared.history) {
                Ok(estimate) => estimate,
                Err(code) => {
                    final_error = Some(ApiError::Stream(code.into()));
                    break;
                }
            };
            let mut streamed = match self.send_request(
                &outgoing,
                &prepared,
                app,
                request_seq,
                next_attempt,
                context_est,
                &mut display_text,
                &mut bytes_sent,
                &mut bytes_received,
            ) {
                Ok(message) => {
                    next_attempt = 0;
                    message
                }
                Err((error, next_attempt_after_failure)) => {
                    if tool_call_rejected(&error) && prepared.tools_mode != ToolsMode::Unsupported {
                        let _ = self.remember_tools_mode(&prepared.provider_id, "unsupported");
                        next_attempt = next_attempt_after_failure;
                        match self.prepare_tool_rejection_fallback(
                            &error,
                            &mut prepared,
                            &prior_history,
                        ) {
                            Ok((without_tools, rebuilt_static)) => {
                                anthropic_static = rebuilt_static;
                                outgoing = without_tools;
                                continue 'conversation;
                            }
                            Err(code) => {
                                final_error = Some(ApiError::Stream(code.into()));
                                break;
                            }
                        }
                    }
                    final_error = Some(error);
                    break;
                }
            };
            request_seq = request_seq.saturating_add(1);
            usage_total.add(&streamed.usage);
            let tools = append_assistant_turn(
                &mut prepared.history,
                &prepared.provider_id,
                &prepared.model,
                &mut streamed,
            );
            total_tool_calls = total_tool_calls.saturating_add(tools.len() as u32);
            report_markdown.push_str(&text_from_content(&streamed.content));
            match streamed.stop_reason.as_deref() {
                Some("max_tokens") => {
                    final_error = Some(ApiError::MaxTokens);
                    break;
                }
                Some("refusal") => {
                    // The nullable stop_details are read defensively and never shown or logged.
                    let _safe_details = streamed
                        .stop_details
                        .as_ref()
                        .and_then(|details| serde_json::to_string(details).ok())
                        .map(|text| text.replace(&prepared.key, "[redacted]"));
                    final_error = Some(ApiError::Refusal);
                    break;
                }
                Some("tool_use") => {
                    if prepared.cancellation.is_cancelled() {
                        final_error = Some(ApiError::Cancelled);
                        break 'conversation;
                    }
                    tool_rounds = tool_rounds.saturating_add(1);
                    let over_round_limit = tool_round_limit_reached(tool_rounds);
                    let mut results = Vec::new();
                    let tool_blocks = prepared
                        .history
                        .last()
                        .and_then(|entry| entry.get("message").or(Some(entry)))
                        .and_then(|message| message.get("content"))
                        .and_then(Value::as_array)
                        .map(|blocks| {
                            blocks
                                .iter()
                                .filter(|block| {
                                    block.get("type").and_then(Value::as_str) == Some("tool_use")
                                })
                                .cloned()
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    for (index, tool_result) in tools.into_iter().enumerate() {
                        let failed_tool_parse = tool_result.is_err();
                        let fallback = tool_blocks.get(index).cloned().unwrap_or(Value::Null);
                        let block = match tool_result {
                            Ok(block) => block,
                            Err(_) => fallback,
                        };
                        let tool_id = block.get("id").and_then(Value::as_str).unwrap_or("invalid");
                        let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                        let input = block.get("input").unwrap_or(&Value::Null);
                        emit_tool_activity(app, &prepared.request_id, name, "started");
                        let result: Result<Value, &'static str> = if over_round_limit {
                            Err("tool_round_limit")
                        } else if name == "write_note" {
                            if prepared.report {
                                Err("write_note_unavailable_for_report")
                            } else if let Ok((title, markdown)) =
                                super::protocol::valid_write_note_input(input)
                            {
                                self.store
                                    .write_note(&prepared.match_id, title, markdown)
                                    .map(|id| {
                                        created_notes.push(id.clone());
                                        json!({"saved":true,"id":id})
                                    })
                            } else {
                                Err("invalid_tool_schema")
                            }
                        } else if failed_tool_parse {
                            Err("invalid_tool_schema")
                        } else {
                            tools::execute(
                                &ToolContext {
                                    match_id: &prepared.match_id,
                                    digest: &prepared.digest,
                                    bundle: prepared.bundle.as_ref(),
                                    store: &self.store,
                                },
                                name,
                                input,
                            )
                        };
                        match result {
                            Ok(value) => {
                                emit_tool_activity(app, &prepared.request_id, name, "completed");
                                results.push(json!({"type":"tool_result","tool_use_id":tool_id,"content":serde_json::to_string(&value).unwrap_or_else(|_|"{\"error\":\"tool_result_invalid\"}".into())}));
                            }
                            Err(code) => {
                                emit_tool_activity(app, &prepared.request_id, name, "failed");
                                results.push(json!({"type":"tool_result","tool_use_id":tool_id,"is_error":true,"content":serde_json::to_string(&json!({"error":code})).unwrap_or_else(|_|"{\"error\":\"tool_failed\"}".into())}));
                            }
                        }
                    }
                    let result_message = json!({"role":"user","content":results});
                    let stored_result = chat_entry(
                        &prepared.provider_id,
                        &prepared.model,
                        result_message.clone(),
                    );
                    prepared.history.push(stored_result);
                    if over_round_limit {
                        final_error = Some(ApiError::Stream("tool_round_limit".into()));
                        break;
                    }
                    match self.build_request(
                        &prepared,
                        &prepared.history,
                        None,
                        anthropic_static.as_ref(),
                        true,
                    ) {
                        Ok(next) => {
                            outgoing = next;
                            continue 'conversation;
                        }
                        Err(code) => {
                            final_error = Some(ApiError::Stream(code.into()));
                            break;
                        }
                    }
                }
                _ => {
                    final_error = None;
                    break;
                }
            }
        }
        prepared.key.clear();
        if prepared.cancellation.is_cancelled() {
            final_error = Some(ApiError::Cancelled);
        }
        if !prepared.report {
            let status = if prepared.cancellation.is_cancelled()
                || matches!(&final_error, Some(ApiError::Cancelled))
            {
                MessageStatus::Cancelled
            } else if final_error.is_some() {
                MessageStatus::Failed
            } else {
                MessageStatus::Complete
            };
            if self
                .store
                .finish_chat_action(
                    &prepared.match_id,
                    &prepared.action_id,
                    &display_text,
                    status,
                    &prepared.provider_id,
                    &prepared.model,
                    created_notes.clone(),
                )
                .is_err()
            {
                final_error = Some(ApiError::Stream("chat_storage_failed".into()));
            }
        }
        if let Some(error) = final_error {
            let mut payload = json!({"request_id":prepared.request_id,"error":error.renderer_text(),"usage":usage_json(&usage_total),"bytes_sent":bytes_sent,"bytes_received":bytes_received});
            if let Some(reason_code) = prepared.cancellation.reason_code() {
                payload["reason_code"] = json!(reason_code);
            }
            let _ = app.emit("analytics://complete", payload);
        } else {
            if prepared.report {
                if report_markdown.trim().is_empty() {
                    let _ = app.emit("analytics://complete", json!({"request_id":prepared.request_id,"error":"empty_report","usage":usage_json(&usage_total)}));
                    return;
                }
                match self.store.write_ai_report(
                    &prepared.match_id,
                    &prepared.bundle_hash,
                    &prepared.model,
                    PROMPT_VERSION,
                    KNOWLEDGE_VERSION,
                    prepared.own_hero.as_deref(),
                    report_markdown.trim(),
                    report_usage_json(&usage_total),
                    total_tool_calls,
                ) {
                    Ok(report) => {
                        let reasons = report_stale_reasons(
                            &report.meta,
                            &prepared.bundle_hash,
                            KNOWLEDGE_VERSION,
                            prepared.own_hero.as_deref(),
                        );
                        let _ = app.emit("analytics://complete", json!({"request_id":prepared.request_id,"report":report,"stale_reasons":reasons,"usage":usage_json(&usage_total),"bytes_sent":bytes_sent,"bytes_received":bytes_received}));
                    }
                    Err(code) => self.complete_error(
                        &prepared.request_id,
                        ApiError::Stream(code.into()),
                        None,
                        Some(&prepared.cancellation),
                        app,
                    ),
                }
                return;
            }
            let note_fallback = created_notes.is_empty();
            let note_id = created_notes.last().cloned();
            let _ = app.emit("analytics://complete", json!({"request_id":prepared.request_id,"usage":usage_json(&usage_total),"bytes_sent":bytes_sent,"bytes_received":bytes_received,"note_id":note_id,"note_fallback":note_fallback}));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn send_request(
        &self,
        outgoing: &super::protocol::OutgoingRequest,
        prepared: &PreparedChat,
        app: &tauri::AppHandle,
        seq: u32,
        attempt_base: u16,
        context_est: ContextEstimate,
        display_text: &mut String,
        bytes_sent_total: &mut u64,
        bytes_received_total: &mut u64,
    ) -> Result<ParsedMessage, (ApiError, u16)> {
        let header_bytes = outgoing
            .headers
            .iter()
            .map(|(key, value)| key.len() as u64 + value.len() as u64 + 4)
            .sum::<u64>();
        let sent_this = outgoing.body.len() as u64 + header_bytes;
        let mut attempt = 0_u8;
        loop {
            if prepared.cancellation.is_cancelled() {
                return Err((
                    ApiError::Cancelled,
                    attempt_base.saturating_add(u16::from(attempt)),
                ));
            }
            let call_id = ids::uuid_v7().map_err(|code| {
                (
                    ApiError::Stream(code.into()),
                    attempt_base.saturating_add(u16::from(attempt)),
                )
            })?;
            let started_at_ms = now_ms();
            let started = Instant::now();
            let mut first_byte_ms = None;
            let mut decoder = if prepared.provider_id == "anthropic" {
                AnthropicAdapter.new_stream()
            } else {
                OpenAiCompatAdapter.new_stream()
            };
            let mut stream_error = None;
            let suffix = if prepared.provider_id == "anthropic" {
                "/messages"
            } else {
                "/chat/completions"
            };
            let endpoint = prepared.endpoint.request_endpoint(suffix);
            let response = self.transport.post(
                &endpoint,
                outgoing,
                &prepared.cancellation,
                &mut |status, chunk| {
                    if first_byte_ms.is_none() && !chunk.is_empty() {
                        first_byte_ms =
                            Some(started.elapsed().as_millis().min(u64::MAX as u128) as u64);
                    }
                    if !(200..300).contains(&status) {
                        return;
                    }
                    if stream_error.is_some() {
                        return;
                    }
                    match decoder.feed(chunk) {
                        Ok(events) => {
                            append_display_text(&events, display_text, &prepared.cancellation);
                            emit_neutral_text(
                                &events,
                                &prepared.request_id,
                                &prepared.cancellation,
                                app,
                            );
                        }
                        Err(error) => stream_error = Some(error),
                    }
                },
            );
            match response {
                Ok(response) if response.status >= 200 && response.status < 300 => {
                    if let Some(error) = stream_error {
                        let parsed = decoder.parsed().clone();
                        self.record_usage_request(
                            prepared,
                            &call_id,
                            seq,
                            attempt_base.saturating_add(u16::from(attempt)),
                            started_at_ms,
                            first_byte_ms,
                            Some(elapsed_ms(started)),
                            RequestStatus::StreamInvalid,
                            StopReason::Unknown,
                            &parsed.usage,
                            tool_call_counts(&parsed, &prepared.tool_defs),
                            context_est.clone(),
                            sent_this,
                            response.bytes_received,
                        );
                        return Err((
                            ApiError::Stream(error.into()),
                            attempt_base
                                .saturating_add(u16::from(attempt))
                                .saturating_add(1),
                        ));
                    }
                    match decoder.finish() {
                        Ok(events) => {
                            append_display_text(&events, display_text, &prepared.cancellation);
                            emit_neutral_text(
                                &events,
                                &prepared.request_id,
                                &prepared.cancellation,
                                app,
                            );
                        }
                        Err(error) => {
                            let parsed = decoder.parsed().clone();
                            self.record_usage_request(
                                prepared,
                                &call_id,
                                seq,
                                attempt_base.saturating_add(u16::from(attempt)),
                                started_at_ms,
                                first_byte_ms,
                                Some(elapsed_ms(started)),
                                RequestStatus::StreamInvalid,
                                StopReason::Unknown,
                                &parsed.usage,
                                tool_call_counts(&parsed, &prepared.tool_defs),
                                context_est.clone(),
                                sent_this,
                                response.bytes_received,
                            );
                            return Err((
                                ApiError::Stream(error.into()),
                                attempt_base
                                    .saturating_add(u16::from(attempt))
                                    .saturating_add(1),
                            ));
                        }
                    }
                    let mut parsed = decoder.parsed().clone();
                    if let Some((kind, message)) = parsed.api_error.take() {
                        let safe = message.replace(&prepared.key, "[redacted]");
                        let error = if kind.contains("overloaded") {
                            ApiError::Overloaded
                        } else {
                            ApiError::Stream(safe.chars().take(500).collect())
                        };
                        self.record_usage_request(
                            prepared,
                            &call_id,
                            seq,
                            attempt_base.saturating_add(u16::from(attempt)),
                            started_at_ms,
                            first_byte_ms,
                            Some(elapsed_ms(started)),
                            RequestStatus::from_code(status_code(&error)),
                            StopReason::from_provider(parsed.stop_reason.as_deref()),
                            &parsed.usage,
                            tool_call_counts(&parsed, &prepared.tool_defs),
                            context_est.clone(),
                            sent_this,
                            response.bytes_received,
                        );
                        if let Some(delay) = retry_delay_ms(&error, attempt) {
                            *bytes_sent_total = bytes_sent_total.saturating_add(sent_this);
                            *bytes_received_total =
                                bytes_received_total.saturating_add(response.bytes_received);
                            if wait_cancel(&prepared.cancellation, delay) {
                                return Err((
                                    ApiError::Cancelled,
                                    attempt_base
                                        .saturating_add(u16::from(attempt))
                                        .saturating_add(1),
                                ));
                            }
                            attempt += 1;
                            continue;
                        }
                        return Err((
                            error,
                            attempt_base
                                .saturating_add(u16::from(attempt))
                                .saturating_add(1),
                        ));
                    }
                    *bytes_sent_total = bytes_sent_total.saturating_add(sent_this);
                    *bytes_received_total =
                        bytes_received_total.saturating_add(response.bytes_received);
                    self.record_usage_request(
                        prepared,
                        &call_id,
                        seq,
                        attempt_base.saturating_add(u16::from(attempt)),
                        started_at_ms,
                        first_byte_ms,
                        Some(elapsed_ms(started)),
                        RequestStatus::Success,
                        StopReason::from_provider(parsed.stop_reason.as_deref()),
                        &parsed.usage,
                        tool_call_counts(&parsed, &prepared.tool_defs),
                        context_est.clone(),
                        sent_this,
                        response.bytes_received,
                    );
                    return Ok(parsed);
                }
                Ok(response) => {
                    let error = if (300..400).contains(&response.status) {
                        ApiError::Stream(format!("redirect_refused_http_{}", response.status))
                    } else if prepared.provider_id == "anthropic" {
                        AnthropicAdapter.map_http_error(
                            response.status,
                            response.retry_after.as_deref(),
                            &response.body,
                            &prepared.key,
                        )
                    } else {
                        OpenAiCompatAdapter.map_http_error(
                            response.status,
                            response.retry_after.as_deref(),
                            &response.body,
                            &prepared.key,
                        )
                    };
                    self.record_usage_request(
                        prepared,
                        &call_id,
                        seq,
                        attempt_base.saturating_add(u16::from(attempt)),
                        started_at_ms,
                        first_byte_ms,
                        Some(elapsed_ms(started)),
                        RequestStatus::from_code(status_code(&error)),
                        StopReason::Unknown,
                        &Usage::default(),
                        Default::default(),
                        context_est.clone(),
                        sent_this,
                        response.bytes_received,
                    );
                    *bytes_sent_total = bytes_sent_total.saturating_add(sent_this);
                    *bytes_received_total =
                        bytes_received_total.saturating_add(response.bytes_received);
                    if !(300..400).contains(&response.status) {
                        if let Some(delay) = retry_delay_ms(&error, attempt) {
                            if wait_cancel(&prepared.cancellation, delay) {
                                return Err((
                                    ApiError::Cancelled,
                                    attempt_base
                                        .saturating_add(u16::from(attempt))
                                        .saturating_add(1),
                                ));
                            }
                            attempt += 1;
                            continue;
                        }
                    }
                    return Err((
                        error,
                        attempt_base
                            .saturating_add(u16::from(attempt))
                            .saturating_add(1),
                    ));
                }
                Err(error) => {
                    let mapped = match error {
                        TransportError::Cancelled => ApiError::Cancelled,
                        TransportError::Tls | TransportError::Network | TransportError::Timeout
                            if prepared.endpoint.is_loopback() =>
                        {
                            ApiError::LocalProgramUnavailable
                        }
                        TransportError::Tls | TransportError::Network | TransportError::Timeout => {
                            ApiError::NetworkTls
                        }
                        TransportError::TooLarge => ApiError::Stream("response_too_large".into()),
                        TransportError::NotSent => ApiError::NetworkTls,
                    };
                    let sent = if matches!(error, TransportError::NotSent) {
                        0
                    } else {
                        sent_this
                    };
                    self.record_usage_request(
                        prepared,
                        &call_id,
                        seq,
                        attempt_base.saturating_add(u16::from(attempt)),
                        started_at_ms,
                        first_byte_ms,
                        Some(elapsed_ms(started)),
                        RequestStatus::from_code(status_code(&mapped)),
                        StopReason::Unknown,
                        &Usage::default(),
                        Default::default(),
                        context_est.clone(),
                        sent,
                        0,
                    );
                    *bytes_sent_total = bytes_sent_total.saturating_add(sent);
                    return Err((
                        mapped,
                        attempt_base
                            .saturating_add(u16::from(attempt))
                            .saturating_add(1),
                    ));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_usage_request(
        &self,
        prepared: &PreparedChat,
        call_id: &str,
        seq: u32,
        attempt: u16,
        started_at_ms: u64,
        first_byte_ms: Option<u64>,
        duration_ms: Option<u64>,
        status: RequestStatus,
        stop_reason: StopReason,
        usage: &Usage,
        tool_calls: std::collections::BTreeMap<String, u32>,
        context_est: ContextEstimate,
        sent: u64,
        received: u64,
    ) {
        let request = RequestAudit {
            action_id: &prepared.action_id,
            action_kind: prepared.action_kind,
            route: if prepared.endpoint.is_loopback() {
                Route::ByokLoopback
            } else {
                Route::ByokCloud
            },
            provider: &prepared.provider_id,
            model_requested: &prepared.model,
        };
        let line = usage::from_request(
            &request,
            RequestObservation {
                call_id: call_id.to_owned(),
                seq,
                attempt,
                started_at_ms,
                first_byte_ms,
                duration_ms,
                status,
                stop_reason,
                tool_calls,
                bytes_sent: sent,
                bytes_received: received,
                context_est,
                prompt_version: Some(PROMPT_VERSION),
                knowledge_version: Some(KNOWLEDGE_VERSION),
            },
            usage,
        );
        if let Err(code) = self.store.append_usage_for_match(&prepared.match_id, &line) {
            crate::log_warn!(
                "analytics",
                "usage_write_failed",
                "provider call completed without a usage line"
            );
            let _ = code;
        }
    }

    fn complete_error(
        &self,
        request_id: &str,
        error: ApiError,
        usage: Option<&Usage>,
        cancellation: Option<&Cancellation>,
        app: &tauri::AppHandle,
    ) {
        let mut payload = json!({"request_id":request_id,"error":error.renderer_text(),"usage":usage.map(usage_values)});
        if let Some(reason_code) = cancellation.and_then(Cancellation::reason_code) {
            payload["reason_code"] = json!(reason_code);
        }
        let _ = app.emit("analytics://complete", payload);
    }
}

impl PreparedChat {
    pub(crate) fn request_id(&self) -> &str {
        &self.request_id
    }
}

#[derive(Default)]
struct UsageTotal {
    input: u64,
    cache_read: u64,
    cache_creation: u64,
    output: u64,
    has_input: bool,
    has_cache_read: bool,
    has_cache_creation: bool,
    has_output: bool,
}
impl UsageTotal {
    fn add(&mut self, usage: &Usage) {
        if let Some(value) = usage.input_tokens {
            self.input = self.input.saturating_add(value);
            self.has_input = true;
        }
        if let Some(value) = usage.cache_read_input_tokens {
            self.cache_read = self.cache_read.saturating_add(value);
            self.has_cache_read = true;
        }
        if let Some(value) = usage.cache_creation_input_tokens {
            self.cache_creation = self.cache_creation.saturating_add(value);
            self.has_cache_creation = true;
        }
        if let Some(value) = usage.output_tokens {
            self.output = self.output.saturating_add(value);
            self.has_output = true;
        }
    }
}
fn usage_values(usage: &Usage) -> Value {
    json!({"input":usage.input_tokens,"cache_read":usage.cache_read_input_tokens,"cache_creation":usage.cache_creation_input_tokens,"output":usage.output_tokens})
}
fn usage_json(usage: &UsageTotal) -> Value {
    json!({"input":usage.has_input.then_some(usage.input),"cache_read":usage.has_cache_read.then_some(usage.cache_read),"cache_creation":usage.has_cache_creation.then_some(usage.cache_creation),"output":usage.has_output.then_some(usage.output)})
}
fn report_usage_json(usage: &UsageTotal) -> Value {
    json!({"input":usage.has_input.then_some(usage.input),"cache_read":usage.has_cache_read.then_some(usage.cache_read),"cache_write":usage.has_cache_creation.then_some(usage.cache_creation),"output":usage.has_output.then_some(usage.output)})
}
fn status_code(error: &ApiError) -> &'static str {
    match error {
        ApiError::InvalidKey => "http_401",
        ApiError::Permission => "http_403",
        ApiError::BadRequest(_) => "http_400",
        ApiError::Billing => "http_402",
        ApiError::NotFound => "http_404",
        ApiError::RateLimitSpendCap => "rate_limit_spend_cap",
        ApiError::RateLimitWait { .. } => "rate_limited",
        ApiError::Overloaded => "overloaded",
        ApiError::LocalProgramUnavailable => "local_program_unavailable",
        ApiError::NetworkTls => "network_tls",
        ApiError::Cancelled => "cancelled",
        ApiError::Refusal => "refusal",
        ApiError::MaxTokens => "max_tokens",
        ApiError::Stream(_) => "stream_error",
    }
}
fn report_cache_key(
    bundle_hash: &str,
    model: &str,
    prompt_version: u32,
    knowledge_version: u32,
) -> String {
    format!("{bundle_hash}:{model}:p{prompt_version}:k{knowledge_version}")
}
fn estimate_history_tokens(history: &[Value]) -> usize {
    serde_json::to_vec(history)
        .map(|bytes| bytes.len() / HISTORY_ESTIMATED_BYTES_PER_TOKEN)
        .unwrap_or(usize::MAX)
}
fn format_volatile(time_s: Option<f64>, selected_hero: Option<&str>) -> String {
    let time = time_s
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|seconds| {
            let total = seconds.floor() as u64;
            format!("{:02}:{:02} ({} s)", total / 60, total % 60, total)
        })
        .unwrap_or_else(|| "— ไม่ทราบ".into());
    format!(
        "Replay time: {time}. Selected hero: {}.",
        selected_hero.unwrap_or("— ไม่ทราบ")
    )
}
fn text_from_content(content: &[Value]) -> String {
    content
        .iter()
        .filter_map(|block| {
            (block.get("type").and_then(Value::as_str) == Some("text"))
                .then(|| block.get("text").and_then(Value::as_str))
                .flatten()
        })
        .collect::<Vec<_>>()
        .join("")
}
fn append_display_text(
    events: &[NeutralEvent],
    display_text: &mut String,
    cancellation: &Cancellation,
) {
    for event in events {
        if cancellation.is_cancelled() {
            break;
        }
        if let NeutralEvent::TextDelta(text) = event {
            display_text.push_str(text);
        }
    }
}
fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u64::MAX as u128) as u64
}
fn tool_call_counts(
    parsed: &ParsedMessage,
    tool_defs: &[Value],
) -> std::collections::BTreeMap<String, u32> {
    let allowed = tool_defs
        .iter()
        .filter_map(|tool| tool.get("name").and_then(Value::as_str))
        .collect::<BTreeSet<_>>();
    let mut counts = std::collections::BTreeMap::new();
    for block in &parsed.content {
        let kind = block.get("type").and_then(Value::as_str);
        if !matches!(kind, Some("tool_use" | "function_call")) {
            continue;
        }
        let Some(name) = block.get("name").and_then(Value::as_str) else {
            continue;
        };
        if allowed.contains(name) {
            *counts.entry(name.to_owned()).or_insert(0) += 1;
        }
    }
    counts
}
fn summary_markdown(digest: &Value) -> String {
    let duration = digest
        .pointer("/meta/duration_s")
        .map(display_json)
        .unwrap_or_else(|| "— ไม่ทราบ".into());
    let patch = digest
        .pointer("/meta/patch")
        .map(display_json)
        .unwrap_or_else(|| "— ไม่ทราบ".into());
    let result = digest
        .pointer("/meta/result/winner")
        .filter(|value| !value.is_null())
        .map(display_json)
        .unwrap_or_else(|| "— ไม่ทราบ".into());
    let result_source = digest
        .pointer("/meta/result/source")
        .filter(|value| !value.is_null())
        .map(display_json)
        .unwrap_or_else(|| "— ไม่ทราบ".into());
    let mut out =
        format!("# สรุปแมตช์\n\n- ระยะเวลา: {duration}\n- แพตช์: {patch}\n- ผลแมตช์: {result}\n- แหล่งผล: {result_source}\n");
    for side in ["radiant", "dire"] {
        out.push_str(&format!(
            "\n## {}\n",
            if side == "radiant" { "Radiant" } else { "Dire" }
        ));
        let mut heroes = digest
            .get("heroes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|hero| hero.get("side").and_then(Value::as_str) == Some(side))
            .collect::<Vec<_>>();
        heroes.sort_by_key(|hero| hero.get("slot").and_then(Value::as_u64).unwrap_or(u64::MAX));
        if heroes.is_empty() {
            out.push_str("- — ไม่ทราบ\n");
        }
        for hero in heroes {
            let name = hero
                .get("hero")
                .map(display_json)
                .unwrap_or_else(|| "— ไม่ทราบ".into());
            let kills = hero
                .pointer("/final/k")
                .map(display_json)
                .unwrap_or_else(|| "— ไม่ทราบ".into());
            let deaths = hero
                .pointer("/final/d")
                .map(display_json)
                .unwrap_or_else(|| "— ไม่ทราบ".into());
            out.push_str(&format!("- {name} · kills {kills} · deaths {deaths}\n"));
        }
    }
    out.push_str("\nตัวเลขที่ไม่มีใน digest ระบุเป็น ‘— ไม่ทราบ’ พร้อมเหตุผลจากข้อมูลต้นทาง.\n");
    out
}
fn display_json(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Null => "— ไม่ทราบ".to_owned(),
        _ => value.to_string(),
    }
}
fn wait_cancel(cancellation: &Cancellation, millis: u64) -> bool {
    let until = std::time::Instant::now() + Duration::from_millis(millis);
    while std::time::Instant::now() < until {
        if cancellation.is_cancelled() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    cancellation.is_cancelled()
}

fn watch_match_barrier(
    cancellation: Cancellation,
    match_barrier: Arc<dyn Fn() -> bool + Send + Sync>,
    transport: Arc<dyn Transport>,
    stop: Arc<AtomicBool>,
) -> std::io::Result<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("analytics-match-barrier".to_owned())
        .spawn(move || loop {
            if stop.load(Ordering::Acquire) {
                break;
            }
            if match_barrier() {
                cancellation.cancel_for_match_phase();
                transport.cancel_current();
                break;
            }
            thread::sleep(Duration::from_millis(10));
        })
}

fn emit_neutral_text(
    events: &[NeutralEvent],
    request_id: &str,
    cancellation: &Cancellation,
    app: &tauri::AppHandle,
) {
    for event in events {
        if cancellation.is_cancelled() {
            break;
        }
        if let NeutralEvent::TextDelta(text) = event {
            let _ = app.emit(
                "analytics://delta",
                json!({"request_id":request_id,"text":text}),
            );
        }
    }
}

fn tool_activity_payload(request_id: &str, name: &str, status: &str) -> Value {
    let tool = match name {
        "get_deaths"
        | "get_hero_card"
        | "get_hero_series"
        | "get_items"
        | "get_lane"
        | "get_objectives"
        | "get_phase_stats"
        | "get_teamfight"
        | "read_saved_analysis"
        | "write_note" => name,
        _ => "unknown",
    };
    json!({"request_id":request_id,"tool":tool,"status":status})
}

fn emit_tool_activity(app: &tauri::AppHandle, request_id: &str, name: &str, status: &str) {
    let _ = app.emit(
        "analytics://tool-activity",
        tool_activity_payload(request_id, name, status),
    );
}

fn chat_entry(provider: &str, model: &str, message: Value) -> Value {
    json!({"provider":provider,"model":model,"message":message})
}

fn append_assistant_turn(
    history: &mut Vec<Value>,
    provider: &str,
    model: &str,
    message: &mut ParsedMessage,
) -> Vec<Result<Value, &'static str>> {
    let tools = finalize_tool_blocks(message);
    let returned_assistant = json!({"role":"assistant","content":message.content.clone()});
    history.push(chat_entry(provider, model, returned_assistant));
    tools
}

fn history_for_request(
    history: &[Value],
    target_provider: &str,
    target_model: &str,
    prior_history_len: usize,
) -> Result<Vec<Value>, &'static str> {
    history
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let Some(message) = entry.get("message") else {
                // Version-1 chat files contain bare Anthropic-shaped messages.
                let mut message = entry.clone();
                if index < prior_history_len && !strip_tool_artifacts(&mut message) {
                    return None;
                }
                return Some(Ok(message));
            };
            let source_provider = entry
                .get("provider")
                .and_then(Value::as_str)
                .ok_or("history_invalid");
            let source_provider = match source_provider {
                Ok(provider) => provider,
                Err(error) => return Some(Err(error)),
            };
            let source_model = entry
                .get("model")
                .and_then(Value::as_str)
                .ok_or("history_invalid");
            let source_model = match source_model {
                Ok(model) => model,
                Err(error) => return Some(Err(error)),
            };
            let prior_turn = index < prior_history_len;
            let mut request_message = message.clone();
            if prior_turn && !strip_tool_artifacts(&mut request_message) {
                return None;
            }
            if target_provider != "anthropic"
                || (source_provider == target_provider && source_model == target_model)
            {
                return Some(Ok(request_message));
            }
            if let Some(blocks) = request_message
                .get_mut("content")
                .and_then(Value::as_array_mut)
            {
                blocks.retain(|block| {
                    !matches!(
                        block.get("type").and_then(Value::as_str),
                        Some("thinking" | "redacted_thinking" | "signature")
                    )
                });
            }
            Some(Ok(request_message))
        })
        .collect()
}

fn strip_tool_artifacts(message: &mut Value) -> bool {
    let Some(object) = message.as_object_mut() else {
        return true;
    };
    let role_is_tool = object.get("role").and_then(Value::as_str) == Some("tool");
    let has_tool_call_id = object.remove("tool_call_id").is_some();
    object.remove("tool_calls");
    if let Some(blocks) = object.get_mut("content").and_then(Value::as_array_mut) {
        blocks.retain(|block| {
            !matches!(
                block.get("type").and_then(Value::as_str),
                Some("tool_use" | "tool_result")
            )
        });
        if blocks.is_empty() {
            object.remove("content");
        }
    }
    if role_is_tool || has_tool_call_id {
        return false;
    }
    let has_content = object.get("content").is_some_and(|content| match content {
        Value::String(text) => !text.is_empty(),
        Value::Array(blocks) => !blocks.is_empty(),
        Value::Null => false,
        _ => true,
    });
    has_content || object.keys().any(|key| key != "role")
}

fn find_gsi_match<'a>(
    store: &AnalyticsStore,
    match_id: &str,
    history: &'a [MatchEntry],
) -> Option<&'a MatchEntry> {
    let match_key = store.match_key(match_id).ok()?;
    history.iter().find(|entry| entry.match_key == match_key)
}

/// Lab-only wall-clock measurement of `knowledge_snapshot` (owner decision O-9: measure the cost
/// of reading digests for Profile Trends and Breakdown, do not tune). It records durations only,
/// never match ids or digest content, and is compiled out of every build without the `lab` feature.
#[cfg(feature = "lab")]
struct SnapshotTiming {
    started: std::time::Instant,
    last: std::time::Instant,
    phases: Vec<(&'static str, f64)>,
}

#[cfg(feature = "lab")]
impl SnapshotTiming {
    fn start() -> Self {
        let now = std::time::Instant::now();
        Self {
            started: now,
            last: now,
            phases: Vec::new(),
        }
    }

    fn mark(&mut self, phase: &'static str) {
        let now = std::time::Instant::now();
        self.phases
            .push((phase, now.duration_since(self.last).as_secs_f64() * 1000.0));
        self.last = now;
    }

    fn finish(self, bundle_available: bool) {
        let ms = |name: &str| -> f64 {
            let value = self
                .phases
                .iter()
                .find(|(phase, _)| *phase == name)
                .map_or(0.0, |(_, ms)| *ms);
            (value * 10.0).round() / 10.0
        };
        let total_ms = (self.started.elapsed().as_secs_f64() * 10_000.0).round() / 10.0;
        crate::log_info!(
            "analytics",
            "digest_read_timing",
            "knowledge snapshot timing (lab measurement)",
            total_ms = total_ms,
            prep_ms = ms("prep"),
            open_bundle_ms = ms("open_bundle"),
            build_digest_ms = ms("build_digest"),
            capture_lane_history_ms = ms("capture_lane_history"),
            write_knowledge_ms = ms("write_knowledge"),
            tail_ms = ms("tail"),
            bundle_available = bundle_available,
        );
    }
}

#[cfg(not(feature = "lab"))]
struct SnapshotTiming;

#[cfg(not(feature = "lab"))]
impl SnapshotTiming {
    fn start() -> Self {
        Self
    }

    fn mark(&mut self, _phase: &'static str) {}

    fn finish(self, _bundle_available: bool) {}
}

fn log_match_result_conflict(digest: &Value) {
    if digest
        .pointer("/meta/result/conflict")
        .and_then(Value::as_bool)
        == Some(true)
    {
        crate::log_warn!(
            "analytics",
            "analytics_match_result_conflict",
            "match result sources disagree"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::transport::fake::FakeTransport;
    use crate::match_history::{MatchEnd, MatchResult, MatchType};
    use crate::replay_library::ReplayLibraryLimits;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
    fn root() -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "analytics-service-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }
    fn entry(match_key: String) -> MatchEntry {
        MatchEntry {
            match_key,
            hero: Some("npc_dota_hero_axe".into()),
            result: Some(MatchResult::Win),
            end: MatchEnd::Completed,
            kills: Some(8),
            deaths: Some(2),
            assists: Some(4),
            duration_s: Some(1800),
            ended_at: 123,
            started_at: None,
            hero_id: None,
            match_type: MatchType::Unknown,
            source: "kohbor".into(),
        }
    }
    fn options() -> ChatOptions {
        ChatOptions {
            match_id: "12345".into(),
            question: "why?".into(),
            selected_hero: None,
            scrubber_time_s: None,
        }
    }

    fn usage_prepared(match_id: &str, question: &str, key: &str, endpoint: &str) -> PreparedChat {
        PreparedChat {
            request_id: "request-id".into(),
            action_id: "018f5e3d-7a00-7000-8000-000000000001".into(),
            match_id: match_id.into(),
            provider_id: "anthropic".into(),
            key: key.into(),
            endpoint: Endpoint::parse(endpoint).unwrap(),
            model: "claude-opus-5-5".into(),
            tools_mode: ToolsMode::Supported,
            tool_defs: tools::definitions(true),
            context: ContextBlocks {
                rules: "stable rules".into(),
                digest: "stable digest".into(),
                session: "stable session".into(),
            },
            digest: json!({}),
            bundle: None,
            bundle_hash: "a".repeat(64),
            own_hero: None,
            question: question.into(),
            selected_hero: None,
            scrubber_time_s: None,
            report: false,
            action_kind: ActionKind::ChatQuestion,
            history: Vec::new(),
            history_prefix_len: 0,
            cancellation: Cancellation::default(),
        }
    }

    #[test]
    fn tool_round_limit_allows_eight_rounds_and_blocks_the_ninth() {
        assert!(!tool_round_limit_reached(8));
        assert!(tool_round_limit_reached(9));
    }

    #[test]
    fn tool_activity_payload_contains_no_arguments_or_results() {
        let payload = tool_activity_payload("request-1", "get_deaths", "started");
        assert_eq!(payload["request_id"], "request-1");
        assert_eq!(payload["tool"], "get_deaths");
        assert_eq!(payload["status"], "started");
        assert!(payload.get("input").is_none());
        assert!(payload.get("result").is_none());

        let unknown = tool_activity_payload("request-1", "provider-controlled", "failed");
        assert_eq!(unknown["tool"], "unknown");
    }

    #[test]
    fn cancelled_stream_does_not_append_late_display_text() {
        let cancellation = Cancellation::default();
        cancellation.cancel();
        let events = vec![NeutralEvent::TextDelta("late answer".into())];
        let mut display_text = String::new();

        append_display_text(&events, &mut display_text, &cancellation);

        assert!(display_text.is_empty());
    }

    #[test]
    fn closed_ai_gates_make_zero_transport_calls() {
        let directory = root();
        let transport = Arc::new(FakeTransport::default());
        let service = AnalyticsService::open(&directory, Some([11; 32]), transport.clone());
        let library = ReplayLibrary::open(
            directory.join("replays"),
            None,
            Arc::new(|| false),
            Arc::new(|| {}),
            ReplayLibraryLimits::default(),
        );
        let mut prefs = AnalyticsPreferences {
            ai_on: false,
            consent: false,
            ..AnalyticsPreferences::default()
        };
        service.store.write_preferences(&prefs).unwrap();
        assert_eq!(
            service.prepare_chat(&library, &[], &[], options()).err(),
            Some("ai_off")
        );
        prefs.ai_on = true;
        service.store.write_preferences(&prefs).unwrap();
        assert_eq!(
            service.prepare_chat(&library, &[], &[], options()).err(),
            Some("consent_required")
        );
        prefs.consent = true;
        service.store.write_preferences(&prefs).unwrap();
        service
            .store
            .set_provider_consent("anthropic", true)
            .unwrap();
        assert_eq!(
            service.prepare_chat(&library, &[], &[], options()).err(),
            Some("key_required")
        );
        assert_eq!(transport.calls.load(Ordering::Relaxed), 0);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn model_list_redirect_fails_after_one_call_to_the_selected_endpoint() {
        let directory = root();
        let transport = Arc::new(FakeTransport {
            status: 302,
            ..Default::default()
        });
        let service = AnalyticsService::open(&directory, Some([21; 32]), transport.clone());
        service.store.set_provider_consent("litellm", true).unwrap();

        assert_eq!(service.fetch_models("litellm"), Err("redirect_refused"));
        assert_eq!(transport.calls.load(Ordering::Relaxed), 1);
        let endpoints = transport.endpoints.lock().unwrap();
        assert_eq!(endpoints.len(), 1);
        assert_eq!(endpoints[0].host, "127.0.0.1");
        assert_eq!(endpoints[0].port, 4000);
        assert_eq!(endpoints[0].path, "/v1/models");
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn model_list_result_survives_a_malformed_legacy_ledger() {
        let directory = root();
        let analytics = directory.join("analytics");
        fs::create_dir_all(&analytics).unwrap();
        fs::write(analytics.join("ledger.json"), b"not json").unwrap();
        let transport = Arc::new(FakeTransport {
            chunks: vec![b"{\"data\":[{\"id\":\"model-a\"}]}".to_vec()],
            ..Default::default()
        });
        let service = AnalyticsService::open(&directory, Some([22; 32]), transport);
        service.store.set_provider_consent("litellm", true).unwrap();

        assert_eq!(service.fetch_models("litellm").unwrap(), vec!["model-a"]);
        assert!(analytics.join("ledger.json").exists());
        let path = fs::read_dir(analytics.join("usage"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let row: Value = serde_json::from_slice(
            fs::read(path)
                .unwrap()
                .split(|byte| *byte == b'\n')
                .next()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(row["action_kind"], "connection_test");
        assert_eq!(row["model_requested"], "");
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn malformed_legacy_ledger_does_not_discard_chat_or_transcript() {
        let directory = root();
        let service = AnalyticsService::open(
            &directory,
            Some([23; 32]),
            Arc::new(FakeTransport::default()),
        );
        let action_id = "018f5e3d-7a00-7000-8000-000000000001";
        service
            .store
            .append_user_message(
                "12345",
                action_id,
                "question survives",
                None,
                None,
                "anthropic",
                "claude-opus-5-5",
            )
            .unwrap();
        fs::write(service.store.root().join("ledger.json"), b"not json").unwrap();
        let prepared = usage_prepared(
            "12345",
            "question survives",
            "key-marker",
            "https://api.anthropic.com/v1",
        );
        service.record_usage_request(
            &prepared,
            "018f5e3d-7a00-7000-8000-000000000002",
            0,
            0,
            1_767_225_600_123,
            None,
            Some(1),
            RequestStatus::Success,
            StopReason::End,
            &Usage::default(),
            Default::default(),
            ContextEstimate {
                digest_tokens: 1,
                history_tokens: 0,
                history_messages_sent: 0,
                history_messages_total: 0,
            },
            10,
            20,
        );
        service
            .store
            .finish_chat_action(
                "12345",
                action_id,
                "answer survives",
                MessageStatus::Complete,
                "anthropic",
                "claude-opus-5-5",
                Vec::new(),
            )
            .unwrap();

        let transcript = service.store.chat_transcript("12345").unwrap();
        assert_eq!(transcript.len(), 2);
        assert_eq!(transcript[1]["content"], "answer survives");
        assert!(service.store.root().join("ledger.json").exists());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn usage_append_failure_does_not_discard_the_assistant_transcript() {
        let directory = root();
        let service = AnalyticsService::open(
            &directory,
            Some([24; 32]),
            Arc::new(FakeTransport::default()),
        );
        let action_id = "018f5e3d-7a00-7000-8000-000000000001";
        service
            .store
            .append_user_message(
                "12345",
                action_id,
                "question survives append failure",
                None,
                None,
                "anthropic",
                "claude-opus-5-5",
            )
            .unwrap();
        fs::write(service.store.root().join("usage"), b"not a directory").unwrap();
        let prepared = usage_prepared(
            "12345",
            "question",
            "key-marker",
            "https://api.anthropic.com/v1",
        );
        service.record_usage_request(
            &prepared,
            "018f5e3d-7a00-7000-8000-000000000002",
            0,
            0,
            1_767_225_600_123,
            None,
            Some(1),
            RequestStatus::Success,
            StopReason::End,
            &Usage::default(),
            Default::default(),
            ContextEstimate {
                digest_tokens: 1,
                history_tokens: 0,
                history_messages_sent: 0,
                history_messages_total: 0,
            },
            10,
            20,
        );
        service
            .store
            .finish_chat_action(
                "12345",
                action_id,
                "answer survives append failure",
                MessageStatus::Complete,
                "anthropic",
                "claude-opus-5-5",
                Vec::new(),
            )
            .unwrap();

        let transcript = service.store.chat_transcript("12345").unwrap();
        assert_eq!(transcript.len(), 2);
        assert_eq!(transcript[1]["content"], "answer survives append failure");
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn usage_file_has_no_markers_from_question_key_endpoint_or_match_id() {
        let directory = root();
        let service = AnalyticsService::open(
            &directory,
            Some([25; 32]),
            Arc::new(FakeTransport::default()),
        );
        let prepared = usage_prepared(
            "match-marker",
            "question-marker",
            "key-marker",
            "https://endpoint-marker.invalid/path-marker",
        );
        service.record_usage_request(
            &prepared,
            "018f5e3d-7a00-7000-8000-000000000002",
            0,
            0,
            1_798_000_000_123,
            None,
            Some(1),
            RequestStatus::Success,
            StopReason::End,
            &Usage::default(),
            Default::default(),
            ContextEstimate {
                digest_tokens: 1,
                history_tokens: 0,
                history_messages_sent: 0,
                history_messages_total: 0,
            },
            10,
            20,
        );

        let usage_dir = service.store.root().join("usage");
        let path = fs::read_dir(&usage_dir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let raw = fs::read_to_string(path).unwrap();
        for marker in [
            "question-marker",
            "key-marker",
            "endpoint-marker",
            "path-marker",
            "match-marker",
        ] {
            assert!(!raw.contains(marker), "usage file leaked {marker}");
        }
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn cross_provider_history_keeps_text_but_drops_foreign_reasoning_blocks() {
        let previous = chat_entry(
            "openai",
            "model-a",
            json!({"role":"assistant","content":[
                {"type":"thinking","thinking":"private"},
                {"type":"text","text":"public answer"}
            ]}),
        );
        let to_anthropic = history_for_request(
            std::slice::from_ref(&previous),
            "anthropic",
            "claude-opus-5-5",
            1,
        )
        .unwrap();
        let blocks = to_anthropic[0]["content"].as_array().unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["text"], "public answer");

        let same_provider_and_model = chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"assistant","content":[{"type":"thinking","thinking":"same-model"}]}),
        );
        let forwarded = history_for_request(
            &[same_provider_and_model],
            "anthropic",
            "claude-opus-5-5",
            1,
        )
        .unwrap();
        assert_eq!(forwarded[0]["content"][0]["thinking"], "same-model");
        assert!(history_for_request(
            &[json!({"provider":"anthropic","message":{}})],
            "anthropic",
            "claude-opus-5-5",
            1
        )
        .is_err());
    }

    #[test]
    fn anthropic_tool_loop_reuses_system_and_tools_and_keeps_empty_thinking_blocks_in_memory() {
        let directory = root();
        let service = AnalyticsService::open(
            &directory,
            Some([31; 32]),
            Arc::new(FakeTransport::default()),
        );
        let prior = chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"user","content":"earlier question"}),
        );
        let history = vec![prior.clone()];
        let prepared = PreparedChat {
            request_id: "request-id".into(),
            action_id: "018f5e3d-7a00-7000-8000-000000000001".into(),
            match_id: "12345".into(),
            provider_id: "anthropic".into(),
            key: "sk-ant-test".into(),
            endpoint: Endpoint::parse("https://api.anthropic.com/v1").unwrap(),
            model: "claude-opus-5-5".into(),
            tools_mode: ToolsMode::Supported,
            tool_defs: tools::definitions(true),
            context: ContextBlocks {
                rules: "stable rules".into(),
                digest: "stable digest".into(),
                session: "stable session".into(),
            },
            digest: json!({}),
            bundle: None,
            bundle_hash: "a".repeat(64),
            own_hero: None,
            question: "new question".into(),
            selected_hero: None,
            scrubber_time_s: None,
            report: false,
            action_kind: ActionKind::ChatQuestion,
            history: history.clone(),
            history_prefix_len: history.len(),
            cancellation: Cancellation::default(),
        };

        let static_parts = service.anthropic_static_parts(&prepared).unwrap();
        let first = service
            .build_request(
                &prepared,
                &history,
                Some(&prepared.question),
                static_parts.as_ref(),
                true,
            )
            .unwrap();
        let mut streamed = ParsedMessage {
            content: vec![
                json!({"type":"thinking","thinking":""}),
                json!({"type":"tool_use","id":"tool-1","name":"get_lane","input":{},"__partial_json":r#"{"lane":"mid"}"#}),
            ],
            stop_reason: Some("tool_use".into()),
            ..ParsedMessage::default()
        };
        let mut continuation_history = history.clone();
        let tool_results = append_assistant_turn(
            &mut continuation_history,
            "anthropic",
            "claude-opus-5-5",
            &mut streamed,
        );
        assert_eq!(tool_results.len(), 1);
        assert_eq!(tool_results[0].as_ref().unwrap()["input"]["lane"], "mid");
        continuation_history.push(chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"tool-1","content":"private result"}]}),
        ));
        let continuation = service
            .build_request(
                &prepared,
                &continuation_history,
                None,
                static_parts.as_ref(),
                true,
            )
            .unwrap();
        let first_body: Value = serde_json::from_slice(&first.body).unwrap();
        let continuation_body: Value = serde_json::from_slice(&continuation.body).unwrap();
        assert_eq!(first_body["system"], continuation_body["system"]);
        assert_eq!(first_body["tools"], continuation_body["tools"]);
        assert_eq!(
            continuation_body["messages"][1]["content"][1]["input"]["lane"],
            "mid"
        );
        assert!(serde_json::to_string(&continuation_body["messages"][1])
            .unwrap()
            .find("__partial_json")
            .is_none());
        assert_eq!(
            continuation_body["messages"][1]["content"][0]["thinking"],
            ""
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn anthropic_tool_rejection_restarts_without_in_action_history_or_thinking() {
        let directory = root();
        let service = AnalyticsService::open(
            &directory,
            Some([32; 32]),
            Arc::new(FakeTransport::default()),
        );
        let prior_history = vec![chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"user","content":"prior stored question"}),
        )];
        let mut prepared = PreparedChat {
            request_id: "request-id".into(),
            action_id: "018f5e3d-7a00-7000-8000-000000000001".into(),
            match_id: "12345".into(),
            provider_id: "anthropic".into(),
            key: "sk-ant-test".into(),
            endpoint: Endpoint::parse("https://api.anthropic.com/v1").unwrap(),
            model: "claude-opus-5-5".into(),
            tools_mode: ToolsMode::Supported,
            tool_defs: tools::definitions(true),
            context: ContextBlocks {
                rules: "stable rules".into(),
                digest: "stable digest".into(),
                session: "stable session".into(),
            },
            digest: json!({}),
            bundle: None,
            bundle_hash: "a".repeat(64),
            own_hero: None,
            question: "current question".into(),
            selected_hero: None,
            scrubber_time_s: None,
            report: false,
            action_kind: ActionKind::ChatQuestion,
            history: prior_history.clone(),
            history_prefix_len: prior_history.len(),
            cancellation: Cancellation::default(),
        };
        let static_parts = service.anthropic_static_parts(&prepared).unwrap();
        let rejected = ApiError::BadRequest("provider rejected tool support".into());
        assert!(tool_call_rejected(&rejected));
        prepared.history.extend([
            chat_entry(
                "anthropic",
                "claude-opus-5-5",
                json!({"role":"assistant","content":[
                    {"type":"thinking","thinking":"private in action"},
                    {"type":"tool_use","id":"tool-1","name":"get_lane","input":{"lane":"mid"}}
                ]}),
            ),
            chat_entry(
                "anthropic",
                "claude-opus-5-5",
                json!({"role":"user","content":[
                    {"type":"tool_result","tool_use_id":"tool-1","content":"in action result"}
                ]}),
            ),
        ]);
        prepared.tools_mode = ToolsMode::Unsupported;
        prepared.tool_defs.clear();

        let fallback = service
            .tool_rejection_fallback_request(&prepared, &prior_history, static_parts.as_ref())
            .unwrap();
        let body: Value = serde_json::from_slice(&fallback.body).unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert!(body.get("tools").is_none());
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["content"], "prior stored question");
        assert!(messages[1]["content"]
            .as_str()
            .unwrap()
            .contains("current question"));
        let serialized = serde_json::to_string(&body).unwrap();
        for transient in ["thinking", "tool_use", "tool_result", "private in action"] {
            assert!(!serialized.contains(transient));
        }
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn run_chat_tool_rejection_fallback_rebuilds_system_and_estimates_sent_history() {
        let directory = root();
        let service = AnalyticsService::open(
            &directory,
            Some([33; 32]),
            Arc::new(FakeTransport::default()),
        );
        let prior_history = vec![chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"user","content":"prior stored question"}),
        )];
        let mut prepared = PreparedChat {
            request_id: "request-id".into(),
            action_id: "018f5e3d-7a00-7000-8000-000000000001".into(),
            match_id: "12345".into(),
            provider_id: "anthropic".into(),
            key: "sk-ant-test".into(),
            endpoint: Endpoint::parse("https://api.anthropic.com/v1").unwrap(),
            model: "claude-opus-5-5".into(),
            tools_mode: ToolsMode::Supported,
            tool_defs: tools::definitions(true),
            context: ContextBlocks {
                rules: "stable rules".into(),
                digest: "stable digest".into(),
                session: r#"{"tool_support":"local read tools are available"}"#.into(),
            },
            digest: json!({}),
            bundle: None,
            bundle_hash: "a".repeat(64),
            own_hero: None,
            question: "current question".into(),
            selected_hero: None,
            scrubber_time_s: None,
            report: false,
            action_kind: ActionKind::ChatQuestion,
            history: prior_history.clone(),
            history_prefix_len: prior_history.len(),
            cancellation: Cancellation::default(),
        };

        let current_user = chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"user","content":"current question"}),
        );
        prepared.history.push(current_user);
        prepared.history.extend([
            chat_entry(
                "anthropic",
                "claude-opus-5-5",
                json!({"role":"assistant","content":[
                    {"type":"thinking","thinking":"abandoned private reasoning"},
                    {"type":"tool_use","id":"tool-1","name":"get_lane","input":{"lane":"mid"}}
                ]}),
            ),
            chat_entry(
                "anthropic",
                "claude-opus-5-5",
                json!({"role":"user","content":[
                    {"type":"tool_result","tool_use_id":"tool-1","content":"abandoned private tool result"}
                ]}),
            ),
        ]);
        let rejected = ApiError::BadRequest("provider rejected tool support".into());
        assert!(tool_call_rejected(&rejected));

        let (fallback, rebuilt_static) = service
            .prepare_tool_rejection_fallback(&rejected, &mut prepared, &prior_history)
            .unwrap();
        assert!(rebuilt_static.is_some());
        assert_eq!(prepared.tools_mode, ToolsMode::Unsupported);
        assert!(prepared.tool_defs.is_empty());
        let body: Value = serde_json::from_slice(&fallback.body).unwrap();
        let system = serde_json::to_string(&body["system"]).unwrap();
        assert!(system.contains("provider rejected tool calling"));
        assert!(!system.contains("local read tools are available"));
        assert!(body.get("tools").is_none());
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["content"], "prior stored question");
        assert!(messages[1]["content"]
            .as_str()
            .unwrap()
            .contains("current question"));
        let serialized = serde_json::to_string(&body).unwrap();
        for transient in ["thinking", "tool_use", "tool_result", "abandoned private"] {
            assert!(!serialized.contains(transient));
        }

        let context_est = service
            .context_estimate(&prepared, &prepared.history)
            .unwrap();
        assert_eq!(context_est.history_messages_sent, messages.len() as u64);
        assert_eq!(context_est.history_messages_total, messages.len() as u64);
        assert_eq!(
            context_est.history_tokens,
            estimate_history_tokens(messages) as u64
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn five_tool_using_questions_keep_text_and_drop_old_tool_pairs_under_budget() {
        let mut history = Vec::new();
        for index in 0..5 {
            let tool_id = format!("tool-{index}");
            history.push(chat_entry(
                "anthropic",
                "claude-opus-5-5",
                json!({"role":"user","content":[{"type":"text","text":format!("question {index}")}]}),
            ));
            history.push(chat_entry(
                "anthropic",
                "claude-opus-5-5",
                json!({"role":"assistant","content":[
                    {"type":"text","text":format!("answer {index}")},
                    {"type":"tool_use","id":tool_id,"name":"get_deaths","input":{"padding":"x".repeat(10_000)}}
                ]}),
            ));
            history.push(chat_entry(
                "anthropic",
                "claude-opus-5-5",
                json!({"role":"user","content":[
                    {"type":"tool_result","tool_use_id":tool_id,"content":"y".repeat(10_000)}
                ]}),
            ));
        }

        let request_history =
            history_for_request(&history, "anthropic", "claude-opus-5-5", history.len()).unwrap();

        assert!(estimate_history_tokens(&history) > HISTORY_TOKEN_BUDGET);
        assert!(estimate_history_tokens(&request_history) <= HISTORY_TOKEN_BUDGET);
        assert_eq!(
            request_history
                .iter()
                .filter(|entry| entry["content"].as_array().is_some_and(|blocks| {
                    blocks.iter().any(|block| {
                        block["type"].as_str() == Some("text")
                            && block["text"]
                                .as_str()
                                .is_some_and(|text| text.starts_with("answer "))
                    })
                }))
                .count(),
            5
        );
        assert_eq!(
            request_history
                .iter()
                .filter(|entry| entry["content"].as_array().is_some_and(|blocks| {
                    blocks.iter().any(|block| {
                        block["type"].as_str() == Some("text")
                            && block["text"]
                                .as_str()
                                .is_some_and(|text| text.starts_with("question "))
                    })
                }))
                .count(),
            5
        );
        assert!(request_history.iter().all(|entry| {
            entry["content"].as_array().is_none_or(|blocks| {
                blocks.iter().all(|block| {
                    !matches!(block["type"].as_str(), Some("tool_use" | "tool_result"))
                })
            })
        }));
        assert!(history.iter().any(|entry| {
            entry
                .pointer("/message/content/0/type")
                .and_then(Value::as_str)
                == Some("text")
        }));
        assert!(history.iter().any(|entry| {
            entry
                .pointer("/message/content/0/type")
                .and_then(Value::as_str)
                == Some("tool_result")
        }));
    }

    #[test]
    fn request_projection_keeps_tool_blocks_from_the_active_turn() {
        let earlier = chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"assistant","content":[
                {"type":"text","text":"earlier answer"},
                {"type":"tool_use","id":"old-1","name":"get_lane","input":{"lane":"mid"}}
            ]}),
        );
        let earlier_result = chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"old-1","content":"old result"}]}),
        );
        let current = chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"assistant","content":[{"type":"tool_use","id":"current-1","name":"get_lane","input":{"lane":"top"}}]}),
        );
        let current_result = chat_entry(
            "anthropic",
            "claude-opus-5-5",
            json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"current-1","content":"current result"}]}),
        );
        let history = vec![earlier, earlier_result, current, current_result];

        let projected = history_for_request(&history, "anthropic", "claude-opus-5-5", 2).unwrap();

        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0]["content"][0]["text"], "earlier answer");
        assert_eq!(projected[1]["content"][0]["id"], "current-1");
        assert_eq!(projected[2]["content"][0]["tool_use_id"], "current-1");
    }

    #[test]
    fn a_match_phase_barrier_cancels_an_inflight_transport_request_with_a_reason() {
        use crate::analytics::protocol::OutgoingRequest;
        use crate::analytics::providers::endpoint::RequestEndpoint;
        use crate::analytics::transport::{Transport, TransportError};

        #[derive(Default)]
        struct BlockingTransport {
            cancelled: AtomicBool,
        }
        impl Transport for BlockingTransport {
            fn post(
                &self,
                _endpoint: &RequestEndpoint,
                _request: &OutgoingRequest,
                cancellation: &Cancellation,
                _on_chunk: &mut dyn FnMut(u16, &[u8]),
            ) -> Result<super::super::transport::ResponseMeta, TransportError> {
                while !self.cancelled.load(Ordering::Acquire) {
                    if cancellation.is_cancelled() {
                        return Err(TransportError::Cancelled);
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(TransportError::Cancelled)
            }

            fn get(
                &self,
                _endpoint: &RequestEndpoint,
                _headers: &[(String, String)],
                _cancellation: &Cancellation,
            ) -> Result<super::super::transport::ResponseMeta, TransportError> {
                Err(TransportError::Network)
            }

            fn cancel_current(&self) {
                self.cancelled.store(true, Ordering::Release);
            }
        }

        let phase_active = Arc::new(AtomicBool::new(false));
        let barrier = {
            let phase_active = phase_active.clone();
            Arc::new(move || phase_active.load(Ordering::Acquire))
                as Arc<dyn Fn() -> bool + Send + Sync>
        };
        let transport = Arc::new(BlockingTransport::default());
        let cancellation = Cancellation::default();
        let stop = Arc::new(AtomicBool::new(false));
        let monitor = watch_match_barrier(
            cancellation.clone(),
            barrier,
            transport.clone(),
            stop.clone(),
        );
        let request = {
            let cancellation = cancellation.clone();
            let transport = transport.clone();
            thread::spawn(move || {
                transport.post(
                    &RequestEndpoint {
                        secure: false,
                        host: "127.0.0.1".into(),
                        port: 4000,
                        path: "/v1/messages".into(),
                    },
                    &OutgoingRequest {
                        headers: Vec::new(),
                        body: Vec::new(),
                    },
                    &cancellation,
                    &mut |_, _| {},
                )
            })
        };

        thread::sleep(Duration::from_millis(20));
        phase_active.store(true, Ordering::Release);
        assert!(matches!(
            request.join().unwrap(),
            Err(TransportError::Cancelled)
        ));
        assert_eq!(cancellation.reason_code(), Some("match_phase_started"));
        assert!(transport.cancelled.load(Ordering::Acquire));
        stop.store(true, Ordering::Release);
        monitor.unwrap().join().unwrap();
    }

    #[test]
    fn gsi_history_match_uses_install_key_and_misses_without_a_matching_hash() {
        let directory = root();
        let store = AnalyticsStore::open(&directory, Some([12; 32]));
        let matched_key = store.match_key("12345").unwrap();
        let matched = entry(matched_key);
        assert!(find_gsi_match(&store, "12345", std::slice::from_ref(&matched)).is_some());
        assert!(find_gsi_match(&store, "54321", std::slice::from_ref(&matched)).is_none());
        let unavailable = AnalyticsStore::open(&directory, None);
        assert!(find_gsi_match(&unavailable, "12345", std::slice::from_ref(&matched)).is_none());
        let _ = fs::remove_dir_all(directory);
    }
}
