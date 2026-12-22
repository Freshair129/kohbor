//! Strict, bounded reports from the control-window renderer for LAB-003.

use super::budget::TriggerRequest;
use super::model::{
    Arrangement, CardForm, CardSection, FieldKind, IdleHeadline, LayoutMode, Locale, Nullable,
    PopoverStateRecord, RendererPage, RendererReportState, RendererStateRecord,
    SecondMonitorSetting, SeenPhase, Side, Size, TriggerKind, TriggerRecord, TriggerSource,
    ViewportRecord,
};
use super::service::RendererReport;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

const MAX_REPORT_BYTES: usize = 4_096;
const MAX_SEQUENCE: u64 = 9_007_199_254_740_991;
const MAX_VIEWPORT_DIMENSION: u32 = 16_384;
const MIN_DEVICE_PIXEL_RATIO: f64 = 0.5;
const MAX_DEVICE_PIXEL_RATIO: f64 = 8.0;
const MAX_REPORTS_PER_SECOND: usize = 5;
const RATE_WINDOW_MS: u64 = 1_000;
const MAX_POPOVER_SLOT: u32 = 9;
const WORST_CASE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReportRejectReason {
    InvalidReport,
    SequenceNonMonotonic,
    RateLimited,
    WrongWindow,
    ServiceNotRunning,
}

impl ReportRejectReason {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidReport => "invalid_report",
            Self::SequenceNonMonotonic => "sequence_non_monotonic",
            Self::RateLimited => "rate_limited",
            Self::WrongWindow => "wrong_window",
            Self::ServiceNotRunning => "service_not_running",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReportError {
    Invalid,
    SequenceNonMonotonic,
    RateLimited,
    WrongWindow,
    NotEnabled,
}

impl ReportError {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Invalid => "UI_EVIDENCE_REPORT_INVALID",
            Self::SequenceNonMonotonic => "UI_EVIDENCE_REPORT_SEQUENCE_REJECTED",
            Self::RateLimited => "UI_EVIDENCE_REPORT_RATE_LIMITED",
            Self::WrongWindow => "CAPABILITY_UNAVAILABLE",
            Self::NotEnabled => "NOT_ENABLED",
        }
    }

    const fn reason(self) -> ReportRejectReason {
        match self {
            Self::Invalid => ReportRejectReason::InvalidReport,
            Self::SequenceNonMonotonic => ReportRejectReason::SequenceNonMonotonic,
            Self::RateLimited => ReportRejectReason::RateLimited,
            Self::WrongWindow => ReportRejectReason::WrongWindow,
            Self::NotEnabled => ReportRejectReason::ServiceNotRunning,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct RendererReportStatus {
    pub(crate) rejected: u64,
    pub(crate) last_reason: Option<ReportRejectReason>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RendererCommandReport {
    report_seq: u64,
    page: Nullable<RendererPage>,
    field_kind: Nullable<FieldKind>,
    idle_headline: Nullable<IdleHeadline>,
    layout_mode: Nullable<LayoutMode>,
    arrangement: Nullable<Arrangement>,
    card_form: Nullable<CardForm>,
    card_sections: Nullable<Vec<CardSection>>,
    too_small: Nullable<bool>,
    second_monitor_setting: Nullable<SecondMonitorSetting>,
    pinned_side: Nullable<Side>,
    popover: Nullable<PopoverStateRecord>,
    measured_box: Nullable<Size>,
    viewport: Nullable<ViewportRecord>,
    phase_seen: Nullable<SeenPhase>,
    host_lost: Nullable<bool>,
    locale: Nullable<Locale>,
    #[serde(default)]
    trigger: Option<Value>,
}

struct StoredReport {
    record: RendererStateRecord,
    received_mono_ms: u64,
}

#[derive(Default)]
struct ReportStoreState {
    latest: Option<StoredReport>,
    last_sequence: Option<u64>,
    accepted_times: VecDeque<u64>,
    status: RendererReportStatus,
}

/// A writer that only counts bytes and fails once the cap is passed, so measuring never allocates the payload.
#[derive(Default)]
struct LimitedCounter {
    written: usize,
}

impl std::io::Write for LimitedCounter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.written = self.written.saturating_add(buf.len());
        if self.written > MAX_REPORT_BYTES {
            return Err(std::io::Error::other("report too large"));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A small shared slot. Reports are never queued; the newest accepted state replaces the previous one.
pub(crate) struct RendererReportStore {
    state: Mutex<ReportStoreState>,
}

impl RendererReportStore {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(ReportStoreState::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, ReportStoreState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn submit(
        &self,
        raw: &Value,
        window_label: &str,
        service_running: bool,
        now_ms: u64,
    ) -> Result<Option<TriggerRequest>, ReportError> {
        if window_label != "control" {
            return self.reject(ReportError::WrongWindow);
        }
        if !service_running {
            return self.reject(ReportError::NotEnabled);
        }
        // The size cap is enforced while encoding, so an oversized payload is never fully serialized.
        let mut counter = LimitedCounter::default();
        if serde_json::to_writer(&mut counter, raw).is_err() || counter.written > MAX_REPORT_BYTES {
            return self.reject(ReportError::Invalid);
        }
        let command: RendererCommandReport = serde_json::from_value(raw.clone())
            .map_err(|_| self.reject_error(ReportError::Invalid))?;
        if !valid_payload(&command) {
            return self.reject(ReportError::Invalid);
        }
        let trigger = match command.trigger.as_ref() {
            Some(value) if !value.is_null() => Some(
                renderer_trigger_request(value, now_ms, command.phase_seen.as_ref().copied())
                    .map_err(|error| self.reject_error(error))?,
            ),
            _ => None,
        };
        let record = RendererStateRecord {
            report_state: RendererReportState::Fresh,
            source: "renderer_reported".to_owned(),
            report_seq: Nullable::some(command.report_seq),
            report_age_ms: Nullable::none(),
            page: command.page,
            field_kind: command.field_kind,
            idle_headline: command.idle_headline,
            layout_mode: command.layout_mode,
            arrangement: command.arrangement,
            card_form: command.card_form,
            card_sections: command.card_sections,
            too_small: command.too_small,
            second_monitor_setting: command.second_monitor_setting,
            pinned_side: command.pinned_side,
            popover: command.popover,
            measured_box: command.measured_box,
            viewport: command.viewport,
            phase_seen: command.phase_seen,
            host_lost: command.host_lost,
            locale: command.locale,
        };

        let mut state = self.lock();
        if state
            .last_sequence
            .is_some_and(|previous| command.report_seq <= previous)
        {
            drop(state);
            return self.reject(ReportError::SequenceNonMonotonic);
        }
        while state
            .accepted_times
            .front()
            .is_some_and(|accepted| now_ms.saturating_sub(*accepted) >= RATE_WINDOW_MS)
        {
            state.accepted_times.pop_front();
        }
        if state.accepted_times.len() >= MAX_REPORTS_PER_SECOND {
            drop(state);
            return self.reject(ReportError::RateLimited);
        }
        state.accepted_times.push_back(now_ms);
        state.last_sequence = Some(command.report_seq);
        state.latest = Some(StoredReport {
            record,
            received_mono_ms: now_ms,
        });
        Ok(trigger)
    }

    fn reject_error(&self, error: ReportError) -> ReportError {
        let _ = self.reject::<()>(error);
        error
    }

    fn reject<T>(&self, error: ReportError) -> Result<T, ReportError> {
        let mut state = self.lock();
        state.status.rejected = state.status.rejected.saturating_add(1);
        state.status.last_reason = Some(error.reason());
        Err(error)
    }

    pub(crate) fn record_rejection(&self, reason: ReportRejectReason) {
        let mut state = self.lock();
        state.status.rejected = state.status.rejected.saturating_add(1);
        state.status.last_reason = Some(reason);
    }

    pub(crate) fn snapshot(&self, now_ms: u64) -> RendererReport {
        let state = self.lock();
        let Some(stored) = state.latest.as_ref() else {
            return RendererReport::default();
        };
        RendererReport {
            age_ms: Some(now_ms.saturating_sub(stored.received_mono_ms)),
            record: Some(stored.record.clone()),
        }
    }

    pub(crate) fn status(&self) -> RendererReportStatus {
        self.lock().status
    }
}

pub(crate) fn global_store() -> Arc<RendererReportStore> {
    static STORE: OnceLock<Arc<RendererReportStore>> = OnceLock::new();
    STORE
        .get_or_init(|| Arc::new(RendererReportStore::new()))
        .clone()
}

pub(crate) fn record_rejection(reason: ReportRejectReason) {
    global_store().record_rejection(reason);
}

fn valid_payload(command: &RendererCommandReport) -> bool {
    if command.report_seq > MAX_SEQUENCE || command.page.as_ref().is_none() {
        return false;
    }
    if command
        .measured_box
        .as_ref()
        .is_some_and(|size| !valid_size(size))
    {
        return false;
    }
    if command.viewport.as_ref().is_some_and(|viewport| {
        !valid_dimension(viewport.inner_width)
            || !valid_dimension(viewport.inner_height)
            || !viewport.device_pixel_ratio.is_finite()
            || !(MIN_DEVICE_PIXEL_RATIO..=MAX_DEVICE_PIXEL_RATIO)
                .contains(&viewport.device_pixel_ratio)
    }) {
        return false;
    }
    if command.popover.as_ref().is_some_and(|popover| {
        popover
            .slot
            .as_ref()
            .is_some_and(|slot| *slot > MAX_POPOVER_SLOT)
            || (!popover.open && popover.slot.as_ref().is_some())
    }) {
        return false;
    }
    if command.card_sections.as_ref().is_some_and(|sections| {
        sections.len() > 7
            || sections.iter().copied().collect::<BTreeSet<_>>().len() != sections.len()
    }) {
        return false;
    }
    true
}

fn valid_dimension(value: u32) -> bool {
    (1..=MAX_VIEWPORT_DIMENSION).contains(&value)
}

fn valid_size(size: &Size) -> bool {
    valid_dimension(size.width) && valid_dimension(size.height)
}

fn renderer_trigger_request(
    value: &Value,
    now_ms: u64,
    phase_seen: Option<SeenPhase>,
) -> Result<TriggerRequest, ReportError> {
    let object = value.as_object().ok_or(ReportError::Invalid)?;
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(ReportError::Invalid)?;
    match kind {
        "idle_headline_changed" => {
            exact_keys(object, &["kind", "from", "to"])?;
            let from = enum_string::<IdleHeadline>(object, "from")?;
            let to = enum_string::<IdleHeadline>(object, "to")?;
            if from == to {
                return Err(ReportError::Invalid);
            }
            Ok(renderer_trigger(
                TriggerKind::IdleHeadlineChanged,
                now_ms,
                BTreeMap::from([
                    ("from".to_owned(), Value::String(from.as_str().to_owned())),
                    ("to".to_owned(), Value::String(to.as_str().to_owned())),
                ]),
                Some(format!("idle:{}", to.as_str())),
            ))
        }
        "live_layout_changed" => {
            exact_keys(object, &["kind", "from", "to"])?;
            let from = object
                .get("from")
                .and_then(Value::as_str)
                .filter(|value| valid_layout_detail(value))
                .ok_or(ReportError::Invalid)?;
            let to = object
                .get("to")
                .and_then(Value::as_str)
                .filter(|value| valid_layout_detail(value))
                .ok_or(ReportError::Invalid)?;
            if from == to {
                return Err(ReportError::Invalid);
            }
            Ok(renderer_trigger(
                TriggerKind::LiveLayoutChanged,
                now_ms,
                BTreeMap::from([
                    ("from".to_owned(), Value::String(from.to_owned())),
                    ("to".to_owned(), Value::String(to.to_owned())),
                ]),
                Some(format!(
                    "layout:{to}:{}",
                    phase_seen.map_or("none", SeenPhase::as_str)
                )),
            ))
        }
        "popover_opened" => {
            exact_keys(object, &["kind", "slot"])?;
            let slot = object
                .get("slot")
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .filter(|slot| *slot <= MAX_POPOVER_SLOT)
                .ok_or(ReportError::Invalid)?;
            Ok(renderer_trigger(
                TriggerKind::PopoverOpened,
                now_ms,
                BTreeMap::from([("slot".to_owned(), json!(slot))]),
                Some(format!("popover:{slot}")),
            ))
        }
        _ => Err(ReportError::Invalid),
    }
}

fn exact_keys(object: &Map<String, Value>, expected: &[&str]) -> Result<(), ReportError> {
    if object.len() == expected.len() && object.keys().all(|key| expected.contains(&key.as_str())) {
        Ok(())
    } else {
        Err(ReportError::Invalid)
    }
}

fn enum_string<T>(object: &Map<String, Value>, key: &str) -> Result<T, ReportError>
where
    T: for<'de> Deserialize<'de>,
{
    let value = object.get(key).ok_or(ReportError::Invalid)?;
    serde_json::from_value(value.clone()).map_err(|_| ReportError::Invalid)
}

fn valid_layout_detail(value: &str) -> bool {
    if value.is_empty() || value.len() > 96 {
        return false;
    }
    let parts: Vec<&str> = value.split(':').collect();
    if parts.is_empty() || parts.len() > 4 || parts.iter().any(|part| part.is_empty()) {
        return false;
    }
    let mode = matches!(
        parts[0],
        "idle" | "field" | "pinned" | "post_game" | "too_small"
    );
    mode && parts[1..].iter().all(|part| {
        matches!(
            *part,
            "side" | "columns" | "rows" | "full" | "row" | "tile" | "portrait" | "left" | "right"
        )
    })
}

fn renderer_trigger(
    kind: TriggerKind,
    fired_mono_ms: u64,
    detail: BTreeMap<String, Value>,
    dedupe_key: Option<String>,
) -> TriggerRequest {
    TriggerRequest {
        trigger: TriggerRecord {
            kind,
            source: TriggerSource::Renderer,
            fired_mono_ms,
            detail,
        },
        dedupe_key,
        transition: None,
        worst_case_bytes: WORST_CASE_BYTES,
    }
}

#[cfg(test)]
pub(super) fn valid_report_value_for_test(report_seq: u64) -> Value {
    json!({
        "report_seq": report_seq,
        "page": "live",
        "field_kind": "field",
        "idle_headline": null,
        "layout_mode": "field",
        "arrangement": "columns",
        "card_form": "row",
        "card_sections": ["name", "kda"],
        "too_small": false,
        "second_monitor_setting": "off",
        "pinned_side": null,
        "popover": { "open": false, "slot": null },
        "measured_box": { "width": 1200, "height": 700 },
        "viewport": { "inner_width": 1200, "inner_height": 700, "device_pixel_ratio": 1.0 },
        "phase_seen": "live",
        "host_lost": false,
        "locale": "th"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn submit(
        store: &RendererReportStore,
        value: &Value,
        window: &str,
        running: bool,
        now_ms: u64,
    ) -> Result<Option<TriggerRequest>, ReportError> {
        store.submit(value, window, running, now_ms)
    }

    #[test]
    fn valid_report_is_visible_with_receive_age() {
        let store = RendererReportStore::new();
        assert_eq!(
            submit(
                &store,
                &valid_report_value_for_test(4),
                "control",
                true,
                100
            ),
            Ok(None)
        );
        let report = store.snapshot(275);
        assert_eq!(report.age_ms, Some(175));
        assert_eq!(
            report.record.as_ref().unwrap().page.0,
            Some(RendererPage::Live)
        );
        assert_eq!(report.record.as_ref().unwrap().report_seq.0, Some(4));
        assert_eq!(store.status(), RendererReportStatus::default());
    }

    #[test]
    fn invalid_payloads_are_rejected_without_replacing_the_last_report() {
        let cases = [
            {
                let mut value = valid_report_value_for_test(1);
                value["unknown"] = json!(true);
                value
            },
            {
                let mut value = valid_report_value_for_test(1);
                value["page"] = json!("player_name_is_not_a_page");
                value
            },
            {
                let mut value = valid_report_value_for_test(1);
                value["page"] = Value::Null;
                value
            },
            {
                let mut value = valid_report_value_for_test(1);
                value["viewport"]["inner_width"] = json!(MAX_VIEWPORT_DIMENSION + 1);
                value
            },
            {
                let mut value = valid_report_value_for_test(1);
                value["extra"] = json!("x".repeat(MAX_REPORT_BYTES + 1));
                value
            },
        ];
        for value in cases {
            let store = RendererReportStore::new();
            let error = submit(&store, &value, "control", true, 10).unwrap_err();
            assert_eq!(error, ReportError::Invalid);
            assert_eq!(error.code(), "UI_EVIDENCE_REPORT_INVALID");
            assert!(store.snapshot(10).record.is_none());
            assert_eq!(
                store.status().last_reason,
                Some(ReportRejectReason::InvalidReport)
            );
        }
    }

    #[test]
    fn sequence_must_be_non_decreasing_and_rate_limit_drops_without_queueing() {
        let store = RendererReportStore::new();
        assert_eq!(
            submit(&store, &valid_report_value_for_test(2), "control", true, 0),
            Ok(None)
        );
        let sequence_error =
            submit(&store, &valid_report_value_for_test(1), "control", true, 10).unwrap_err();
        assert_eq!(sequence_error, ReportError::SequenceNonMonotonic);
        assert_eq!(
            sequence_error.code(),
            "UI_EVIDENCE_REPORT_SEQUENCE_REJECTED"
        );
        // A repeated sequence number is a replay, not a new report: it must not be accepted either.
        assert_eq!(
            submit(&store, &valid_report_value_for_test(2), "control", true, 20),
            Err(ReportError::SequenceNonMonotonic)
        );
        assert_eq!(
            store.snapshot(10).record.as_ref().unwrap().report_seq.0,
            Some(2)
        );

        let rate_store = RendererReportStore::new();
        for sequence in 1..=MAX_REPORTS_PER_SECOND as u64 {
            assert_eq!(
                submit(
                    &rate_store,
                    &valid_report_value_for_test(sequence),
                    "control",
                    true,
                    100
                ),
                Ok(None)
            );
        }
        let rate_error = submit(
            &rate_store,
            &valid_report_value_for_test(6),
            "control",
            true,
            100,
        )
        .unwrap_err();
        assert_eq!(rate_error, ReportError::RateLimited);
        assert_eq!(rate_error.code(), "UI_EVIDENCE_REPORT_RATE_LIMITED");
        assert_eq!(
            rate_store
                .snapshot(100)
                .record
                .as_ref()
                .unwrap()
                .report_seq
                .0,
            Some(5)
        );
        assert_eq!(rate_store.status().rejected, 1);
    }

    #[test]
    fn wrong_window_and_missing_service_are_closed_no_op_rejections() {
        for (window, running, error, code, reason) in [
            (
                "second-monitor",
                true,
                ReportError::WrongWindow,
                "CAPABILITY_UNAVAILABLE",
                ReportRejectReason::WrongWindow,
            ),
            (
                "control",
                false,
                ReportError::NotEnabled,
                "NOT_ENABLED",
                ReportRejectReason::ServiceNotRunning,
            ),
        ] {
            let store = RendererReportStore::new();
            let rejected =
                submit(&store, &valid_report_value_for_test(1), window, running, 0).unwrap_err();
            assert_eq!(rejected, error);
            assert_eq!(rejected.code(), code);
            assert!(store.snapshot(0).record.is_none());
            assert_eq!(store.status().last_reason, Some(reason));
        }
    }

    #[test]
    fn renderer_trigger_matrix_is_closed_and_uses_renderer_source() {
        let allowed = [
            json!({"kind":"idle_headline_changed","from":"checking","to":"ready"}),
            json!({"kind":"live_layout_changed","from":"field:columns:row","to":"too_small"}),
            json!({"kind":"popover_opened","slot":4}),
        ];
        let expected = [
            (
                TriggerKind::IdleHeadlineChanged,
                json!({"from":"checking","to":"ready"}),
            ),
            (
                TriggerKind::LiveLayoutChanged,
                json!({"from":"field:columns:row","to":"too_small"}),
            ),
            (TriggerKind::PopoverOpened, json!({"slot":4})),
        ];
        for (value, (kind, detail)) in allowed.iter().zip(expected) {
            let mut report = valid_report_value_for_test(1);
            report["trigger"] = value.clone();
            let request = submit(&RendererReportStore::new(), &report, "control", true, 12)
                .unwrap()
                .unwrap();
            assert_eq!(request.trigger.kind, kind);
            assert_eq!(request.trigger.source, TriggerSource::Renderer);
            assert_eq!(request.trigger.fired_mono_ms, 12);
            assert_eq!(
                serde_json::to_value(&request.trigger.detail).unwrap(),
                detail
            );
            assert_eq!(request.worst_case_bytes, WORST_CASE_BYTES);
        }
        for trigger in [
            json!({"kind":"phase_changed","from":"none","to":"live"}),
            json!({"kind":"draft_screen_changed","from":"hero_selection","to":"strategy_time"}),
            json!({"kind":"window_settled","width":1280,"height":720}),
            json!({"kind":"topology_changed","from":"unknown","to":"neither"}),
            json!({"kind":"state_disagreement","field":"phase","host":"live","renderer":"none"}),
            json!({"kind":"renderer_silent","seconds":8}),
            json!({"kind":"manual","control":"button"}),
            json!({"kind":"interval"}),
            json!({"kind":"popover_opened","slot":"SENTINEL_CARD_TEXT"}),
            json!({"kind":"idle_headline_changed","from":"ready","to":"ready"}),
            json!({"kind":"live_layout_changed","from":"field::row","to":"too_small"}),
            json!({"kind":"live_layout_changed","from":"unmeasured","to":"field:columns:row"}),
            json!({"kind":"live_layout_changed","from":"field:columns:row","to":"not_live_page"}),
            json!({"kind":"popover_opened","slot":10}),
            json!({"kind":"popover_opened","slot":2,"detail":"sentinel"}),
        ] {
            let mut report = valid_report_value_for_test(1);
            report["trigger"] = trigger;
            let store = RendererReportStore::new();
            assert_eq!(
                submit(&store, &report, "control", true, 12),
                Err(ReportError::Invalid)
            );
            assert!(store.snapshot(12).record.is_none());
        }
    }

    #[test]
    fn error_codes_are_closed_and_payload_text_is_not_retained() {
        assert_eq!(ReportError::Invalid.code(), "UI_EVIDENCE_REPORT_INVALID");
        assert_eq!(
            ReportError::SequenceNonMonotonic.code(),
            "UI_EVIDENCE_REPORT_SEQUENCE_REJECTED"
        );
        assert_eq!(
            ReportError::RateLimited.code(),
            "UI_EVIDENCE_REPORT_RATE_LIMITED"
        );
        let store = RendererReportStore::new();
        let mut value = valid_report_value_for_test(1);
        value["extra"] = json!("SENTINEL_PLAYER_NAME");
        let _ = submit(&store, &value, "control", true, 0);
        assert!(store.snapshot(0).record.is_none());
    }
}
