//! Strict record types for the LAB-003 manifests, sets, index, and cap ledger.

use super::ids::{ArtifactId, EvidenceId, IdError, RoleSlug, RunId};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

pub(crate) const EVIDENCE_TEXT: &str = "diagnostic only, not acceptance evidence for any class";
pub(crate) const EVIDENCE_ROLE_TEXT: &str = "diagnostic_attachment";
pub(crate) const REDACTION_TEXT: &str = "none: frames are unredacted";

/// A required JSON value that may explicitly be `null`. Unlike `Option<T>` as a field type,
/// this wrapper makes serde reject an absent property as well as an invalid value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Nullable<T>(pub(crate) Option<T>);

impl<T> Nullable<T> {
    pub(crate) fn some(value: T) -> Self {
        Self(Some(value))
    }

    pub(crate) fn none() -> Self {
        Self(None)
    }

    pub(crate) fn as_ref(&self) -> Option<&T> {
        self.0.as_ref()
    }
}

impl<T: Serialize> Serialize for Nullable<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.0.serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Nullable<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Option::<T>::deserialize(deserializer).map(Self)
    }
}

macro_rules! closed_enum {
    ($name:ident { $($variant:ident => $value:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
        pub(crate) enum $name {
            $(#[serde(rename = $value)] $variant),+
        }

        impl $name {
            pub(crate) fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
        }
    };
}

closed_enum!(TriggerKind {
    PhaseChanged => "phase_changed",
    DraftScreenChanged => "draft_screen_changed",
    IdleHeadlineChanged => "idle_headline_changed",
    LiveLayoutChanged => "live_layout_changed",
    WindowSettled => "window_settled",
    PopoverOpened => "popover_opened",
    TopologyChanged => "topology_changed",
    StateDisagreement => "state_disagreement",
    RendererSilent => "renderer_silent",
    Manual => "manual",
    Interval => "interval",
});
closed_enum!(TriggerSource {
    Host => "host",
    Renderer => "renderer",
    Manual => "manual",
    Timer => "timer",
});
closed_enum!(TopologyClass {
    TwoMonitorSplit => "two_monitor_split",
    SingleMonitorShared => "single_monitor_shared",
    MultiMonitorSame => "multi_monitor_same",
    KohborOnly => "kohbor_only",
    DotaOnly => "dota_only",
    Neither => "neither",
    Unknown => "unknown",
});
closed_enum!(ArtifactRole {
    DotaMonitor => "dota_monitor",
    KohborMonitor => "kohbor_monitor",
    SharedMonitor => "shared_monitor",
    KohborView => "kohbor_view",
});
closed_enum!(MonitorRole {
    Dota => "dota",
    KohborControl => "kohbor_control",
});
closed_enum!(UnavailableReason {
    DotaNotRunning => "dota_not_running",
    DotaNoVisibleWindow => "dota_no_visible_window",
    DotaExclusiveFullscreen => "dota_exclusive_fullscreen",
    KohborMinimized => "kohbor_minimized",
    KohborHidden => "kohbor_hidden",
    MonitorQueryFailed => "monitor_query_failed",
    WindowQueryFailed => "window_query_failed",
    ScreenCopyFailed => "screen_copy_failed",
    FrameAllBlack => "frame_all_black",
    FrameSingleColour => "frame_single_colour",
    EncoderDimensionLimit => "encoder_dimension_limit",
    EncodeFailed => "encode_failed",
    ViewCaptureFailed => "view_capture_failed",
    ViewCaptureTimeout => "view_capture_timeout",
    ViewCaptureUnsupported => "view_capture_unsupported",
    TopologyChangedDuringCapture => "topology_changed_during_capture",
    RendererReportNever => "renderer_report_never",
    RendererReportStale => "renderer_report_stale",
    NamesDisplayedNoDecision => "names_displayed_no_decision",
    BudgetExhaustedImagesDropped => "budget_exhausted_images_dropped",
});
closed_enum!(ArtifactMethod {
    GdiBitblt => "gdi_bitblt",
    Webview2CapturePreview => "webview2_capture_preview",
    DxgiDuplication => "dxgi_duplication",
    GdiCropOfMonitorFrame => "gdi_crop_of_monitor_frame",
});
closed_enum!(ContainedRole {
    Dota => "dota",
    KohborControl => "kohbor_control",
});
closed_enum!(HostPhase {
    None => "none",
    Draft => "draft",
    Pregame => "pregame",
    Live => "live",
    PostGame => "post_game",
});
closed_enum!(PhaseSince {
    ObservedChange => "observed_change",
    RunStart => "run_start",
});
closed_enum!(DraftScreen {
    HeroSelection => "hero_selection",
    StrategyTime => "strategy_time",
});
closed_enum!(GsiOwnership {
    Verified => "verified",
    Unverified => "unverified",
    Mismatch => "mismatch",
    Unknown => "unknown",
});
closed_enum!(RendererReportState {
    Fresh => "fresh",
    Stale => "stale",
    Never => "never",
});
closed_enum!(RendererPage {
    Overview => "overview",
    Live => "live",
    Packs => "packs",
    Insights => "insights",
    Gamedata => "gamedata",
    Store => "store",
    Status => "status",
    Logs => "logs",
    Settings => "settings",
    Account => "account",
});
closed_enum!(FieldKind {
    Idle => "idle",
    Field => "field",
});
closed_enum!(IdleHeadline {
    Checking => "checking",
    HostLost => "host_lost",
    SteamMissing => "steam_missing",
    GsiMissing => "gsi_missing",
    DotaClosed => "dota_closed",
    DotaUnknown => "dota_unknown",
    Launching => "launching",
    GsiRestart => "gsi_restart",
    GsiStale => "gsi_stale",
    GsiProblem => "gsi_problem",
    GameLoading => "game_loading",
    Ready => "ready",
});
closed_enum!(LayoutMode {
    Idle => "idle",
    Field => "field",
    Pinned => "pinned",
    PostGame => "post_game",
    TooSmall => "too_small",
    Unmeasured => "unmeasured",
    NotLivePage => "not_live_page",
});
closed_enum!(Arrangement {
    Side => "side",
    Columns => "columns",
    Rows => "rows",
});
closed_enum!(CardForm {
    Full => "full",
    Row => "row",
    Tile => "tile",
    Portrait => "portrait",
});
closed_enum!(CardSection {
    Mana => "mana",
    Kda => "kda",
    Name => "name",
    Econ => "econ",
    Items => "items",
    Abilities => "abilities",
    Stats => "stats",
});
closed_enum!(SecondMonitorSetting {
    Off => "off",
    Left => "left",
    Right => "right",
});
closed_enum!(Side {
    Left => "left",
    Right => "right",
});
closed_enum!(SeenPhase {
    None => "none",
    Draft => "draft",
    Pregame => "pregame",
    Live => "live",
    PostGame => "post_game",
    Unsupported => "unsupported",
});
closed_enum!(Locale {
    Thai => "th",
    English => "en",
});
closed_enum!(Agreement {
    Agree => "agree",
    Disagree => "disagree",
    NotComparable => "not_comparable",
});
closed_enum!(WindowState {
    Visible => "visible",
    Minimized => "minimized",
    HiddenToTray => "hidden_to_tray",
    Unknown => "unknown",
});
closed_enum!(DotaProcessState {
    Running => "running",
    NotRunning => "not_running",
    Unknown => "unknown",
});
closed_enum!(DotaWindowState {
    Visible => "visible",
    NoVisibleWindow => "no_visible_window",
    Unknown => "unknown",
});
closed_enum!(FullscreenHint {
    Windowed => "windowed",
    BorderlessFullscreen => "borderless_fullscreen",
    ExclusiveFullscreen => "exclusive_fullscreen",
    Unknown => "unknown",
});
closed_enum!(BuildProfile {
    Debug => "debug",
    Release => "release",
});
closed_enum!(ExeSha256State {
    Hashed => "hashed",
    Unreadable => "unreadable",
});
closed_enum!(UiEvidenceEnabledBy {
    SavedSetting => "saved_setting",
    Environment => "environment",
});
closed_enum!(CountedBy {
    FolderScan => "folder_scan",
    RunningTotal => "running_total",
});
closed_enum!(LedgerStopReason {
    CapReached => "cap_reached",
    WriteFailed => "write_failed",
    DiskFull => "disk_full",
});
closed_enum!(IndexPauseBy {
    Owner => "owner",
    Cap => "cap",
    Error => "error",
});
closed_enum!(RunBudgetWhich {
    AutoSets => "auto_sets",
    ManualSets => "manual_sets",
    Bytes => "bytes",
});

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rect {
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Size {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Monitor {
    pub(crate) monitor_index: u32,
    pub(crate) primary: Nullable<bool>,
    pub(crate) rect: Rect,
    pub(crate) scale_factor: Nullable<f64>,
    pub(crate) roles: Vec<MonitorRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) note: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Topology {
    pub(crate) class: TopologyClass,
    pub(crate) monitor_count: Nullable<u32>,
    pub(crate) monitors: Vec<Monitor>,
    pub(crate) topology_seq: u64,
    pub(crate) changed_since_run_start: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BuildFeatures {
    pub(crate) lab: bool,
    pub(crate) demo: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BuildRecord {
    pub(crate) app_version: String,
    pub(crate) git_sha_short: Nullable<String>,
    pub(crate) git_dirty: Nullable<bool>,
    pub(crate) source_revision_full: Nullable<String>,
    pub(crate) build_date: Nullable<String>,
    pub(crate) profile: BuildProfile,
    pub(crate) features: BuildFeatures,
    pub(crate) exe_sha256: Nullable<String>,
    pub(crate) exe_sha256_state: ExeSha256State,
    pub(crate) exe_bytes: Nullable<u64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MachineRecord {
    pub(crate) machine_tag: Nullable<String>,
    pub(crate) os_build: Nullable<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LogRecord {
    pub(crate) first_log_file: Nullable<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SwitchEnvironment {
    #[serde(rename = "KOHBOR_LAB")]
    pub(crate) kohbor_lab: Nullable<String>,
    #[serde(rename = "KOHBOR_LAB_DEBUG_CLIPS")]
    pub(crate) kohbor_lab_debug_clips: Nullable<String>,
    #[serde(rename = "KOHBOR_LAB_UI_EVIDENCE")]
    pub(crate) kohbor_lab_ui_evidence: Nullable<String>,
    #[serde(rename = "KOHBOR_DEMO")]
    pub(crate) kohbor_demo: Nullable<String>,
    #[serde(rename = "KOHBOR_CAPTURE")]
    pub(crate) kohbor_capture: Nullable<String>,
    #[serde(rename = "KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE")]
    pub(crate) kohbor_hide_overlays_from_capture: Nullable<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SwitchesRecord {
    pub(crate) ui_evidence_enabled_by: UiEvidenceEnabledBy,
    pub(crate) env: SwitchEnvironment,
    pub(crate) minimap_recorder_enabled: Nullable<bool>,
    pub(crate) debug_clips_enabled: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConfigRecord {
    pub(crate) triggers: BTreeMap<String, bool>,
    pub(crate) total_cap_bytes: u64,
    pub(crate) run_cap_bytes: u64,
    pub(crate) run_auto_sets: u64,
    pub(crate) run_manual_sets: u64,
    pub(crate) min_spacing_ms: u64,
    pub(crate) skew_limit_ms: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PriorRunRecord {
    pub(crate) run_id: Nullable<RunId>,
    pub(crate) closed: Nullable<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RunRecord {
    pub(crate) schema: String,
    pub(crate) schema_version: u32,
    pub(crate) run_id: RunId,
    pub(crate) run_kind: String,
    pub(crate) started_at_utc: String,
    pub(crate) started_unix_ms: u64,
    pub(crate) build: BuildRecord,
    pub(crate) machine: MachineRecord,
    pub(crate) log: LogRecord,
    pub(crate) switches: SwitchesRecord,
    pub(crate) config: ConfigRecord,
    pub(crate) topology_at_start: Topology,
    pub(crate) prior_run: PriorRunRecord,
    pub(crate) redaction: String,
    pub(crate) privacy: String,
    pub(crate) evidence: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TriggerRecord {
    pub(crate) kind: TriggerKind,
    pub(crate) source: TriggerSource,
    pub(crate) fired_mono_ms: u64,
    pub(crate) detail: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PixelCheck {
    pub(crate) all_black: bool,
    pub(crate) single_colour: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ArtifactRecord {
    pub(crate) artifact_id: ArtifactId,
    pub(crate) role: ArtifactRole,
    pub(crate) file: String,
    pub(crate) format: String,
    pub(crate) byte_size: u64,
    pub(crate) sha256: String,
    pub(crate) pixel_width: u32,
    pub(crate) pixel_height: u32,
    pub(crate) method: ArtifactMethod,
    pub(crate) monitor_index: Nullable<u32>,
    pub(crate) monitor_rect: Nullable<Rect>,
    pub(crate) source_rect: Nullable<Rect>,
    pub(crate) scale_factor: Nullable<f64>,
    pub(crate) contains: Vec<ContainedRole>,
    pub(crate) captured_mono_ms: u64,
    pub(crate) t_rel_ms: i64,
    pub(crate) pixel_check: PixelCheck,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) main_thread_us: Option<Nullable<u64>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnavailableRecord {
    pub(crate) target: String,
    pub(crate) reason: UnavailableReason,
    pub(crate) detail: Nullable<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TimingRecord {
    pub(crate) t0_mono_ms: u64,
    pub(crate) monitor_skew_ms: Nullable<i64>,
    pub(crate) view_lag_ms: Nullable<i64>,
    pub(crate) skew_limit_ms: u64,
    pub(crate) skew_exceeded: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostGsiRecord {
    pub(crate) intake_state: Nullable<String>,
    pub(crate) last_admitted_age_ms: Nullable<u64>,
    pub(crate) ownership: GsiOwnership,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SteamStateRecord {
    pub(crate) steam_running: Nullable<bool>,
    pub(crate) dota_running: Nullable<bool>,
    pub(crate) launch_pending: Nullable<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostCaptureRecord {
    pub(crate) phase: Nullable<String>,
    pub(crate) paused: Nullable<bool>,
    pub(crate) phase_reason: Nullable<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostStateRecord {
    pub(crate) phase: Nullable<HostPhase>,
    pub(crate) phase_since: PhaseSince,
    pub(crate) phase_age_ms: Nullable<u64>,
    pub(crate) session_epoch: Nullable<u64>,
    pub(crate) draft_screen: Nullable<DraftScreen>,
    pub(crate) game_clock_s: Nullable<i64>,
    pub(crate) gsi: HostGsiRecord,
    pub(crate) steam: SteamStateRecord,
    pub(crate) capture: HostCaptureRecord,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PopoverStateRecord {
    pub(crate) open: bool,
    pub(crate) slot: Nullable<u32>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ViewportRecord {
    pub(crate) inner_width: u32,
    pub(crate) inner_height: u32,
    pub(crate) device_pixel_ratio: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RendererStateRecord {
    pub(crate) report_state: RendererReportState,
    pub(crate) source: String,
    pub(crate) report_seq: Nullable<u64>,
    pub(crate) report_age_ms: Nullable<u64>,
    pub(crate) page: Nullable<RendererPage>,
    pub(crate) field_kind: Nullable<FieldKind>,
    pub(crate) idle_headline: Nullable<IdleHeadline>,
    pub(crate) layout_mode: Nullable<LayoutMode>,
    pub(crate) arrangement: Nullable<Arrangement>,
    pub(crate) card_form: Nullable<CardForm>,
    pub(crate) card_sections: Nullable<Vec<CardSection>>,
    pub(crate) too_small: Nullable<bool>,
    pub(crate) second_monitor_setting: Nullable<SecondMonitorSetting>,
    pub(crate) pinned_side: Nullable<Side>,
    pub(crate) popover: Nullable<PopoverStateRecord>,
    pub(crate) measured_box: Nullable<Size>,
    pub(crate) viewport: Nullable<ViewportRecord>,
    pub(crate) phase_seen: Nullable<SeenPhase>,
    pub(crate) host_lost: Nullable<bool>,
    pub(crate) locale: Nullable<Locale>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgreementRecord {
    pub(crate) phase: Agreement,
    pub(crate) geometry: Agreement,
    pub(crate) detail: Nullable<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KohborWindowRecord {
    pub(crate) state: WindowState,
    pub(crate) outer_rect: Nullable<Rect>,
    pub(crate) inner_size: Nullable<Size>,
    pub(crate) scale_factor: Nullable<f64>,
    pub(crate) monitor_index: Nullable<u32>,
    pub(crate) foreground: Nullable<bool>,
    pub(crate) maximized: Nullable<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) spans_monitors: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DotaStateRecord {
    pub(crate) process_state: DotaProcessState,
    pub(crate) window_state: DotaWindowState,
    pub(crate) rect: Nullable<Rect>,
    pub(crate) monitor_index: Nullable<u32>,
    pub(crate) fullscreen_hint: FullscreenHint,
    pub(crate) foreground: Nullable<bool>,
    pub(crate) occluded: Nullable<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OverlayStateRecord {
    pub(crate) visible_to_capture: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StateRecord {
    pub(crate) host: HostStateRecord,
    pub(crate) renderer: RendererStateRecord,
    pub(crate) agreement: AgreementRecord,
    pub(crate) kohbor_window: KohborWindowRecord,
    pub(crate) dota: DotaStateRecord,
    pub(crate) overlays: OverlayStateRecord,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BudgetRecord {
    pub(crate) run_auto_sets: u64,
    pub(crate) run_manual_sets: u64,
    pub(crate) run_bytes: u64,
    pub(crate) total_bytes_after: u64,
    pub(crate) total_cap_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetRecord {
    pub(crate) schema: String,
    pub(crate) schema_version: u32,
    pub(crate) evidence_id: EvidenceId,
    pub(crate) run_id: RunId,
    pub(crate) seq: u32,
    pub(crate) folder: String,
    pub(crate) triggers: Vec<TriggerRecord>,
    pub(crate) captured_at_utc: String,
    pub(crate) captured_unix_ms: u64,
    pub(crate) mono_ms: u64,
    pub(crate) settle_ms: u64,
    pub(crate) topology: Topology,
    pub(crate) artifacts: Vec<ArtifactRecord>,
    pub(crate) unavailable: Vec<UnavailableRecord>,
    pub(crate) timing: TimingRecord,
    pub(crate) state: StateRecord,
    pub(crate) budget: BudgetRecord,
    pub(crate) redaction: String,
    pub(crate) privacy: String,
    pub(crate) evidence: String,
    pub(crate) evidence_role: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LedgerStopRecord {
    pub(crate) reason: LedgerStopReason,
    pub(crate) at_utc: String,
    pub(crate) run_id: RunId,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LedgerRunRecord {
    pub(crate) run_id: RunId,
    pub(crate) sets: u64,
    pub(crate) bytes: u64,
    pub(crate) closed: Nullable<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LedgerRecord {
    pub(crate) schema_version: u32,
    pub(crate) total_cap_bytes: u64,
    pub(crate) total_bytes: u64,
    pub(crate) counted_by: CountedBy,
    pub(crate) counted_at_utc: String,
    pub(crate) stopped: Nullable<LedgerStopRecord>,
    pub(crate) runs: Vec<LedgerRunRecord>,
}

/// All object variants are internally tagged and deny fields that their schema does not list.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub(crate) enum IndexLine {
    #[serde(rename = "run_started")]
    RunStarted {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        run_json_sha256: String,
    },
    #[serde(rename = "set_saved")]
    SetSaved {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        evidence_id: Box<EvidenceId>,
        seq: u64,
        folder: String,
        set_sha256: String,
        trigger: String,
        topology_class: String,
        host_phase: Nullable<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        idle_headline: Option<Nullable<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layout: Option<Nullable<String>>,
        artifacts: u64,
        unavailable: u64,
        bytes: u64,
        skipped_since_last: BTreeMap<String, u64>,
    },
    #[serde(rename = "set_failed")]
    SetFailed {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        seq: u64,
        code: String,
    },
    #[serde(rename = "capture_paused")]
    CapturePaused {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        by: IndexPauseBy,
    },
    #[serde(rename = "capture_resumed")]
    CaptureResumed {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        by: IndexPauseBy,
    },
    #[serde(rename = "topology_changed")]
    TopologyChanged {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        topology_seq: u64,
        class: String,
    },
    #[serde(rename = "flap_suppressed")]
    FlapSuppressed {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        pair: String,
        count: u64,
        suppress_ms: u64,
    },
    #[serde(rename = "run_budget_reached")]
    RunBudgetReached {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        which: RunBudgetWhich,
    },
    #[serde(rename = "cap_reached")]
    CapReached {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        total_bytes: u64,
        cap_bytes: u64,
    },
    #[serde(rename = "partial_removed")]
    PartialRemoved {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        of_run_id: RunId,
        folder: String,
    },
    #[serde(rename = "run_closed")]
    RunClosed {
        v: u32,
        n: u64,
        run_id: RunId,
        at_utc: String,
        mono_ms: u64,
        prev_sha256: String,
        sets: u64,
        bytes: u64,
        skipped_total: BTreeMap<String, u64>,
    },
}

impl IndexLine {
    pub(crate) fn n(&self) -> u64 {
        match self {
            Self::RunStarted { n, .. }
            | Self::SetSaved { n, .. }
            | Self::SetFailed { n, .. }
            | Self::CapturePaused { n, .. }
            | Self::CaptureResumed { n, .. }
            | Self::TopologyChanged { n, .. }
            | Self::FlapSuppressed { n, .. }
            | Self::RunBudgetReached { n, .. }
            | Self::CapReached { n, .. }
            | Self::PartialRemoved { n, .. }
            | Self::RunClosed { n, .. } => *n,
        }
    }

    pub(crate) fn prev_sha256(&self) -> &str {
        match self {
            Self::RunStarted { prev_sha256, .. }
            | Self::SetSaved { prev_sha256, .. }
            | Self::SetFailed { prev_sha256, .. }
            | Self::CapturePaused { prev_sha256, .. }
            | Self::CaptureResumed { prev_sha256, .. }
            | Self::TopologyChanged { prev_sha256, .. }
            | Self::FlapSuppressed { prev_sha256, .. }
            | Self::RunBudgetReached { prev_sha256, .. }
            | Self::CapReached { prev_sha256, .. }
            | Self::PartialRemoved { prev_sha256, .. }
            | Self::RunClosed { prev_sha256, .. } => prev_sha256,
        }
    }

    pub(crate) fn run_id(&self) -> &RunId {
        match self {
            Self::RunStarted { run_id, .. }
            | Self::SetSaved { run_id, .. }
            | Self::SetFailed { run_id, .. }
            | Self::CapturePaused { run_id, .. }
            | Self::CaptureResumed { run_id, .. }
            | Self::TopologyChanged { run_id, .. }
            | Self::FlapSuppressed { run_id, .. }
            | Self::RunBudgetReached { run_id, .. }
            | Self::CapReached { run_id, .. }
            | Self::PartialRemoved { run_id, .. }
            | Self::RunClosed { run_id, .. } => run_id,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        let valid_common = |v, n, at_utc: &str, prev_sha256: &str| {
            if v != 1 || n == 0 || !valid_sha256(prev_sha256) {
                return Err(ModelError::new("invalid index common fields"));
            }
            validate_utc(at_utc)
        };
        match self {
            Self::RunStarted {
                v,
                n,
                at_utc,
                prev_sha256,
                run_json_sha256,
                ..
            } => {
                valid_common(*v, *n, at_utc, prev_sha256)?;
                if !valid_sha256(run_json_sha256) || run_json_sha256 != prev_sha256 {
                    return Err(ModelError::new("run_started hash must bind run.json"));
                }
            }
            Self::SetSaved {
                v,
                n,
                at_utc,
                prev_sha256,
                evidence_id,
                seq,
                folder,
                set_sha256,
                host_phase,
                idle_headline,
                layout,
                ..
            } => {
                valid_common(*v, *n, at_utc, prev_sha256)?;
                if *seq == 0
                    || evidence_id.run_id() != self.run_id()
                    || u64::from(evidence_id.seq()) != *seq
                    || !is_safe_path_segment(folder)
                    || !valid_sha256(set_sha256)
                    || host_phase.0.as_ref().is_some_and(|value| value.is_empty())
                    || idle_headline
                        .as_ref()
                        .and_then(|value| value.0.as_ref())
                        .is_some_and(String::is_empty)
                    || layout
                        .as_ref()
                        .and_then(|value| value.0.as_ref())
                        .is_some_and(String::is_empty)
                {
                    return Err(ModelError::new("invalid set_saved fields"));
                }
            }
            Self::SetFailed {
                v,
                n,
                at_utc,
                prev_sha256,
                seq,
                code,
                ..
            } => {
                valid_common(*v, *n, at_utc, prev_sha256)?;
                if *seq == 0 || code.is_empty() {
                    return Err(ModelError::new("invalid set_failed fields"));
                }
            }
            Self::CapturePaused {
                v,
                n,
                at_utc,
                prev_sha256,
                ..
            }
            | Self::CaptureResumed {
                v,
                n,
                at_utc,
                prev_sha256,
                ..
            }
            | Self::TopologyChanged {
                v,
                n,
                at_utc,
                prev_sha256,
                ..
            }
            | Self::FlapSuppressed {
                v,
                n,
                at_utc,
                prev_sha256,
                ..
            }
            | Self::RunBudgetReached {
                v,
                n,
                at_utc,
                prev_sha256,
                ..
            }
            | Self::CapReached {
                v,
                n,
                at_utc,
                prev_sha256,
                ..
            }
            | Self::RunClosed {
                v,
                n,
                at_utc,
                prev_sha256,
                ..
            } => {
                valid_common(*v, *n, at_utc, prev_sha256)?;
            }
            Self::PartialRemoved {
                v,
                n,
                at_utc,
                prev_sha256,
                folder,
                ..
            } => {
                valid_common(*v, *n, at_utc, prev_sha256)?;
                if !is_safe_path_segment(folder) {
                    return Err(ModelError::new(
                        "partial_removed folder must be a safe path segment",
                    ));
                }
            }
        }
        if matches!(self, Self::FlapSuppressed { count: 0, .. }) {
            return Err(ModelError::new("flap_suppressed count must be positive"));
        }
        Ok(())
    }
}

impl RunRecord {
    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        if self.schema != "kohbor-lab-ui-evidence-run/1"
            || self.schema_version != 1
            || self.run_kind != "app_launch"
            || self.redaction != REDACTION_TEXT
            || self.evidence != EVIDENCE_TEXT
            || !self.build.features.lab
        {
            return Err(ModelError::new("invalid run fixed fields"));
        }
        validate_utc(&self.started_at_utc)?;
        match (&self.build.exe_sha256_state, self.build.exe_sha256.as_ref()) {
            (ExeSha256State::Hashed, Some(hash)) if valid_sha256(hash) => {}
            (ExeSha256State::Unreadable, None) => {}
            _ => return Err(ModelError::new("exe_sha256 and its state disagree")),
        }
        let build_sha = self.build.git_sha_short.as_ref();
        if build_sha.is_some_and(|sha| !valid_short_sha(sha))
            || self.run_id.build_sha_short() != build_sha.map(String::as_str)
        {
            return Err(ModelError::new("run id and build short SHA disagree"));
        }
        match (build_sha, self.build.git_dirty.as_ref()) {
            (Some(_), Some(dirty)) if self.run_id.is_dirty() == *dirty => {}
            (None, None) if !self.run_id.is_dirty() => {}
            (None, Some(_)) => {
                return Err(ModelError::new(
                    "unknown build SHA requires a null dirty flag",
                ));
            }
            _ => return Err(ModelError::new("run id and dirty flag disagree")),
        }
        if let Some(machine_tag) = self.machine.machine_tag.as_ref() {
            if machine_tag.len() != 8 || !machine_tag.bytes().all(is_lower_hex) {
                return Err(ModelError::new("invalid machine tag"));
            }
        }
        if self.log.first_log_file.as_ref().is_some_and(|value| {
            value.contains('/') || value.contains('\\') || value == "." || value == ".."
        }) {
            return Err(ModelError::new("log field must be a file name, not a path"));
        }
        self.topology_at_start.validate()?;
        Ok(())
    }
}

impl Topology {
    fn validate(&self) -> Result<(), ModelError> {
        if self.topology_seq == 0 {
            return Err(ModelError::new("topology sequence must be positive"));
        }
        if let Some(count) = self.monitor_count.as_ref() {
            if usize::try_from(*count).ok() != Some(self.monitors.len()) {
                return Err(ModelError::new("monitor_count must match the monitor list"));
            }
        }
        for monitor in &self.monitors {
            if monitor.rect.width == 0
                || monitor.rect.height == 0
                || monitor
                    .roles
                    .iter()
                    .enumerate()
                    .any(|(index, role)| monitor.roles[..index].contains(role))
                || monitor
                    .scale_factor
                    .as_ref()
                    .is_some_and(|scale| !scale.is_finite() || *scale <= 0.0)
            {
                return Err(ModelError::new("invalid monitor geometry"));
            }
        }
        Ok(())
    }
}

impl SetRecord {
    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        if self.schema != "kohbor-lab-ui-evidence-set/1"
            || self.schema_version != 1
            || self.evidence != EVIDENCE_TEXT
            || self.evidence_role != EVIDENCE_ROLE_TEXT
            || self.redaction != REDACTION_TEXT
        {
            return Err(ModelError::new("invalid set fixed fields"));
        }
        if &self.run_id != self.evidence_id.run_id() || self.seq != self.evidence_id.seq() {
            return Err(ModelError::new("set ids do not agree"));
        }
        if !is_safe_path_segment(&self.folder) {
            return Err(ModelError::new("set folder must be a safe path segment"));
        }
        if self.triggers.is_empty() {
            return Err(ModelError::new("set must contain at least one trigger"));
        }
        let mut previous_trigger_ms = None;
        for trigger in &self.triggers {
            if trigger.kind == TriggerKind::Interval || trigger.source != trigger.kind.source() {
                return Err(ModelError::new(
                    "set contains a disabled or mismatched trigger",
                ));
            }
            if previous_trigger_ms.is_some_and(|previous| trigger.fired_mono_ms < previous) {
                return Err(ModelError::new("triggers must remain in firing order"));
            }
            previous_trigger_ms = Some(trigger.fired_mono_ms);
        }
        self.topology.validate()?;
        let mut roles = Vec::new();
        for artifact in &self.artifacts {
            if artifact.artifact_id.evidence_id() != &self.evidence_id
                || artifact.artifact_id.role() != artifact.role.slug()
                || !is_safe_path_segment(&artifact.file)
                || !valid_sha256(&artifact.sha256)
                || artifact.format != "png"
                || artifact.byte_size == 0
                || artifact.pixel_width == 0
                || artifact.pixel_height == 0
                || artifact.pixel_check.all_black
                || artifact.pixel_check.single_colour
                || artifact
                    .monitor_rect
                    .as_ref()
                    .is_some_and(|rect| rect.width == 0 || rect.height == 0)
                || artifact
                    .source_rect
                    .as_ref()
                    .is_some_and(|rect| rect.width == 0 || rect.height == 0)
                || artifact
                    .scale_factor
                    .as_ref()
                    .is_some_and(|scale| !scale.is_finite() || *scale <= 0.0)
            {
                return Err(ModelError::new("invalid artifact record"));
            }
            if roles.contains(&artifact.role) {
                return Err(ModelError::new("artifact role is repeated"));
            }
            roles.push(artifact.role);
        }
        let mut unavailable_roles = Vec::new();
        for unavailable in &self.unavailable {
            if let Some(role) = role_from_target(&unavailable.target) {
                if unavailable_roles.contains(&role) {
                    return Err(ModelError::new("unavailable artifact role is repeated"));
                }
                unavailable_roles.push(role);
                if roles.contains(&role) {
                    return Err(ModelError::new(
                        "artifact role cannot be saved and unavailable",
                    ));
                }
            }
        }
        let expected = expected_roles(self.topology.class);
        for role in expected {
            if !roles.contains(role) && !unavailable_roles.contains(role) {
                return Err(ModelError::new(
                    "expected artifact role is neither saved nor unavailable",
                ));
            }
        }
        if self.topology.class != TopologyClass::Unknown {
            for role in roles.iter().chain(unavailable_roles.iter()) {
                if !expected.contains(role) {
                    return Err(ModelError::new(
                        "artifact role is not valid for this topology",
                    ));
                }
            }
        }
        let renderer = &self.state.renderer;
        if renderer.source != "renderer_reported" {
            return Err(ModelError::new(
                "renderer source must remain explicitly reported",
            ));
        }
        let renderer_has_report_fields = [
            renderer.report_seq.as_ref().is_some(),
            renderer.report_age_ms.as_ref().is_some(),
            renderer.page.as_ref().is_some(),
            renderer.field_kind.as_ref().is_some(),
            renderer.idle_headline.as_ref().is_some(),
            renderer.layout_mode.as_ref().is_some(),
            renderer.arrangement.as_ref().is_some(),
            renderer.card_form.as_ref().is_some(),
            renderer.card_sections.as_ref().is_some(),
            renderer.too_small.as_ref().is_some(),
            renderer.second_monitor_setting.as_ref().is_some(),
            renderer.pinned_side.as_ref().is_some(),
            renderer.popover.as_ref().is_some(),
            renderer.measured_box.as_ref().is_some(),
            renderer.viewport.as_ref().is_some(),
            renderer.phase_seen.as_ref().is_some(),
            renderer.host_lost.as_ref().is_some(),
            renderer.locale.as_ref().is_some(),
        ]
        .into_iter()
        .any(|has_value| has_value);
        match renderer.report_state {
            RendererReportState::Never if renderer_has_report_fields => {
                return Err(ModelError::new(
                    "never renderer report must have null report fields",
                ));
            }
            RendererReportState::Fresh | RendererReportState::Stale
                if renderer.report_seq.as_ref().is_none()
                    || renderer.report_age_ms.as_ref().is_none()
                    || renderer.page.as_ref().is_none() =>
            {
                return Err(ModelError::new(
                    "reported renderer state requires sequence, age, and page",
                ));
            }
            _ => {}
        }
        if self.topology.class == TopologyClass::Neither && !self.artifacts.is_empty() {
            return Err(ModelError::new(
                "neither topology cannot have image artifacts",
            ));
        }
        validate_utc(&self.captured_at_utc)?;
        if self.budget.total_cap_bytes == 0
            || self.budget.total_bytes_after > self.budget.total_cap_bytes
        {
            return Err(ModelError::new("invalid budget snapshot"));
        }
        Ok(())
    }
}

impl ArtifactRole {
    pub(crate) fn slug(self) -> RoleSlug {
        match self {
            Self::DotaMonitor => RoleSlug::DotaMonitor,
            Self::KohborMonitor => RoleSlug::KohborMonitor,
            Self::SharedMonitor => RoleSlug::SharedMonitor,
            Self::KohborView => RoleSlug::KohborView,
        }
    }
}

impl TriggerKind {
    fn source(self) -> TriggerSource {
        match self {
            Self::PhaseChanged
            | Self::DraftScreenChanged
            | Self::WindowSettled
            | Self::TopologyChanged
            | Self::StateDisagreement
            | Self::RendererSilent => TriggerSource::Host,
            Self::IdleHeadlineChanged | Self::LiveLayoutChanged | Self::PopoverOpened => {
                TriggerSource::Renderer
            }
            Self::Manual => TriggerSource::Manual,
            Self::Interval => TriggerSource::Timer,
        }
    }
}

fn expected_roles(class: TopologyClass) -> &'static [ArtifactRole] {
    use ArtifactRole::{DotaMonitor, KohborMonitor, KohborView, SharedMonitor};
    match class {
        TopologyClass::TwoMonitorSplit => &[DotaMonitor, KohborMonitor, KohborView],
        TopologyClass::SingleMonitorShared | TopologyClass::MultiMonitorSame => {
            &[SharedMonitor, KohborView]
        }
        TopologyClass::KohborOnly => &[DotaMonitor, KohborMonitor, KohborView],
        TopologyClass::DotaOnly => &[DotaMonitor, KohborMonitor, KohborView],
        TopologyClass::Neither => &[DotaMonitor, KohborMonitor, SharedMonitor, KohborView],
        TopologyClass::Unknown => &[],
    }
}

fn role_from_target(target: &str) -> Option<ArtifactRole> {
    match target {
        "dota_monitor" => Some(ArtifactRole::DotaMonitor),
        "kohbor_monitor" => Some(ArtifactRole::KohborMonitor),
        "shared_monitor" => Some(ArtifactRole::SharedMonitor),
        "kohbor_view" => Some(ArtifactRole::KohborView),
        _ => None,
    }
}

fn valid_short_sha(value: &str) -> bool {
    value.len() == 9 && value.bytes().all(is_lower_hex)
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(is_lower_hex)
}

fn is_safe_path_segment(value: &str) -> bool {
    if value.is_empty()
        || value == "."
        || value.contains("..")
        || value.ends_with('.')
        || value.ends_with(' ')
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
    {
        return false;
    }

    let stem = value
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let stem_bytes = stem.as_bytes();
    let numbered_device = stem_bytes.len() == 4
        && (&stem_bytes[..3] == b"com" || &stem_bytes[..3] == b"lpt")
        && (b'1'..=b'9').contains(&stem_bytes[3]);
    !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul") && !numbered_device
}

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

fn validate_utc(value: &str) -> Result<(), ModelError> {
    let bytes = value.as_bytes();
    let invalid = || ModelError::new("invalid UTC date-time");
    if bytes.len() < 20
        || !value.is_ascii()
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return Err(invalid());
    }
    let number = |start: usize, end: usize| -> Option<u32> {
        bytes[start..end].iter().try_fold(0_u32, |value, byte| {
            byte.is_ascii_digit().then(|| {
                value
                    .saturating_mul(10)
                    .saturating_add(u32::from(*byte - b'0'))
            })
        })
    };
    let Some(year) = number(0, 4) else {
        return Err(invalid());
    };
    let Some(month) = number(5, 7) else {
        return Err(invalid());
    };
    let Some(day) = number(8, 10) else {
        return Err(invalid());
    };
    let Some(hour) = number(11, 13) else {
        return Err(invalid());
    };
    let Some(minute) = number(14, 16) else {
        return Err(invalid());
    };
    let Some(second) = number(17, 19) else {
        return Err(invalid());
    };
    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap_year => 29,
        2 => 28,
        _ => return Err(invalid()),
    };
    if day == 0 || day > days_in_month || hour > 23 || minute > 59 || second > 60 {
        return Err(invalid());
    }

    let mut index = 19;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let fraction_start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == fraction_start {
            return Err(invalid());
        }
    }
    match bytes.get(index) {
        Some(&b'Z') if index + 1 == bytes.len() => Ok(()),
        Some(&b'+') | Some(&b'-')
            if index + 6 == bytes.len()
                && bytes[index + 3] == b':'
                && bytes[index + 1..index + 3].iter().all(u8::is_ascii_digit)
                && bytes[index + 4..index + 6].iter().all(u8::is_ascii_digit)
                && number(index + 1, index + 3).is_some_and(|hour| hour <= 23)
                && number(index + 4, index + 6).is_some_and(|minute| minute <= 59) =>
        {
            Ok(())
        }
        _ => Err(invalid()),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ModelError(String);

impl ModelError {
    fn new(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ModelError {}

impl From<IdError> for ModelError {
    fn from(error: IdError) -> Self {
        Self(error.to_string())
    }
}

/// Deserialize a top-level JSON record while retaining the inferred schema type at call sites.
pub(crate) fn deserialize_record<T: DeserializeOwned>(
    value: Value,
) -> Result<T, serde_json::Error> {
    serde_json::from_value(value)
}
