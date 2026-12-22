//! Pure host-observed trigger state machines for LAB-003.

use super::budget::TriggerRequest;
use super::model::{
    Agreement, HostPhase, Rect, RendererStateRecord, Size, TopologyClass, TriggerKind,
    TriggerRecord, TriggerSource,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const WINDOW_SETTLE_MS: u64 = 800;
const DISAGREEMENT_MS: u64 = 2_000;
const RENDERER_SILENT_MS: u64 = 10_000;

/// Facts from one observer read. Missing values remain unknown and are never replaced with a
/// default measurement.
#[derive(Clone, Debug, Default)]
pub(crate) struct WatcherFacts {
    pub(crate) control_outer: Option<Rect>,
    pub(crate) control_inner_size: Option<Size>,
    pub(crate) control_monitor_index: Option<u32>,
    pub(crate) control_visible: Option<bool>,
    pub(crate) topology_class: Option<String>,
    pub(crate) topology_signature: Option<String>,
    pub(crate) host_phase: Option<HostPhase>,
    pub(crate) renderer: Option<(u64, RendererStateRecord)>,
    pub(crate) renderer_report_ever: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Watchers {
    started_at_ms: u64,
    window: WindowWatcher,
    topology: TopologyWatcher,
    disagreement: DisagreementWatcher,
    renderer_silent: RendererSilentWatcher,
}

impl Watchers {
    pub(crate) fn new(started_at_ms: u64) -> Self {
        Self {
            started_at_ms,
            ..Self::default()
        }
    }

    /// Advance all watchers at the injected monotonic time. Disabled watchers still consume
    /// observations and settle their baselines so a later enable cannot replay an old change.
    pub(crate) fn tick(
        &mut self,
        now_ms: u64,
        facts: &WatcherFacts,
        enabled_kinds: &BTreeSet<TriggerKind>,
    ) -> Vec<TriggerRequest> {
        let mut requests = Vec::new();
        self.window.tick(
            now_ms,
            facts,
            enabled_kinds.contains(&TriggerKind::WindowSettled),
            &mut requests,
        );
        self.topology.tick(
            now_ms,
            facts,
            enabled_kinds.contains(&TriggerKind::TopologyChanged),
            &mut requests,
        );
        self.disagreement.tick(
            now_ms,
            facts,
            enabled_kinds.contains(&TriggerKind::StateDisagreement),
            &mut requests,
        );
        self.renderer_silent.tick(
            now_ms,
            self.started_at_ms,
            facts,
            enabled_kinds.contains(&TriggerKind::RendererSilent),
            &mut requests,
        );
        requests
    }
}

#[derive(Clone, Debug, Default)]
struct WindowWatcher {
    last_observed: Option<(Rect, u32)>,
    last_settled: Option<(Size, u32)>,
    pending: Option<(Rect, u32, u64)>,
}

impl WindowWatcher {
    fn tick(
        &mut self,
        now_ms: u64,
        facts: &WatcherFacts,
        enabled: bool,
        requests: &mut Vec<TriggerRequest>,
    ) {
        let (Some(true), Some(rect), Some(monitor_index)) = (
            facts.control_visible,
            facts.control_outer.as_ref(),
            facts.control_monitor_index,
        ) else {
            self.last_observed = None;
            self.pending = None;
            return;
        };

        if !enabled {
            self.last_observed = Some((rect.clone(), monitor_index));
            self.last_settled = Some((
                Size {
                    width: rect.width,
                    height: rect.height,
                },
                monitor_index,
            ));
            self.pending = None;
            return;
        }

        if self.last_settled.is_none() {
            self.last_observed = Some((rect.clone(), monitor_index));
            self.last_settled = Some((
                Size {
                    width: rect.width,
                    height: rect.height,
                },
                monitor_index,
            ));
            self.pending = None;
            return;
        }

        let matches_pending =
            self.pending
                .as_ref()
                .is_some_and(|(candidate, candidate_monitor, _)| {
                    candidate == rect && *candidate_monitor == monitor_index
                });
        if !matches_pending {
            let changed_from_last =
                self.last_observed
                    .as_ref()
                    .is_none_or(|(previous, previous_monitor)| {
                        previous != rect || *previous_monitor != monitor_index
                    });
            self.last_observed = Some((rect.clone(), monitor_index));
            self.pending = changed_from_last.then(|| (rect.clone(), monitor_index, now_ms));
            return;
        }

        let Some((_, _, pending_since)) = self.pending.as_ref() else {
            return;
        };
        if now_ms.saturating_sub(*pending_since) < WINDOW_SETTLE_MS {
            return;
        }

        let settled_size = Size {
            width: rect.width,
            height: rect.height,
        };
        let (previous_size, previous_monitor) = self
            .last_settled
            .as_ref()
            .expect("window baseline is initialized before a pending change");
        let significant = settled_size.width.abs_diff(previous_size.width) >= 16
            || settled_size.height.abs_diff(previous_size.height) >= 16
            || monitor_index != *previous_monitor;
        if significant {
            requests.push(request(
                TriggerKind::WindowSettled,
                now_ms,
                BTreeMap::from([
                    ("x".to_owned(), json!(rect.x)),
                    ("y".to_owned(), json!(rect.y)),
                    ("width".to_owned(), json!(rect.width)),
                    ("height".to_owned(), json!(rect.height)),
                    ("monitor_index".to_owned(), json!(monitor_index)),
                ]),
                Some(format!(
                    "window:{}:{}:{}",
                    settled_size.width, settled_size.height, monitor_index
                )),
            ));
        }
        if significant {
            self.last_settled = Some((settled_size, monitor_index));
        }
        self.pending = None;
    }
}

#[derive(Clone, Debug, Default)]
struct TopologyWatcher {
    last_known: Option<(String, String)>,
}

impl TopologyWatcher {
    fn tick(
        &mut self,
        now_ms: u64,
        facts: &WatcherFacts,
        enabled: bool,
        requests: &mut Vec<TriggerRequest>,
    ) {
        let (Some(class), Some(signature)) = (
            facts.topology_class.as_ref(),
            facts.topology_signature.as_ref(),
        ) else {
            return;
        };
        let Some(class_value) = topology_class(class) else {
            return;
        };
        if class_value == TopologyClass::Unknown {
            return;
        }
        let class = class_value.as_str();
        let current = (signature.clone(), class.to_owned());
        let Some((previous_signature, previous_class)) = self.last_known.replace(current) else {
            return;
        };
        if previous_signature.as_str() == signature.as_str() || !enabled {
            return;
        }
        let next_key = signature_hash(signature);
        requests.push(request(
            TriggerKind::TopologyChanged,
            now_ms,
            BTreeMap::from([
                ("from".to_owned(), Value::String(previous_class.clone())),
                ("to".to_owned(), Value::String(class.to_owned())),
            ]),
            Some(format!("topology:{next_key:016x}")),
        ));
    }
}

fn topology_class(value: &str) -> Option<TopologyClass> {
    Some(match value {
        "two_monitor_split" => TopologyClass::TwoMonitorSplit,
        "single_monitor_shared" => TopologyClass::SingleMonitorShared,
        "multi_monitor_same" => TopologyClass::MultiMonitorSame,
        "kohbor_only" => TopologyClass::KohborOnly,
        "dota_only" => TopologyClass::DotaOnly,
        "neither" => TopologyClass::Neither,
        "unknown" => TopologyClass::Unknown,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DisagreementField {
    Phase,
    Geometry,
}

impl DisagreementField {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Phase => "phase",
            Self::Geometry => "geometry",
        }
    }
}

#[derive(Clone, Debug, Default)]
struct DisagreementWatcher {
    pending: Option<(DisagreementField, u64)>,
    fired: bool,
}

impl DisagreementWatcher {
    fn tick(
        &mut self,
        now_ms: u64,
        facts: &WatcherFacts,
        enabled: bool,
        requests: &mut Vec<TriggerRequest>,
    ) {
        if !enabled {
            self.pending = None;
            self.fired = false;
            return;
        }
        let Some((field, host, renderer)) = disagreement(facts) else {
            self.pending = None;
            self.fired = false;
            return;
        };
        if self.pending.as_ref().map(|(pending, _)| *pending) != Some(field) {
            self.pending = Some((field, now_ms));
            self.fired = false;
            return;
        }
        let Some((_, since_ms)) = self.pending else {
            return;
        };
        if !self.fired && now_ms.saturating_sub(since_ms) > DISAGREEMENT_MS {
            self.fired = true;
            if enabled {
                let mut detail = BTreeMap::from([(
                    "field".to_owned(),
                    Value::String(field.as_str().to_owned()),
                )]);
                if let (Some(host), Some(renderer)) = (host, renderer) {
                    detail.insert("host".to_owned(), Value::String(host));
                    detail.insert("renderer".to_owned(), Value::String(renderer));
                }
                requests.push(request(
                    TriggerKind::StateDisagreement,
                    now_ms,
                    detail,
                    Some(format!("disagreement:{}", field.as_str())),
                ));
            }
        }
    }
}

fn disagreement(
    facts: &WatcherFacts,
) -> Option<(DisagreementField, Option<String>, Option<String>)> {
    let (age_ms, renderer) = facts.renderer.as_ref()?;
    let report = super::service::RendererReport {
        age_ms: Some(*age_ms),
        record: Some(renderer.clone()),
    };
    let host = super::service::HostFacts {
        phase: facts.host_phase,
        phase_age_ms: None,
        session_epoch: None,
        draft_screen: None,
        gsi: None,
        steam: None,
        capture: None,
        game_clock_s: None,
        control: facts
            .control_inner_size
            .as_ref()
            .map(|inner_size| super::service::ControlFacts {
                inner_size: Some(inner_size.clone()),
                ..super::service::ControlFacts::default()
            }),
        dota: None,
        overlays_visible_to_capture: false,
        player_names_displayed: None,
    };
    let (phase, geometry) = super::service::state_agreements(&host, &report);
    if phase == Agreement::Disagree {
        let host_phase = facts.host_phase?.as_str().to_owned();
        let renderer_phase = renderer.phase_seen.as_ref().copied()?.as_str().to_owned();
        Some((
            DisagreementField::Phase,
            Some(host_phase),
            Some(renderer_phase),
        ))
    } else if geometry == Agreement::Disagree {
        Some((DisagreementField::Geometry, None, None))
    } else {
        None
    }
}

#[derive(Clone, Debug, Default)]
struct RendererSilentWatcher {
    visible_since_ms: Option<u64>,
    enabled_since_ms: Option<u64>,
    last_report_seq: Option<u64>,
    report_at_ms: Option<u64>,
    pending_since_ms: Option<u64>,
    fired: bool,
}

impl RendererSilentWatcher {
    fn tick(
        &mut self,
        now_ms: u64,
        started_at_ms: u64,
        facts: &WatcherFacts,
        enabled: bool,
        requests: &mut Vec<TriggerRequest>,
    ) {
        let visible = match facts.control_visible {
            Some(true) => {
                self.visible_since_ms.get_or_insert(now_ms);
                true
            }
            Some(false) => {
                self.visible_since_ms = None;
                false
            }
            None => {
                self.visible_since_ms = None;
                false
            }
        };

        let report_known = if facts.renderer_report_ever {
            match facts.renderer.as_ref().and_then(|(age_ms, record)| {
                record
                    .report_seq
                    .as_ref()
                    .copied()
                    .map(|sequence| (*age_ms, sequence))
            }) {
                Some((age_ms, sequence)) => {
                    if self.last_report_seq != Some(sequence) {
                        self.last_report_seq = Some(sequence);
                        self.fired = false;
                    }
                    self.report_at_ms = Some(now_ms.saturating_sub(age_ms));
                    true
                }
                None => false,
            }
        } else if facts.renderer.is_none() {
            self.last_report_seq = None;
            self.report_at_ms = None;
            true
        } else {
            false
        };

        if !enabled {
            self.pending_since_ms = None;
            self.enabled_since_ms = None;
            self.fired = false;
            return;
        }
        if !visible || !report_known {
            self.pending_since_ms = None;
            self.enabled_since_ms = None;
            return;
        }

        let enabled_since_ms = *self.enabled_since_ms.get_or_insert(now_ms);
        let visible_since_ms = self.visible_since_ms.unwrap_or(now_ms);
        let since_ms = self
            .report_at_ms
            .unwrap_or(started_at_ms)
            .max(started_at_ms)
            .max(visible_since_ms)
            .max(enabled_since_ms);
        self.pending_since_ms = Some(since_ms);
        if !self.fired && now_ms.saturating_sub(since_ms) >= RENDERER_SILENT_MS {
            self.fired = true;
            if enabled {
                let report_base = self.report_at_ms.unwrap_or(started_at_ms);
                let seconds = now_ms.saturating_sub(report_base) / 1_000;
                requests.push(request(
                    TriggerKind::RendererSilent,
                    now_ms,
                    BTreeMap::from([("seconds".to_owned(), json!(seconds))]),
                    None,
                ));
            }
        }
    }
}

fn request(
    kind: TriggerKind,
    fired_mono_ms: u64,
    detail: BTreeMap<String, Value>,
    dedupe_key: Option<String>,
) -> TriggerRequest {
    TriggerRequest {
        trigger: TriggerRecord {
            kind,
            source: TriggerSource::Host,
            fired_mono_ms,
            detail,
        },
        dedupe_key,
        transition: None,
        worst_case_bytes: 8 * 1024 * 1024,
    }
}

fn signature_hash(value: &str) -> u64 {
    value.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::{WatcherFacts, Watchers};
    use crate::lab::ui_evidence::model::{
        HostPhase, Nullable, RendererReportState, RendererStateRecord, SeenPhase, Size,
        TopologyClass, TriggerKind, ViewportRecord,
    };
    use std::collections::BTreeSet;

    fn enabled(kinds: &[TriggerKind]) -> BTreeSet<TriggerKind> {
        kinds.iter().copied().collect()
    }

    fn window(width: u32, height: u32, monitor: u32) -> WatcherFacts {
        WatcherFacts {
            control_outer: Some(crate::lab::ui_evidence::model::Rect {
                x: -40,
                y: 12,
                width,
                height,
            }),
            control_inner_size: Some(Size { width, height }),
            control_monitor_index: Some(monitor),
            control_visible: Some(true),
            ..WatcherFacts::default()
        }
    }

    fn renderer(
        seq: u64,
        phase: Option<SeenPhase>,
        viewport: Option<ViewportRecord>,
    ) -> RendererStateRecord {
        RendererStateRecord {
            report_state: RendererReportState::Fresh,
            source: "renderer_reported".to_owned(),
            report_seq: Nullable::some(seq),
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
            viewport: Nullable(viewport),
            phase_seen: Nullable(phase),
            host_lost: Nullable::none(),
            locale: Nullable::none(),
        }
    }

    fn phase_disagreement(seq: u64, age_ms: u64) -> WatcherFacts {
        WatcherFacts {
            host_phase: Some(HostPhase::Live),
            renderer: Some((age_ms, renderer(seq, Some(SeenPhase::Draft), None))),
            renderer_report_ever: true,
            ..WatcherFacts::default()
        }
    }

    #[test]
    fn window_settled_requires_eight_hundred_quiet_ms_and_sixteen_pixels_then_fires_once() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::WindowSettled]);
        assert!(watcher.tick(0, &window(800, 600, 0), &enabled).is_empty());
        assert!(watcher.tick(1, &window(815, 600, 0), &enabled).is_empty());
        assert!(watcher.tick(800, &window(815, 600, 0), &enabled).is_empty());
        assert!(watcher.tick(801, &window(815, 600, 0), &enabled).is_empty());
        assert!(watcher.tick(802, &window(816, 600, 0), &enabled).is_empty());
        assert!(watcher
            .tick(1_601, &window(816, 600, 0), &enabled)
            .is_empty());
        let fired = watcher.tick(1_602, &window(816, 600, 0), &enabled);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].trigger.kind, TriggerKind::WindowSettled);
        assert_eq!(fired[0].trigger.detail["x"], -40);
        assert_eq!(fired[0].trigger.detail["width"], 816);
        assert_eq!(fired[0].trigger.detail["monitor_index"], 0);
        assert!(watcher
            .tick(2_000, &window(816, 600, 0), &enabled)
            .is_empty());
        assert!(watcher
            .tick(2_001, &window(832, 600, 0), &enabled)
            .is_empty());
        assert!(watcher
            .tick(2_800, &window(832, 600, 0), &enabled)
            .is_empty());
        assert_eq!(watcher.tick(2_801, &window(832, 600, 0), &enabled).len(), 1);
    }

    #[test]
    fn window_unknown_visibility_resets_the_pending_quiet_interval() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::WindowSettled]);
        watcher.tick(0, &window(800, 600, 0), &enabled);
        watcher.tick(1, &window(816, 600, 0), &enabled);
        let unknown = WatcherFacts {
            control_visible: None,
            ..window(816, 600, 0)
        };
        assert!(watcher.tick(800, &unknown, &enabled).is_empty());
        assert!(watcher.tick(801, &window(816, 600, 0), &enabled).is_empty());
        assert!(watcher
            .tick(1_600, &window(816, 600, 0), &enabled)
            .is_empty());
        assert_eq!(watcher.tick(1_601, &window(816, 600, 0), &enabled).len(), 1);
    }

    #[test]
    fn window_settled_fires_after_monitor_change_is_quiet_for_eight_hundred_ms() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::WindowSettled]);
        watcher.tick(0, &window(800, 600, 0), &enabled);
        assert!(watcher.tick(1, &window(800, 600, 1), &enabled).is_empty());
        assert!(watcher.tick(800, &window(800, 600, 1), &enabled).is_empty());
        let fired = watcher.tick(801, &window(800, 600, 1), &enabled);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].trigger.detail["monitor_index"], 1);
    }

    #[test]
    fn topology_change_uses_last_known_signature_across_unknown_observations() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::TopologyChanged]);
        let first = WatcherFacts {
            topology_class: Some(TopologyClass::SingleMonitorShared.as_str().to_owned()),
            topology_signature: Some("first".to_owned()),
            ..WatcherFacts::default()
        };
        watcher.tick(0, &first, &enabled);
        assert!(watcher
            .tick(100, &WatcherFacts::default(), &enabled)
            .is_empty());
        let next = WatcherFacts {
            topology_class: Some(TopologyClass::TwoMonitorSplit.as_str().to_owned()),
            topology_signature: Some("second".to_owned()),
            ..WatcherFacts::default()
        };
        let fired = watcher.tick(200, &next, &enabled);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].trigger.kind, TriggerKind::TopologyChanged);
        assert_eq!(fired[0].trigger.detail["from"], "single_monitor_shared");
        assert_eq!(fired[0].trigger.detail["to"], "two_monitor_split");
        assert!(watcher.tick(300, &next, &enabled).is_empty());
        let third = WatcherFacts {
            topology_class: Some(TopologyClass::KohborOnly.as_str().to_owned()),
            topology_signature: Some("third".to_owned()),
            ..WatcherFacts::default()
        };
        let rearmed = watcher.tick(400, &third, &enabled);
        assert_eq!(rearmed.len(), 1);
        assert_eq!(rearmed[0].trigger.detail["from"], "two_monitor_split");
        assert_eq!(rearmed[0].trigger.detail["to"], "kohbor_only");
    }

    #[test]
    fn state_disagreement_is_strictly_more_than_two_seconds_and_rearms_after_clear() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::StateDisagreement]);
        let disagree = phase_disagreement(1, 0);
        assert!(watcher.tick(0, &disagree, &enabled).is_empty());
        assert!(watcher.tick(2_000, &disagree, &enabled).is_empty());
        let fired = watcher.tick(2_001, &disagree, &enabled);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].trigger.detail["field"], "phase");
        assert_eq!(fired[0].trigger.detail["host"], "live");
        assert_eq!(fired[0].trigger.detail["renderer"], "draft");
        assert!(watcher.tick(2_002, &disagree, &enabled).is_empty());

        let agrees = WatcherFacts {
            host_phase: Some(HostPhase::Live),
            renderer: Some((0, renderer(2, Some(SeenPhase::Live), None))),
            renderer_report_ever: true,
            ..WatcherFacts::default()
        };
        watcher.tick(2_003, &agrees, &enabled);
        watcher.tick(2_004, &disagree, &enabled);
        assert!(watcher.tick(4_004, &disagree, &enabled).is_empty());
        assert_eq!(watcher.tick(4_005, &disagree, &enabled).len(), 1);
    }

    #[test]
    fn stale_renderer_and_unknown_phase_reset_disagreement_pending_state() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::StateDisagreement]);
        let stale = phase_disagreement(1, 7_501);
        assert!(watcher.tick(0, &stale, &enabled).is_empty());
        assert!(watcher.tick(5_000, &stale, &enabled).is_empty());

        let disagree = phase_disagreement(2, 0);
        watcher.tick(5_001, &disagree, &enabled);
        let unknown = WatcherFacts {
            renderer: None,
            host_phase: None,
            ..WatcherFacts::default()
        };
        assert!(watcher.tick(7_002, &unknown, &enabled).is_empty());
        watcher.tick(7_003, &disagree, &enabled);
        assert!(watcher.tick(9_003, &disagree, &enabled).is_empty());
        assert_eq!(watcher.tick(9_004, &disagree, &enabled).len(), 1);
    }

    #[test]
    fn geometry_disagreement_uses_the_service_comparison_and_only_reports_field() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::StateDisagreement]);
        let mut facts = window(800, 600, 0);
        facts.host_phase = Some(HostPhase::Live);
        facts.control_inner_size = Some(Size {
            width: 800,
            height: 600,
        });
        facts.renderer_report_ever = true;
        facts.renderer = Some((
            0,
            renderer(
                1,
                Some(SeenPhase::Live),
                Some(ViewportRecord {
                    inner_width: 700,
                    inner_height: 600,
                    device_pixel_ratio: 1.0,
                }),
            ),
        ));
        watcher.tick(0, &facts, &enabled);
        assert!(watcher.tick(2_000, &facts, &enabled).is_empty());
        let fired = watcher.tick(2_001, &facts, &enabled);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].trigger.detail.len(), 1);
        assert_eq!(fired[0].trigger.detail["field"], "geometry");
    }

    #[test]
    fn renderer_silent_fires_at_ten_seconds_once_and_rearms_on_the_next_report() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::RendererSilent]);
        let visible = WatcherFacts {
            control_visible: Some(true),
            ..WatcherFacts::default()
        };
        watcher.tick(0, &visible, &enabled);
        assert!(watcher.tick(9_999, &visible, &enabled).is_empty());
        let fired = watcher.tick(10_000, &visible, &enabled);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].trigger.detail["seconds"], 10);
        assert!(watcher.tick(20_000, &visible, &enabled).is_empty());

        let mut report = visible.clone();
        report.renderer_report_ever = true;
        report.renderer = Some((0, renderer(1, Some(SeenPhase::Live), None)));
        watcher.tick(20_001, &report, &enabled);
        report.renderer = Some((9_999, renderer(1, Some(SeenPhase::Live), None)));
        assert!(watcher.tick(30_000, &report, &enabled).is_empty());
        report.renderer = Some((10_000, renderer(1, Some(SeenPhase::Live), None)));
        let rearmed = watcher.tick(30_001, &report, &enabled);
        assert_eq!(rearmed.len(), 1);
        assert_eq!(rearmed[0].trigger.detail["seconds"], 10);
    }

    #[test]
    fn renderer_silent_requires_known_visibility_and_resets_pending_when_visibility_is_unknown() {
        let mut watcher = Watchers::new(0);
        let enabled = enabled(&[TriggerKind::RendererSilent]);
        watcher.tick(
            0,
            &WatcherFacts {
                control_visible: Some(true),
                ..WatcherFacts::default()
            },
            &enabled,
        );
        watcher.tick(
            9_999,
            &WatcherFacts {
                control_visible: None,
                ..WatcherFacts::default()
            },
            &enabled,
        );
        let visible_again = WatcherFacts {
            control_visible: Some(true),
            ..WatcherFacts::default()
        };
        assert!(watcher.tick(10_000, &visible_again, &enabled).is_empty());
        assert!(watcher.tick(19_999, &visible_again, &enabled).is_empty());
        assert_eq!(watcher.tick(20_000, &visible_again, &enabled).len(), 1);
        assert!(watcher
            .tick(
                40_000,
                &WatcherFacts {
                    control_visible: Some(false),
                    ..WatcherFacts::default()
                },
                &enabled,
            )
            .is_empty());
    }

    #[test]
    fn disabled_watchers_advance_baselines_without_replaying_stale_triggers() {
        let none = BTreeSet::new();
        let enabled = enabled(&[
            TriggerKind::WindowSettled,
            TriggerKind::TopologyChanged,
            TriggerKind::StateDisagreement,
            TriggerKind::RendererSilent,
        ]);
        let mut watcher = Watchers::new(0);
        watcher.tick(0, &window(800, 600, 0), &none);
        watcher.tick(1, &window(816, 600, 0), &none);
        watcher.tick(500, &window(816, 600, 0), &none);
        assert!(watcher.tick(801, &window(816, 600, 0), &enabled).is_empty());

        let topology_a = WatcherFacts {
            topology_class: Some(TopologyClass::SingleMonitorShared.as_str().to_owned()),
            topology_signature: Some("a".to_owned()),
            ..WatcherFacts::default()
        };
        let topology_b = WatcherFacts {
            topology_class: Some(TopologyClass::TwoMonitorSplit.as_str().to_owned()),
            topology_signature: Some("b".to_owned()),
            ..WatcherFacts::default()
        };
        watcher.tick(0, &topology_a, &none);
        watcher.tick(1, &topology_b, &none);
        assert!(watcher.tick(2, &topology_b, &enabled).is_empty());

        let disagree = phase_disagreement(5, 0);
        watcher.tick(0, &disagree, &none);
        watcher.tick(1_500, &disagree, &none);
        assert!(watcher.tick(2_001, &disagree, &enabled).is_empty());
        assert!(watcher.tick(4_001, &disagree, &enabled).is_empty());
        assert_eq!(watcher.tick(4_002, &disagree, &enabled).len(), 1);

        let visible = WatcherFacts {
            control_visible: Some(true),
            ..WatcherFacts::default()
        };
        watcher.tick(0, &visible, &none);
        assert!(watcher.tick(9_999, &visible, &none).is_empty());
        assert!(watcher.tick(10_000, &visible, &enabled).is_empty());
        assert!(watcher.tick(19_999, &visible, &enabled).is_empty());
        assert_eq!(watcher.tick(20_000, &visible, &enabled).len(), 1);
    }
}
