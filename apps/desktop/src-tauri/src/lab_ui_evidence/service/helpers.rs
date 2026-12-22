//! Bounded schema construction, safe parsing, and disk enumeration helpers.

use super::worker::{CapturedArtifact, StoreEntry, StoreEntryKind};
use super::*;

pub(super) struct ObservedTopology<'a> {
    source: &'a dyn TopologySource,
    control: RefCell<Option<Result<ControlWindowFact, QueryError>>>,
    dota: RefCell<Option<Result<DotaWindowFact, QueryError>>>,
}

impl<'a> ObservedTopology<'a> {
    pub(super) fn new(source: &'a dyn TopologySource) -> Self {
        Self {
            source,
            control: RefCell::new(None),
            dota: RefCell::new(None),
        }
    }

    pub(super) fn control_fact(&self) -> Option<ControlWindowFact> {
        self.control
            .borrow()
            .as_ref()
            .and_then(|result| result.clone().ok())
    }

    pub(super) fn dota_fact(&self) -> Option<DotaWindowFact> {
        self.dota
            .borrow()
            .as_ref()
            .and_then(|result| result.clone().ok())
    }
}

impl TopologySource for ObservedTopology<'_> {
    fn monitors(&self) -> Result<Vec<topology::RawMonitor>, QueryError> {
        self.source.monitors()
    }

    fn dota_window(&self) -> Result<DotaWindowFact, QueryError> {
        let result = self.source.dota_window();
        *self.dota.borrow_mut() = Some(result.clone());
        result
    }

    fn control_window(&self) -> Result<ControlWindowFact, QueryError> {
        let result = self.source.control_window();
        *self.control.borrow_mut() = Some(result.clone());
        result
    }
}

pub(super) fn make_artifact_records(
    evidence_id: &EvidenceId,
    encoded: &[CapturedArtifact],
    snapshot: &TopologySnapshot,
    control_fact: Option<&ControlWindowFact>,
    dota_fact: Option<&DotaWindowFact>,
    facts: &HostFacts,
    t0: u64,
) -> Vec<ArtifactRecord> {
    encoded
        .iter()
        .map(|capture| {
            let role = capture.role;
            let image = &capture.image;
            let monitor_index = match role {
                ArtifactRole::DotaMonitor => snapshot.dota_monitor_index,
                ArtifactRole::KohborMonitor | ArtifactRole::KohborView => {
                    snapshot.control_monitor_index
                }
                ArtifactRole::SharedMonitor => snapshot
                    .dota_monitor_index
                    .or(snapshot.control_monitor_index),
            };
            let monitor = monitor_index.and_then(|index| {
                snapshot
                    .monitors
                    .iter()
                    .find(|monitor| monitor.monitor_index == index)
            });
            let source_rect = match capture.source_rect.as_ref() {
                Some(rect) => Some(rect.clone()),
                None if role != ArtifactRole::KohborView => monitor.map(|item| item.rect.clone()),
                None => None,
            };
            let contains = match role {
                ArtifactRole::DotaMonitor => vec![ContainedRole::Dota],
                ArtifactRole::KohborMonitor | ArtifactRole::KohborView => {
                    vec![ContainedRole::KohborControl]
                }
                ArtifactRole::SharedMonitor => {
                    vec![ContainedRole::Dota, ContainedRole::KohborControl]
                }
            };
            let _ = (control_fact, dota_fact, facts);
            ArtifactRecord {
                artifact_id: ArtifactId::new(evidence_id.clone(), role.slug()),
                role,
                file: format!("e{:04}.{}.png", evidence_id.seq(), role.slug().as_str()),
                format: "png".to_owned(),
                byte_size: image.byte_size,
                sha256: image.sha256.clone(),
                pixel_width: image.pixel_width,
                pixel_height: image.pixel_height,
                method: capture.method,
                monitor_index: Nullable(monitor_index),
                monitor_rect: Nullable(monitor.map(|monitor| monitor.rect.clone())),
                source_rect: Nullable(source_rect),
                scale_factor: Nullable(monitor.and_then(|monitor| monitor.scale_factor.0)),
                contains,
                captured_mono_ms: image.captured_mono_ms,
                t_rel_ms: signed_delta(image.captured_mono_ms, t0),
                pixel_check: image.pixel_check.clone(),
                main_thread_us: capture.main_thread_us.clone(),
            }
        })
        .collect()
}

pub(super) fn make_unavailable_records(
    unavailable: Vec<(ArtifactRole, UnavailableReason)>,
) -> Vec<UnavailableRecord> {
    let mut result = Vec::new();
    for (role, reason) in unavailable {
        add_unavailable_record(&mut result, role.as_str(), reason);
    }
    result
}

pub(super) fn add_unavailable(
    unavailable: &mut Vec<(ArtifactRole, UnavailableReason)>,
    role: ArtifactRole,
    reason: UnavailableReason,
) {
    if let Some(entry) = unavailable.iter_mut().find(|entry| entry.0 == role) {
        entry.1 = reason;
    } else {
        unavailable.push((role, reason));
    }
}

pub(super) fn add_unavailable_record(
    unavailable: &mut Vec<UnavailableRecord>,
    target: &str,
    reason: UnavailableReason,
) {
    if let Some(entry) = unavailable.iter_mut().find(|entry| entry.target == target) {
        entry.reason = reason;
        entry.detail = Nullable::none();
    } else {
        unavailable.push(UnavailableRecord {
            target: target.to_owned(),
            reason,
            detail: Nullable::none(),
        });
    }
}

pub(super) fn make_state_record(
    facts: &HostFacts,
    report: &RendererReport,
    snapshot: &TopologySnapshot,
    control_fact: Option<&ControlWindowFact>,
    dota_fact: Option<&DotaWindowFact>,
) -> StateRecord {
    let renderer = make_renderer_state(report);
    let (phase_agreement, geometry_agreement) = state_agreements(facts, &renderer);
    let control_index = snapshot.control_monitor_index;
    let control_state = match control_fact {
        Some(ControlWindowFact::Visible(_)) => WindowState::Visible,
        Some(ControlWindowFact::Minimized) => WindowState::Minimized,
        Some(ControlWindowFact::Hidden) => WindowState::HiddenToTray,
        None => WindowState::Unknown,
    };
    let control_facts = facts.control.as_ref();
    let (dota_process, dota_window) = match dota_fact {
        Some(DotaWindowFact::NotRunning) => (
            facts
                .dota
                .as_ref()
                .and_then(|dota| dota.process_state)
                .unwrap_or(DotaProcessState::NotRunning),
            DotaWindowState::NoVisibleWindow,
        ),
        Some(DotaWindowFact::NoVisibleWindow) => (
            facts
                .dota
                .as_ref()
                .and_then(|dota| dota.process_state)
                .unwrap_or(DotaProcessState::Unknown),
            DotaWindowState::NoVisibleWindow,
        ),
        Some(DotaWindowFact::Visible(_)) => (
            facts
                .dota
                .as_ref()
                .and_then(|dota| dota.process_state)
                .unwrap_or(DotaProcessState::Running),
            DotaWindowState::Visible,
        ),
        None => (
            facts
                .dota
                .as_ref()
                .and_then(|dota| dota.process_state)
                .unwrap_or(DotaProcessState::Unknown),
            facts
                .dota
                .as_ref()
                .and_then(|dota| dota.window_state)
                .unwrap_or(DotaWindowState::Unknown),
        ),
    };
    let dota_rect = dota_fact.and_then(|fact| match fact {
        DotaWindowFact::Visible(rect) => Some(rect.clone()),
        DotaWindowFact::NotRunning | DotaWindowFact::NoVisibleWindow => None,
    });
    let fullscreen_hint = facts
        .dota
        .as_ref()
        .and_then(|dota| dota.fullscreen_hint)
        .unwrap_or(FullscreenHint::Unknown);
    // The schema uses run_start when phase age is unknown; it does not mean the phase changed.
    let phase_since = if facts.phase_age_ms.is_some() {
        PhaseSince::ObservedChange
    } else {
        PhaseSince::RunStart
    };
    StateRecord {
        host: HostStateRecord {
            phase: Nullable(facts.phase),
            phase_since,
            phase_age_ms: Nullable(facts.phase_age_ms),
            session_epoch: Nullable(facts.session_epoch),
            draft_screen: Nullable(facts.draft_screen),
            game_clock_s: Nullable(facts.game_clock_s),
            gsi: facts.gsi.clone().unwrap_or(HostGsiRecord {
                intake_state: Nullable::none(),
                last_admitted_age_ms: Nullable::none(),
                ownership: model::GsiOwnership::Unknown,
            }),
            steam: facts.steam.clone().unwrap_or(SteamStateRecord {
                steam_running: Nullable::none(),
                dota_running: Nullable::none(),
                launch_pending: Nullable::none(),
            }),
            capture: facts.capture.clone().unwrap_or(HostCaptureRecord {
                phase: Nullable::none(),
                paused: Nullable::none(),
                phase_reason: Nullable::none(),
            }),
        },
        renderer,
        agreement: AgreementRecord {
            phase: phase_agreement,
            geometry: geometry_agreement,
            detail: Nullable::none(),
        },
        kohbor_window: KohborWindowRecord {
            state: control_state,
            outer_rect: Nullable(control_fact.and_then(|fact| match fact {
                ControlWindowFact::Visible(rect) => Some(rect.clone()),
                ControlWindowFact::Hidden | ControlWindowFact::Minimized => None,
            })),
            inner_size: Nullable(control_facts.and_then(|control| control.inner_size.clone())),
            scale_factor: Nullable(
                control_facts
                    .and_then(|control| control.scale_factor)
                    .filter(|value| value.is_finite() && *value > 0.0),
            ),
            monitor_index: Nullable(control_index),
            foreground: Nullable(control_facts.and_then(|control| control.foreground)),
            maximized: Nullable(control_facts.and_then(|control| control.maximized)),
            spans_monitors: control_facts.and_then(|control| control.spans_monitors),
        },
        dota: DotaStateRecord {
            process_state: dota_process,
            window_state: dota_window,
            rect: Nullable(dota_rect),
            monitor_index: Nullable(snapshot.dota_monitor_index),
            fullscreen_hint,
            foreground: Nullable(facts.dota.as_ref().and_then(|dota| dota.foreground)),
            occluded: Nullable(facts.dota.as_ref().and_then(|dota| dota.occluded)),
        },
        overlays: OverlayStateRecord {
            visible_to_capture: facts.overlays_visible_to_capture,
        },
    }
}

/// The stored state and the live disagreement watcher share these exact comparisons.
pub(super) fn state_agreements(
    facts: &HostFacts,
    renderer: &RendererStateRecord,
) -> (Agreement, Agreement) {
    let reported_phase = renderer
        .phase_seen
        .as_ref()
        .copied()
        .and_then(seen_host_phase);
    let phase_agreement = match (facts.phase, reported_phase, renderer.report_state) {
        (Some(host), Some(reported), RendererReportState::Fresh) => {
            if host == reported {
                Agreement::Agree
            } else {
                Agreement::Disagree
            }
        }
        _ => Agreement::NotComparable,
    };
    let geometry_agreement = match (
        facts
            .control
            .as_ref()
            .and_then(|control| control.inner_size.as_ref()),
        renderer.viewport.as_ref(),
        renderer.report_state,
    ) {
        (Some(host), Some(viewport), RendererReportState::Fresh) => {
            let ratio = viewport.device_pixel_ratio;
            let width = f64::from(viewport.inner_width) * ratio;
            let height = f64::from(viewport.inner_height) * ratio;
            if (width - f64::from(host.width)).abs() <= 2.0
                && (height - f64::from(host.height)).abs() <= 2.0
            {
                Agreement::Agree
            } else {
                Agreement::Disagree
            }
        }
        _ => Agreement::NotComparable,
    };
    (phase_agreement, geometry_agreement)
}

pub(super) fn make_renderer_state(report: &RendererReport) -> RendererStateRecord {
    let age = report.age_ms.or_else(|| {
        report
            .record
            .as_ref()
            .and_then(|record| record.report_age_ms.as_ref().copied())
    });
    let Some(mut record) = report.record.clone() else {
        return never_renderer_state();
    };
    let Some(age_ms) = age else {
        return never_renderer_state();
    };
    record.source = "renderer_reported".to_owned();
    record.report_age_ms = Nullable::some(age_ms);
    record.report_state = if age_ms <= RENDERER_STALE_MS {
        RendererReportState::Fresh
    } else {
        RendererReportState::Stale
    };
    record
}

pub(super) fn never_renderer_state() -> RendererStateRecord {
    RendererStateRecord {
        report_state: RendererReportState::Never,
        source: "renderer_reported".to_owned(),
        report_seq: Nullable::none(),
        report_age_ms: Nullable::none(),
        page: Nullable::none(),
        field_kind: Nullable::none(),
        idle_headline: Nullable::none(),
        layout_mode: Nullable::none(),
        arrangement: Nullable::none(),
        card_form: Nullable::none(),
        card_sections: Nullable::none(),
        too_small: Nullable::none(),
        second_monitor_setting: Nullable::none(),
        pinned_side: Nullable::none(),
        popover: Nullable::none(),
        measured_box: Nullable::none(),
        viewport: Nullable::none(),
        phase_seen: Nullable::none(),
        host_lost: Nullable::none(),
        locale: Nullable::none(),
    }
}

pub(super) fn report_state(report: &RendererReport) -> RendererReportState {
    let state = make_renderer_state(report);
    state.report_state
}

pub(super) fn seen_host_phase(phase: model::SeenPhase) -> Option<HostPhase> {
    match phase {
        model::SeenPhase::None => Some(HostPhase::None),
        model::SeenPhase::Draft => Some(HostPhase::Draft),
        model::SeenPhase::Pregame => Some(HostPhase::Pregame),
        model::SeenPhase::Live => Some(HostPhase::Live),
        model::SeenPhase::PostGame => Some(HostPhase::PostGame),
        model::SeenPhase::Unsupported => None,
    }
}

pub(super) fn serialize_set_with_budget(
    record: &mut SetRecord,
    artifact_bytes: u64,
    run_bytes_before: u64,
    total_bytes_before: u64,
) -> Option<Vec<u8>> {
    let mut previous_len = usize::MAX;
    for _ in 0..4 {
        let bytes = serde_json::to_vec_pretty(record).ok()?;
        let set_len = u64::try_from(bytes.len()).ok()?;
        let total_after = total_bytes_before
            .checked_add(artifact_bytes)?
            .checked_add(set_len)?;
        record.budget.run_bytes = run_bytes_before
            .checked_add(artifact_bytes)?
            .checked_add(set_len)?;
        record.budget.total_bytes_after = total_after;
        if bytes.len() == previous_len {
            return serde_json::to_vec_pretty(record).ok();
        }
        previous_len = bytes.len();
    }
    serde_json::to_vec_pretty(record).ok()
}

pub(super) fn worst_case_bound(requests: &[CopyRequest], view_requested: bool) -> u64 {
    let mut bound = SET_METADATA_BOUND.saturating_add(INDEX_AND_CLOSE_BOUND);
    for request in requests {
        let pixels = u64::from(request.rect.width).saturating_mul(u64::from(request.rect.height));
        bound = bound
            .saturating_add(pixels.saturating_mul(5))
            .saturating_add(PNG_PER_PIXEL_OVERHEAD);
    }
    if view_requested {
        bound = bound.saturating_add(view_capture::MAX_VIEW_PNG_BYTES as u64);
    }
    bound
}

pub(super) fn signed_delta(value: u64, base: u64) -> i64 {
    if value >= base {
        i64::try_from(value - base).unwrap_or(i64::MAX)
    } else {
        -i64::try_from(base - value).unwrap_or(i64::MAX)
    }
}

pub(super) fn set_folder_name(seq: u32, utc: &str, kind: TriggerKind) -> String {
    let digits = utc
        .chars()
        .filter(char::is_ascii_digit)
        .take(14)
        .collect::<String>();
    let time = if digits.len() == 14 {
        digits.get(8..14).unwrap_or("000000").to_owned()
    } else {
        "000000".to_owned()
    };
    format!("e{seq:04}_{time}Z_{}", kind.as_str().replace('_', "-"))
}

pub(super) fn compact_timestamp(utc: &str) -> Option<String> {
    let digits = utc
        .chars()
        .filter(char::is_ascii_digit)
        .take(14)
        .collect::<String>();
    if digits.len() != 14 {
        return None;
    }
    let date = digits.get(..8)?;
    let time = digits.get(8..14)?;
    Some(format!("{date}T{time}Z"))
}

pub(super) fn sanitize_request(mut request: TriggerRequest) -> Option<TriggerRequest> {
    if request.trigger.source != expected_source(request.trigger.kind) {
        return None;
    }
    request.trigger.detail = sanitize_detail(request.trigger.kind, request.trigger.detail);
    request.transition = request
        .transition
        .filter(|(from, to)| safe_phase(from) && safe_phase(to));
    request.dedupe_key = request.dedupe_key.filter(|key| {
        !key.is_empty()
            && key.len() <= 96
            && key.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'-' | b'.')
            })
    });
    request.worst_case_bytes = request.worst_case_bytes.max(1);
    Some(request)
}

pub(super) fn sanitize_detail(
    kind: TriggerKind,
    detail: BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut safe = BTreeMap::new();
    for (key, value) in detail {
        let allowed_key = match kind {
            TriggerKind::PhaseChanged => matches!(key.as_str(), "from" | "to" | "session_epoch"),
            TriggerKind::DraftScreenChanged => {
                matches!(key.as_str(), "from" | "to" | "session_epoch")
            }
            TriggerKind::IdleHeadlineChanged => matches!(key.as_str(), "from" | "to"),
            TriggerKind::LiveLayoutChanged => matches!(key.as_str(), "from" | "to"),
            TriggerKind::WindowSettled => matches!(
                key.as_str(),
                "x" | "y" | "width" | "height" | "monitor_index"
            ),
            TriggerKind::PopoverOpened => key == "slot",
            TriggerKind::TopologyChanged => matches!(key.as_str(), "from" | "to"),
            TriggerKind::StateDisagreement => matches!(key.as_str(), "field" | "host" | "renderer"),
            TriggerKind::RendererSilent => key == "seconds",
            TriggerKind::Manual => key == "control",
            TriggerKind::Interval => false,
        };
        if !allowed_key {
            continue;
        }
        let value = match value {
            Value::String(text) if safe_detail_string(kind, key.as_str(), &text) => {
                Value::String(text)
            }
            Value::Number(number) => Value::Number(number),
            Value::Bool(value) => Value::Bool(value),
            _ => continue,
        };
        safe.insert(key, value);
    }
    safe
}

pub(super) fn safe_detail_string(kind: TriggerKind, key: &str, value: &str) -> bool {
    match key {
        "from" | "to" if kind == TriggerKind::PhaseChanged => safe_phase(value),
        "from" | "to" if kind == TriggerKind::DraftScreenChanged => {
            matches!(value, "hero_selection" | "strategy_time")
        }
        "from" | "to" if kind == TriggerKind::IdleHeadlineChanged => matches!(
            value,
            "checking"
                | "host_lost"
                | "steam_missing"
                | "gsi_missing"
                | "dota_closed"
                | "dota_unknown"
                | "launching"
                | "gsi_restart"
                | "gsi_stale"
                | "gsi_problem"
                | "game_loading"
                | "ready"
        ),
        "from" | "to" if kind == TriggerKind::TopologyChanged => matches!(
            value,
            "two_monitor_split"
                | "single_monitor_shared"
                | "multi_monitor_same"
                | "kohbor_only"
                | "dota_only"
                | "neither"
                | "unknown"
        ),
        "control" if kind == TriggerKind::Manual => matches!(value, "hotkey" | "button"),
        "field" if kind == TriggerKind::StateDisagreement => matches!(value, "phase" | "geometry"),
        "host" | "renderer" if kind == TriggerKind::StateDisagreement => safe_phase(value),
        "from" | "to" if kind == TriggerKind::LiveLayoutChanged => safe_layout(value),
        _ => false,
    }
}

pub(super) fn safe_phase(value: &str) -> bool {
    matches!(
        value,
        "none" | "draft" | "pregame" | "live" | "post_game" | "unsupported"
    )
}

pub(super) fn safe_layout(value: &str) -> bool {
    value.split(':').all(|part| {
        matches!(
            part,
            "idle"
                | "field"
                | "pinned"
                | "post_game"
                | "too_small"
                | "full"
                | "row"
                | "tile"
                | "portrait"
                | "side"
                | "columns"
                | "rows"
                | "left"
                | "right"
        )
    })
}

pub(super) fn expected_source(kind: TriggerKind) -> TriggerSource {
    match kind {
        TriggerKind::PhaseChanged
        | TriggerKind::DraftScreenChanged
        | TriggerKind::WindowSettled
        | TriggerKind::TopologyChanged
        | TriggerKind::StateDisagreement
        | TriggerKind::RendererSilent => TriggerSource::Host,
        TriggerKind::IdleHeadlineChanged
        | TriggerKind::LiveLayoutChanged
        | TriggerKind::PopoverOpened => TriggerSource::Renderer,
        TriggerKind::Manual => TriggerSource::Manual,
        TriggerKind::Interval => TriggerSource::Timer,
    }
}

pub(super) fn skip_name(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::Disabled => "disabled",
        SkipReason::Duplicate => "duplicate",
        SkipReason::KindCap => "kind_cap",
        SkipReason::Spacing => "spacing",
        SkipReason::Rate => "rate",
        SkipReason::Busy => "busy",
        SkipReason::AutoSets => "auto_sets",
        SkipReason::ManualSets => "manual_sets",
        SkipReason::RunBytes => "run_bytes",
        SkipReason::TotalCap => "total_cap",
        SkipReason::FlapSuppressed => "flap_suppressed",
    }
}

pub(super) fn all_skip_reasons() -> [SkipReason; 11] {
    [
        SkipReason::Disabled,
        SkipReason::Duplicate,
        SkipReason::KindCap,
        SkipReason::Spacing,
        SkipReason::Rate,
        SkipReason::Busy,
        SkipReason::AutoSets,
        SkipReason::ManualSets,
        SkipReason::RunBytes,
        SkipReason::TotalCap,
        SkipReason::FlapSuppressed,
    ]
}

pub(super) fn run_budget_name(which: RunBudgetWhich) -> &'static str {
    match which {
        RunBudgetWhich::AutoSets => "auto_sets",
        RunBudgetWhich::ManualSets => "manual_sets",
        RunBudgetWhich::Bytes => "bytes",
    }
}

pub(super) fn field(key: &'static str, value: String) -> LogField {
    LogField { key, value }
}

pub(super) fn scan_run_bytes(store: &dyn EvidenceStore, path: &Path) -> io::Result<u64> {
    let entries = match store.entries(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    scan_entries(store, entries)
}

pub(super) fn scan_directory_bytes(store: &dyn EvidenceStore, path: &Path) -> io::Result<u64> {
    let entries = store.entries(path)?;
    scan_entries(store, entries)
}

fn scan_entries(store: &dyn EvidenceStore, entries: Vec<StoreEntry>) -> io::Result<u64> {
    let mut total = 0_u64;
    for entry in entries {
        let bytes = match entry.kind {
            StoreEntryKind::File => store.file_len(&entry.path)?,
            StoreEntryKind::Directory => scan_directory_bytes(store, &entry.path)?,
            StoreEntryKind::Other => 0,
        };
        total = total
            .checked_add(bytes)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "run byte count overflow"))?;
    }
    Ok(total)
}

pub(super) fn load_viewer_runs(
    store: &dyn EvidenceStore,
    runs_path: &Path,
) -> io::Result<Vec<ViewerRun>> {
    let run_entries = match store.entries(runs_path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut runs = Vec::new();
    for entry in run_entries {
        if entry.kind != StoreEntryKind::Directory {
            continue;
        }
        let run_folder_name = entry
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if run_folder_name.is_empty()
            || run_folder_name.contains(['/', '\\'])
            || run_folder_name == ".."
        {
            continue;
        }
        let folder = entry.path;
        let run_bytes = match store.read_file(&folder.join("run.json")) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let run = match serde_json::from_slice::<RunRecord>(&run_bytes) {
            Ok(run) if run.validate().is_ok() && run.run_id.as_str() == run_folder_name => run,
            _ => continue,
        };
        let index_path = folder.join("index.jsonl");
        let (closed, flap_suppressed_events) = read_run_end(store, &index_path);
        let mut sets = Vec::new();
        let sets_path = folder.join(SETS_DIR_NAME);
        if let Ok(set_entries) = store.entries(&sets_path) {
            for set_entry in set_entries {
                if set_entry.kind != StoreEntryKind::Directory {
                    continue;
                }
                let set_folder = set_entry
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if set_folder.ends_with(".partial") || set_folder.contains(['/', '\\']) {
                    continue;
                }
                let bytes = match store.read_file(&set_entry.path.join("set.json")) {
                    Ok(bytes) => bytes,
                    Err(_) => continue,
                };
                let record = match serde_json::from_slice::<SetRecord>(&bytes) {
                    Ok(record)
                        if record.validate().is_ok()
                            && record.run_id == run.run_id
                            && record.folder == set_folder =>
                    {
                        record
                    }
                    _ => continue,
                };
                sets.push(ViewerSet {
                    folder: set_folder,
                    record,
                });
            }
        }
        runs.push(ViewerRun {
            run,
            run_folder_name,
            closed,
            flap_suppressed_events,
            sets,
        });
    }
    Ok(runs)
}

pub(super) fn read_run_end(store: &dyn EvidenceStore, path: &Path) -> (ViewerRunEnd, u64) {
    let Ok(bytes) = store.read_file(path) else {
        return (ViewerRunEnd::EndUnknown, 0);
    };
    let mut complete_and_valid = bytes.last() == Some(&b'\n');
    let mut terminal_record_is_closed = false;
    let mut flap = 0_u64;
    let lines = bytes.split(|byte| *byte == b'\n');
    let line_count = lines.clone().count();
    for (index, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        if index + 1 == line_count && bytes.last() != Some(&b'\n') {
            complete_and_valid = false;
            break;
        }
        match serde_json::from_slice::<IndexLine>(line) {
            Ok(record) if record.validate().is_ok() => {
                terminal_record_is_closed = matches!(record, IndexLine::RunClosed { .. });
                if matches!(record, IndexLine::FlapSuppressed { .. }) {
                    flap = flap.saturating_add(1);
                }
            }
            _ => {
                complete_and_valid = false;
                terminal_record_is_closed = false;
            }
        }
    }
    (
        if complete_and_valid && terminal_record_is_closed {
            ViewerRunEnd::Closed
        } else {
            ViewerRunEnd::EndUnknown
        },
        flap,
    )
}
