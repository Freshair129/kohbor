//! Pure monitor and window topology probing for LAB-003 UI evidence sets.
//!
//! The probe owns no platform handles and performs no capture. A monitor query error (or an
//! empty/invalid monitor result) wins over window errors for classification; otherwise a window
//! query error or a visible window that cannot be assigned to a monitor wins over the visibility
//! cases.

use super::model::{self, ArtifactRole, Monitor, MonitorRole, Nullable, Rect, TopologyClass};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawMonitor {
    pub(crate) rect: Rect,
    pub(crate) primary: Option<bool>,
    pub(crate) scale_factor: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DotaWindowFact {
    NotRunning,
    NoVisibleWindow,
    Visible(Rect),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ControlWindowFact {
    Hidden,
    Minimized,
    Visible(Rect),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct QueryError;

/// Supplies one immutable set of raw observations to `probe`.
///
/// Each method is called at most once per probe. In particular, `dota_window` must not be called
/// twice for one evidence set because the native lookup shares cached state with capture.
pub(crate) trait TopologySource {
    fn monitors(&self) -> Result<Vec<RawMonitor>, QueryError>;
    fn dota_window(&self) -> Result<DotaWindowFact, QueryError>;
    fn control_window(&self) -> Result<ControlWindowFact, QueryError>;
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TopologySnapshot {
    pub(crate) class: TopologyClass,
    pub(crate) monitors: Vec<Monitor>,
    pub(crate) monitor_count: Nullable<u32>,
    pub(crate) dota_monitor_index: Option<u32>,
    pub(crate) control_monitor_index: Option<u32>,
    pub(crate) unavailable: Vec<(ArtifactRole, model::UnavailableReason)>,
    signature: String,
    monitor_query_failed: bool,
    dota_window: Option<DotaWindowFact>,
    control_window: Option<ControlWindowFact>,
}

impl TopologySnapshot {
    pub(crate) fn signature(&self) -> &str {
        &self.signature
    }

    pub(crate) fn control_window_fact(&self) -> Option<&ControlWindowFact> {
        self.control_window.as_ref()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PlannedArtifact {
    pub(crate) role: ArtifactRole,
    pub(crate) monitor_index: Option<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CapturePlan {
    pub(crate) attempts: Vec<PlannedArtifact>,
    pub(crate) unavailable: Vec<(ArtifactRole, model::UnavailableReason)>,
}

pub(crate) fn probe(source: &dyn TopologySource) -> TopologySnapshot {
    // Keep all three calls unconditional and in one place: even an earlier query failure must not
    // cause a later source to be observed twice by a retry path.
    let raw_monitors = source.monitors();
    let dota_window = source.dota_window();
    let control_window = source.control_window();

    let (mut monitors, monitor_count_value) = match raw_monitors {
        Ok(raw) => match normalize_monitors(raw) {
            Some(monitors) => monitors,
            None => return failed_monitor_snapshot(dota_window, control_window),
        },
        Err(_) => return failed_monitor_snapshot(dota_window, control_window),
    };
    let monitor_count = Nullable::some(monitor_count_value);
    let monitor_query_failed = false;

    let dota_window = dota_window.ok();
    let control_window = control_window.ok();
    let dota_monitor_index = dota_window.as_ref().and_then(|window| match window {
        DotaWindowFact::Visible(rect) => monitor_for_window(rect, &monitors),
        DotaWindowFact::NotRunning | DotaWindowFact::NoVisibleWindow => None,
    });
    let control_monitor_index = control_window.as_ref().and_then(|window| match window {
        ControlWindowFact::Visible(rect) => monitor_for_window(rect, &monitors),
        ControlWindowFact::Hidden | ControlWindowFact::Minimized => None,
    });
    assign_role(&mut monitors, dota_monitor_index, MonitorRole::Dota);
    assign_role(
        &mut monitors,
        control_monitor_index,
        MonitorRole::KohborControl,
    );
    let class = classify(
        &monitors,
        monitor_query_failed,
        dota_window.as_ref(),
        control_window.as_ref(),
        dota_monitor_index,
        control_monitor_index,
    );

    let dota_reason = dota_unavailable_reason(
        dota_window.as_ref(),
        monitor_query_failed,
        dota_monitor_index,
    );
    let control_monitor_reason = control_monitor_unavailable_reason(
        control_window.as_ref(),
        monitor_query_failed,
        control_monitor_index,
    );
    let control_view_reason = control_view_unavailable_reason(
        control_window.as_ref(),
        monitor_query_failed,
        control_monitor_index,
    );
    let unavailable = unavailable_for_class(
        class,
        dota_reason,
        control_monitor_reason,
        control_view_reason,
    );
    let signature = make_signature(&monitors, dota_monitor_index, control_monitor_index);

    TopologySnapshot {
        class,
        monitors,
        monitor_count,
        dota_monitor_index,
        control_monitor_index,
        unavailable,
        signature,
        monitor_query_failed,
        dota_window,
        control_window,
    }
}

fn failed_monitor_snapshot(
    dota_window: Result<DotaWindowFact, QueryError>,
    control_window: Result<ControlWindowFact, QueryError>,
) -> TopologySnapshot {
    let dota_window = dota_window.ok();
    let control_window = control_window.ok();
    let dota_reason = dota_unavailable_reason(dota_window.as_ref(), true, None);
    let control_monitor_reason =
        control_monitor_unavailable_reason(control_window.as_ref(), true, None);
    let control_view_reason = control_view_unavailable_reason(control_window.as_ref(), true, None);
    let unavailable = unavailable_for_class(
        TopologyClass::Unknown,
        dota_reason,
        control_monitor_reason,
        control_view_reason,
    );

    TopologySnapshot {
        class: TopologyClass::Unknown,
        monitors: Vec::new(),
        monitor_count: Nullable::none(),
        dota_monitor_index: None,
        control_monitor_index: None,
        unavailable,
        signature: make_signature(&[], None, None),
        monitor_query_failed: true,
        dota_window,
        control_window,
    }
}

fn normalize_monitors(raw_monitors: Vec<RawMonitor>) -> Option<(Vec<Monitor>, u32)> {
    let monitor_count = u32::try_from(raw_monitors.len()).ok()?;
    // Zero-size monitor rectangles are not valid monitor records in the closed schema/model.
    if raw_monitors
        .iter()
        .any(|monitor| monitor.rect.width == 0 || monitor.rect.height == 0)
    {
        return None;
    }

    let mut monitors = raw_monitors
        .into_iter()
        .map(|raw| {
            // A malformed scale is unmeasurable, so preserve the monitor with the null rule.
            let scale_factor = raw
                .scale_factor
                .filter(|scale| scale.is_finite() && *scale > 0.0);
            Monitor {
                monitor_index: 0,
                primary: Nullable(raw.primary),
                rect: raw.rect,
                scale_factor: Nullable(scale_factor),
                roles: Vec::new(),
                note: None,
            }
        })
        .collect::<Vec<_>>();

    monitors.sort_by(compare_monitors);
    for (position, monitor) in monitors.iter_mut().enumerate() {
        let Ok(monitor_index) = u32::try_from(position) else {
            return None;
        };
        monitor.monitor_index = monitor_index;
    }
    Some((monitors, monitor_count))
}

fn assign_role(monitors: &mut [Monitor], monitor_index: Option<u32>, role: MonitorRole) {
    if let Some(monitor_index) = monitor_index {
        if let Some(monitor) = monitors
            .iter_mut()
            .find(|monitor| monitor.monitor_index == monitor_index)
        {
            if !monitor.roles.contains(&role) {
                monitor.roles.push(role);
            }
        }
    }
}

fn compare_monitors(left: &Monitor, right: &Monitor) -> Ordering {
    left.rect
        .x
        .cmp(&right.rect.x)
        .then_with(|| left.rect.y.cmp(&right.rect.y))
        .then_with(|| left.rect.width.cmp(&right.rect.width))
        .then_with(|| left.rect.height.cmp(&right.rect.height))
        .then_with(|| compare_scale(left.scale_factor.0, right.scale_factor.0))
}

fn compare_scale(left: Option<f64>, right: Option<f64>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(left), Some(right)) => left.total_cmp(&right),
    }
}

/// Prefer a monitor containing the window centre; otherwise choose the largest positive overlap.
fn monitor_for_window(window: &Rect, monitors: &[Monitor]) -> Option<u32> {
    if window.width == 0 || window.height == 0 {
        return None;
    }

    let center_x = i128::from(window.x) + i128::from(window.width) / 2;
    let center_y = i128::from(window.y) + i128::from(window.height) / 2;
    for monitor in monitors {
        if rect_contains_point(&monitor.rect, center_x, center_y) {
            return Some(monitor.monitor_index);
        }
    }

    let mut largest_intersection: Option<(u32, i128)> = None;
    for monitor in monitors {
        let area = intersection_area(window, &monitor.rect);
        if area > 0
            && largest_intersection
                .as_ref()
                .is_none_or(|(_, largest_area)| area > *largest_area)
        {
            largest_intersection = Some((monitor.monitor_index, area));
        }
    }
    largest_intersection.map(|(monitor_index, _)| monitor_index)
}

fn rect_contains_point(rect: &Rect, x: i128, y: i128) -> bool {
    let left = i128::from(rect.x);
    let top = i128::from(rect.y);
    let right = left + i128::from(rect.width);
    let bottom = top + i128::from(rect.height);
    x >= left && x < right && y >= top && y < bottom
}

fn intersection_area(left: &Rect, right: &Rect) -> i128 {
    let intersection_width = (rect_right(left).min(rect_right(right))
        - i128::from(left.x).max(i128::from(right.x)))
    .max(0);
    let intersection_height = (rect_bottom(left).min(rect_bottom(right))
        - i128::from(left.y).max(i128::from(right.y)))
    .max(0);
    intersection_width * intersection_height
}

fn rect_right(rect: &Rect) -> i128 {
    i128::from(rect.x) + i128::from(rect.width)
}

fn rect_bottom(rect: &Rect) -> i128 {
    i128::from(rect.y) + i128::from(rect.height)
}

fn classify(
    monitors: &[Monitor],
    monitor_query_failed: bool,
    dota_window: Option<&DotaWindowFact>,
    control_window: Option<&ControlWindowFact>,
    dota_monitor_index: Option<u32>,
    control_monitor_index: Option<u32>,
) -> TopologyClass {
    if monitor_query_failed || monitors.is_empty() {
        return TopologyClass::Unknown;
    }
    if dota_window.is_none() || control_window.is_none() {
        return TopologyClass::Unknown;
    }

    let dota_visible = matches!(dota_window, Some(DotaWindowFact::Visible(_)));
    let control_visible = matches!(control_window, Some(ControlWindowFact::Visible(_)));
    if (dota_visible && dota_monitor_index.is_none())
        || (control_visible && control_monitor_index.is_none())
    {
        return TopologyClass::Unknown;
    }

    match (dota_visible, control_visible) {
        (true, true) => match (dota_monitor_index, control_monitor_index) {
            (Some(dota_index), Some(control_index)) if dota_index == control_index => {
                if monitors.len() == 1 {
                    TopologyClass::SingleMonitorShared
                } else {
                    TopologyClass::MultiMonitorSame
                }
            }
            (Some(_), Some(_)) => TopologyClass::TwoMonitorSplit,
            _ => TopologyClass::Unknown,
        },
        (false, true) => TopologyClass::KohborOnly,
        (true, false) => TopologyClass::DotaOnly,
        (false, false) => TopologyClass::Neither,
    }
}

fn dota_unavailable_reason(
    window: Option<&DotaWindowFact>,
    monitor_query_failed: bool,
    monitor_index: Option<u32>,
) -> Option<model::UnavailableReason> {
    use model::UnavailableReason::{
        DotaNoVisibleWindow, DotaNotRunning, MonitorQueryFailed, WindowQueryFailed,
    };

    match window {
        None => Some(WindowQueryFailed),
        Some(DotaWindowFact::NotRunning) => Some(DotaNotRunning),
        Some(DotaWindowFact::NoVisibleWindow) => Some(DotaNoVisibleWindow),
        Some(DotaWindowFact::Visible(_)) if monitor_query_failed => Some(MonitorQueryFailed),
        Some(DotaWindowFact::Visible(_)) if monitor_index.is_none() => Some(WindowQueryFailed),
        Some(DotaWindowFact::Visible(_)) => None,
    }
}

fn control_monitor_unavailable_reason(
    window: Option<&ControlWindowFact>,
    monitor_query_failed: bool,
    monitor_index: Option<u32>,
) -> Option<model::UnavailableReason> {
    use model::UnavailableReason::{
        KohborHidden, KohborMinimized, MonitorQueryFailed, WindowQueryFailed,
    };

    match window {
        None => Some(WindowQueryFailed),
        Some(ControlWindowFact::Hidden) => Some(KohborHidden),
        Some(ControlWindowFact::Minimized) => Some(KohborMinimized),
        Some(ControlWindowFact::Visible(_)) if monitor_query_failed => Some(MonitorQueryFailed),
        Some(ControlWindowFact::Visible(_)) if monitor_index.is_none() => Some(WindowQueryFailed),
        Some(ControlWindowFact::Visible(_)) => None,
    }
}

fn control_view_unavailable_reason(
    window: Option<&ControlWindowFact>,
    monitor_query_failed: bool,
    monitor_index: Option<u32>,
) -> Option<model::UnavailableReason> {
    use model::UnavailableReason::{KohborHidden, KohborMinimized, WindowQueryFailed};

    match window {
        None => Some(WindowQueryFailed),
        Some(ControlWindowFact::Hidden) => Some(KohborHidden),
        Some(ControlWindowFact::Minimized) => Some(KohborMinimized),
        Some(ControlWindowFact::Visible(_)) if !monitor_query_failed && monitor_index.is_none() => {
            Some(WindowQueryFailed)
        }
        Some(ControlWindowFact::Visible(_)) => None,
    }
}

fn unavailable_for_class(
    class: TopologyClass,
    dota_reason: Option<model::UnavailableReason>,
    control_monitor_reason: Option<model::UnavailableReason>,
    control_view_reason: Option<model::UnavailableReason>,
) -> Vec<(ArtifactRole, model::UnavailableReason)> {
    use model::UnavailableReason::WindowQueryFailed;
    use ArtifactRole::{DotaMonitor, KohborMonitor, KohborView, SharedMonitor};

    let mut unavailable = Vec::new();
    match class {
        TopologyClass::TwoMonitorSplit
        | TopologyClass::SingleMonitorShared
        | TopologyClass::MultiMonitorSame => {}
        TopologyClass::KohborOnly => {
            if let Some(reason) = dota_reason {
                unavailable.push((DotaMonitor, reason));
            }
        }
        TopologyClass::DotaOnly => {
            if let Some(reason) = control_monitor_reason {
                unavailable.push((KohborMonitor, reason));
            }
            if let Some(reason) = control_view_reason {
                unavailable.push((KohborView, reason));
            }
        }
        TopologyClass::Neither => {
            let shared_reason = match (dota_reason, control_monitor_reason) {
                (Some(reason), _) => reason,
                (_, Some(reason)) => reason,
                (None, None) => WindowQueryFailed,
            };
            if let Some(reason) = dota_reason {
                unavailable.push((DotaMonitor, reason));
            }
            if let Some(reason) = control_monitor_reason {
                unavailable.push((KohborMonitor, reason));
            }
            unavailable.push((SharedMonitor, shared_reason));
            if let Some(reason) = control_view_reason {
                unavailable.push((KohborView, reason));
            }
        }
        TopologyClass::Unknown => {
            if let Some(reason) = dota_reason {
                unavailable.push((DotaMonitor, reason));
            }
            if let Some(reason) = control_monitor_reason {
                unavailable.push((KohborMonitor, reason));
            }
            if let Some(reason) = control_view_reason {
                unavailable.push((KohborView, reason));
            }
        }
    }
    unavailable
}

fn make_signature(
    monitors: &[Monitor],
    dota_monitor_index: Option<u32>,
    control_monitor_index: Option<u32>,
) -> String {
    let mut signature = String::new();
    for monitor in monitors {
        let primary = match monitor.primary.0 {
            Some(true) => "true".to_owned(),
            Some(false) => "false".to_owned(),
            None => "none".to_owned(),
        };
        let scale = match monitor.scale_factor.0 {
            Some(scale) => format!("some:{:016x}", scale.to_bits()),
            None => "none".to_owned(),
        };
        signature.push_str(&format!(
            "{}:{}:{}:{}:{primary}:{scale};",
            monitor.rect.x, monitor.rect.y, monitor.rect.width, monitor.rect.height
        ));
    }
    signature.push_str(&format!(
        "dota:{dota_monitor_index:?};control:{control_monitor_index:?}"
    ));
    signature
}

/// Plans only artifacts that can be tied to the current snapshot.
///
/// For an unknown topology, a visible control view may still be attempted without a monitor index
/// when monitor enumeration failed; its WebView capture does not use a monitor frame.
pub(crate) fn plan(snapshot: &TopologySnapshot) -> CapturePlan {
    use ArtifactRole::{DotaMonitor, KohborMonitor, KohborView, SharedMonitor};

    let mut attempts = Vec::new();
    match snapshot.class {
        TopologyClass::TwoMonitorSplit => {
            if let Some(index) = snapshot.dota_monitor_index {
                attempts.push(PlannedArtifact {
                    role: DotaMonitor,
                    monitor_index: Some(index),
                });
            }
            if let Some(index) = snapshot.control_monitor_index {
                attempts.push(PlannedArtifact {
                    role: KohborMonitor,
                    monitor_index: Some(index),
                });
                attempts.push(PlannedArtifact {
                    role: KohborView,
                    monitor_index: Some(index),
                });
            }
        }
        TopologyClass::SingleMonitorShared | TopologyClass::MultiMonitorSame => {
            if let Some(index) = snapshot.dota_monitor_index {
                attempts.push(PlannedArtifact {
                    role: SharedMonitor,
                    monitor_index: Some(index),
                });
            }
            if let Some(index) = snapshot.control_monitor_index {
                attempts.push(PlannedArtifact {
                    role: KohborView,
                    monitor_index: Some(index),
                });
            }
        }
        TopologyClass::KohborOnly => {
            if let Some(index) = snapshot.control_monitor_index {
                attempts.push(PlannedArtifact {
                    role: KohborMonitor,
                    monitor_index: Some(index),
                });
                attempts.push(PlannedArtifact {
                    role: KohborView,
                    monitor_index: Some(index),
                });
            }
        }
        TopologyClass::DotaOnly => {
            if let Some(index) = snapshot.dota_monitor_index {
                attempts.push(PlannedArtifact {
                    role: DotaMonitor,
                    monitor_index: Some(index),
                });
            }
        }
        TopologyClass::Neither => {}
        TopologyClass::Unknown => {
            if let Some(index) = snapshot.dota_monitor_index {
                attempts.push(PlannedArtifact {
                    role: DotaMonitor,
                    monitor_index: Some(index),
                });
            }
            if let Some(index) = snapshot.control_monitor_index {
                attempts.push(PlannedArtifact {
                    role: KohborMonitor,
                    monitor_index: Some(index),
                });
            }
            if matches!(snapshot.control_window, Some(ControlWindowFact::Visible(_)))
                && (snapshot.control_monitor_index.is_some() || snapshot.monitor_query_failed)
            {
                attempts.push(PlannedArtifact {
                    role: KohborView,
                    monitor_index: snapshot.control_monitor_index,
                });
            }
        }
    }

    CapturePlan {
        attempts,
        unavailable: snapshot.unavailable.clone(),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TrackerState {
    pub(crate) topology_seq: u64,
    pub(crate) changed_since_run_start: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TopologyTracker {
    last_signature: Option<String>,
    topology_seq: u64,
    changed_since_run_start: bool,
}

impl TopologyTracker {
    pub(crate) fn observe(&mut self, snapshot: &TopologySnapshot) -> TrackerState {
        match self.last_signature.as_deref() {
            None => self.topology_seq = 1,
            Some(previous) if previous != snapshot.signature() => {
                self.topology_seq = self.topology_seq.saturating_add(1);
                self.changed_since_run_start = true;
            }
            Some(_) => {}
        }
        self.last_signature = Some(snapshot.signature.clone());
        TrackerState {
            topology_seq: self.topology_seq,
            changed_since_run_start: self.changed_since_run_start,
        }
    }

    pub(crate) fn build_topology(
        snapshot: &TopologySnapshot,
        state: TrackerState,
    ) -> model::Topology {
        model::Topology {
            class: snapshot.class,
            monitor_count: snapshot.monitor_count.clone(),
            monitors: snapshot.monitors.clone(),
            topology_seq: state.topology_seq,
            changed_since_run_start: state.changed_since_run_start,
        }
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::{ControlWindowFact, DotaWindowFact, QueryError, RawMonitor, TopologySource};
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) struct FakeCallCounts {
        pub(crate) monitors: usize,
        pub(crate) dota_window: usize,
        pub(crate) control_window: usize,
    }

    pub(crate) struct FakeTopologySource {
        monitors: Result<Vec<RawMonitor>, QueryError>,
        dota_window: Result<DotaWindowFact, QueryError>,
        control_window: Result<ControlWindowFact, QueryError>,
        monitor_calls: Cell<usize>,
        dota_window_calls: Cell<usize>,
        control_window_calls: Cell<usize>,
    }

    impl FakeTopologySource {
        pub(crate) fn new() -> Self {
            Self {
                monitors: Ok(Vec::new()),
                dota_window: Ok(DotaWindowFact::NoVisibleWindow),
                control_window: Ok(ControlWindowFact::Hidden),
                monitor_calls: Cell::new(0),
                dota_window_calls: Cell::new(0),
                control_window_calls: Cell::new(0),
            }
        }

        pub(crate) fn with_monitors(mut self, monitors: Vec<RawMonitor>) -> Self {
            self.monitors = Ok(monitors);
            self
        }

        pub(crate) fn with_monitor_error(mut self) -> Self {
            self.monitors = Err(QueryError);
            self
        }

        pub(crate) fn with_dota_window(mut self, window: DotaWindowFact) -> Self {
            self.dota_window = Ok(window);
            self
        }

        pub(crate) fn with_dota_window_error(mut self) -> Self {
            self.dota_window = Err(QueryError);
            self
        }

        pub(crate) fn with_control_window(mut self, window: ControlWindowFact) -> Self {
            self.control_window = Ok(window);
            self
        }

        pub(crate) fn with_control_window_error(mut self) -> Self {
            self.control_window = Err(QueryError);
            self
        }

        pub(crate) fn calls(&self) -> FakeCallCounts {
            FakeCallCounts {
                monitors: self.monitor_calls.get(),
                dota_window: self.dota_window_calls.get(),
                control_window: self.control_window_calls.get(),
            }
        }
    }

    impl Default for FakeTopologySource {
        fn default() -> Self {
            Self::new()
        }
    }

    impl TopologySource for FakeTopologySource {
        fn monitors(&self) -> Result<Vec<RawMonitor>, QueryError> {
            self.monitor_calls
                .set(self.monitor_calls.get().saturating_add(1));
            self.monitors.clone()
        }

        fn dota_window(&self) -> Result<DotaWindowFact, QueryError> {
            self.dota_window_calls
                .set(self.dota_window_calls.get().saturating_add(1));
            self.dota_window.clone()
        }

        fn control_window(&self) -> Result<ControlWindowFact, QueryError> {
            self.control_window_calls
                .set(self.control_window_calls.get().saturating_add(1));
            self.control_window.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeTopologySource;
    use super::{
        intersection_area, plan, probe, CapturePlan, ControlWindowFact, DotaWindowFact, RawMonitor,
        TopologyClass, TopologyTracker, TrackerState,
    };
    use crate::lab::ui_evidence::model::{
        self, ArtifactRole, MonitorRole, Rect, UnavailableReason, EVIDENCE_TEXT, REDACTION_TEXT,
    };
    use serde_json::{json, Value};
    use std::error::Error;

    fn rect(x: i64, y: i64, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn monitor(x: i64, y: i64, width: u32, height: u32, scale: Option<f64>) -> RawMonitor {
        RawMonitor {
            rect: rect(x, y, width, height),
            primary: Some(x == 0 && y == 0),
            scale_factor: scale,
        }
    }

    fn source(
        monitors: Vec<RawMonitor>,
        dota: DotaWindowFact,
        control: ControlWindowFact,
    ) -> FakeTopologySource {
        FakeTopologySource::new()
            .with_monitors(monitors)
            .with_dota_window(dota)
            .with_control_window(control)
    }

    fn attempts(plan: &CapturePlan) -> Vec<(ArtifactRole, Option<u32>)> {
        plan.attempts
            .iter()
            .map(|artifact| (artifact.role, artifact.monitor_index))
            .collect()
    }

    fn topology_validator() -> Result<jsonschema::Validator, String> {
        let defs: Value = serde_json::from_str(include_str!("schema/defs.json"))
            .map_err(|error| error.to_string())?;
        let registry = jsonschema::Registry::new()
            .add("https://kohbor.invalid/kohbor-lab-ui-evidence/1/defs", defs)
            .map_err(|error| error.to_string())?
            .prepare()
            .map_err(|error| error.to_string())?;
        let topology_schema = serde_json::json!({
            "$ref": "https://kohbor.invalid/kohbor-lab-ui-evidence/1/defs#/$defs/topology"
        });
        jsonschema::options()
            .with_registry(&registry)
            .with_base_uri("https://kohbor.invalid/")
            .build(&topology_schema)
            .map_err(|error| error.to_string())
    }

    fn run_with_topology(topology: model::Topology) -> Result<model::RunRecord, serde_json::Error> {
        let topology = serde_json::to_value(topology)?;
        let value = json!({
            "schema": "kohbor-lab-ui-evidence-run/1",
            "schema_version": 1,
            "run_id": "20261220T061958Z-uie-7c1a92fc6-dirty-k3f9q",
            "run_kind": "app_launch",
            "started_at_utc": "2026-12-20T06:19:58.204Z",
            "started_unix_ms": 1_797_747_598_204_u64,
            "build": {
                "app_version": "0.1.0",
                "git_sha_short": "7c1a92fc6",
                "git_dirty": true,
                "source_revision_full": null,
                "build_date": null,
                "profile": "debug",
                "features": { "lab": true, "demo": false },
                "exe_sha256": null,
                "exe_sha256_state": "unreadable",
                "exe_bytes": null
            },
            "machine": { "machine_tag": null, "os_build": null },
            "log": { "first_log_file": null },
            "switches": {
                "ui_evidence_enabled_by": "saved_setting",
                "env": {
                    "KOHBOR_LAB": "1",
                    "KOHBOR_LAB_DEBUG_CLIPS": null,
                    "KOHBOR_LAB_UI_EVIDENCE": null,
                    "KOHBOR_DEMO": null,
                    "KOHBOR_CAPTURE": null,
                    "KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE": null
                },
                "minimap_recorder_enabled": null,
                "debug_clips_enabled": false
            },
            "config": {
                "triggers": {},
                "total_cap_bytes": 0,
                "run_cap_bytes": 0,
                "run_auto_sets": 0,
                "run_manual_sets": 0,
                "min_spacing_ms": 0,
                "skew_limit_ms": 0
            },
            "topology_at_start": topology,
            "prior_run": { "run_id": null, "closed": null },
            "redaction": REDACTION_TEXT,
            "privacy": "local only; unredacted frames",
            "evidence": EVIDENCE_TEXT
        });
        model::deserialize_record(value)
    }

    fn class_sources() -> Vec<(FakeTopologySource, TopologyClass)> {
        let one_monitor = vec![monitor(0, 0, 100, 100, Some(1.0))];
        let two_monitors = vec![
            monitor(0, 0, 100, 100, Some(1.0)),
            monitor(100, 0, 100, 100, Some(1.0)),
        ];
        vec![
            (
                source(
                    two_monitors.clone(),
                    DotaWindowFact::Visible(rect(10, 10, 40, 40)),
                    ControlWindowFact::Visible(rect(110, 10, 40, 40)),
                ),
                TopologyClass::TwoMonitorSplit,
            ),
            (
                source(
                    one_monitor.clone(),
                    DotaWindowFact::Visible(rect(10, 10, 40, 40)),
                    ControlWindowFact::Visible(rect(50, 10, 40, 40)),
                ),
                TopologyClass::SingleMonitorShared,
            ),
            (
                source(
                    two_monitors.clone(),
                    DotaWindowFact::Visible(rect(10, 10, 40, 40)),
                    ControlWindowFact::Visible(rect(50, 50, 20, 20)),
                ),
                TopologyClass::MultiMonitorSame,
            ),
            (
                source(
                    one_monitor.clone(),
                    DotaWindowFact::NotRunning,
                    ControlWindowFact::Visible(rect(10, 10, 40, 40)),
                ),
                TopologyClass::KohborOnly,
            ),
            (
                source(
                    one_monitor.clone(),
                    DotaWindowFact::Visible(rect(10, 10, 40, 40)),
                    ControlWindowFact::Minimized,
                ),
                TopologyClass::DotaOnly,
            ),
            (
                source(
                    one_monitor,
                    DotaWindowFact::NoVisibleWindow,
                    ControlWindowFact::Hidden,
                ),
                TopologyClass::Neither,
            ),
            (
                FakeTopologySource::new()
                    .with_monitor_error()
                    .with_dota_window(DotaWindowFact::Visible(rect(10, 10, 40, 40)))
                    .with_control_window(ControlWindowFact::Visible(rect(20, 20, 40, 40))),
                TopologyClass::Unknown,
            ),
            (
                source(
                    Vec::new(),
                    DotaWindowFact::Visible(rect(10, 10, 40, 40)),
                    ControlWindowFact::Visible(rect(20, 20, 40, 40)),
                ),
                TopologyClass::Unknown,
            ),
        ]
    }

    #[test]
    fn every_class_has_a_capture_plan_and_closed_unavailable_reasons() {
        let two_monitors = vec![
            monitor(0, 0, 100, 100, Some(1.0)),
            monitor(100, 0, 100, 100, Some(1.0)),
        ];
        let split = probe(&source(
            two_monitors.clone(),
            DotaWindowFact::Visible(rect(10, 10, 40, 40)),
            ControlWindowFact::Visible(rect(110, 10, 40, 40)),
        ));
        assert_eq!(split.class, TopologyClass::TwoMonitorSplit);
        assert_eq!(
            attempts(&plan(&split)),
            vec![
                (ArtifactRole::DotaMonitor, Some(0)),
                (ArtifactRole::KohborMonitor, Some(1)),
                (ArtifactRole::KohborView, Some(1)),
            ]
        );
        assert_eq!(split.unavailable, Vec::new());
        assert_eq!(split.monitors[0].roles, vec![MonitorRole::Dota]);
        assert_eq!(split.monitors[1].roles, vec![MonitorRole::KohborControl]);

        let one_monitor = vec![monitor(0, 0, 100, 100, Some(1.0))];
        let shared = probe(&source(
            one_monitor.clone(),
            DotaWindowFact::Visible(rect(10, 10, 40, 40)),
            ControlWindowFact::Visible(rect(50, 10, 40, 40)),
        ));
        assert_eq!(shared.class, TopologyClass::SingleMonitorShared);
        assert_eq!(
            attempts(&plan(&shared)),
            vec![
                (ArtifactRole::SharedMonitor, Some(0)),
                (ArtifactRole::KohborView, Some(0)),
            ]
        );
        assert_eq!(
            shared.monitors[0].roles,
            vec![MonitorRole::Dota, MonitorRole::KohborControl]
        );

        let same = probe(&source(
            two_monitors.clone(),
            DotaWindowFact::Visible(rect(10, 10, 40, 40)),
            ControlWindowFact::Visible(rect(50, 50, 20, 20)),
        ));
        assert_eq!(same.class, TopologyClass::MultiMonitorSame);
        assert_eq!(
            attempts(&plan(&same)),
            vec![
                (ArtifactRole::SharedMonitor, Some(0)),
                (ArtifactRole::KohborView, Some(0)),
            ]
        );

        let kohbor_only = probe(&source(
            one_monitor.clone(),
            DotaWindowFact::NotRunning,
            ControlWindowFact::Visible(rect(10, 10, 40, 40)),
        ));
        assert_eq!(kohbor_only.class, TopologyClass::KohborOnly);
        assert_eq!(
            attempts(&plan(&kohbor_only)),
            vec![
                (ArtifactRole::KohborMonitor, Some(0)),
                (ArtifactRole::KohborView, Some(0)),
            ]
        );
        assert_eq!(
            kohbor_only.unavailable,
            vec![(ArtifactRole::DotaMonitor, UnavailableReason::DotaNotRunning)]
        );

        let dota_only = probe(&source(
            one_monitor.clone(),
            DotaWindowFact::Visible(rect(10, 10, 40, 40)),
            ControlWindowFact::Minimized,
        ));
        assert_eq!(dota_only.class, TopologyClass::DotaOnly);
        assert_eq!(
            attempts(&plan(&dota_only)),
            vec![(ArtifactRole::DotaMonitor, Some(0))]
        );
        assert_eq!(
            dota_only.unavailable,
            vec![
                (
                    ArtifactRole::KohborMonitor,
                    UnavailableReason::KohborMinimized
                ),
                (ArtifactRole::KohborView, UnavailableReason::KohborMinimized),
            ]
        );

        let neither = probe(&source(
            one_monitor,
            DotaWindowFact::NoVisibleWindow,
            ControlWindowFact::Hidden,
        ));
        assert_eq!(neither.class, TopologyClass::Neither);
        assert!(plan(&neither).attempts.is_empty());
        assert_eq!(
            neither.unavailable,
            vec![
                (
                    ArtifactRole::DotaMonitor,
                    UnavailableReason::DotaNoVisibleWindow
                ),
                (ArtifactRole::KohborMonitor, UnavailableReason::KohborHidden),
                (
                    ArtifactRole::SharedMonitor,
                    UnavailableReason::DotaNoVisibleWindow
                ),
                (ArtifactRole::KohborView, UnavailableReason::KohborHidden),
            ]
        );
    }

    #[test]
    fn unknown_plans_cover_monitor_failure_zero_monitors_window_failure_and_outside_windows() {
        let monitor_failure = FakeTopologySource::new()
            .with_monitor_error()
            .with_dota_window(DotaWindowFact::Visible(rect(10, 10, 40, 40)))
            .with_control_window(ControlWindowFact::Visible(rect(20, 20, 40, 40)));
        let monitor_failure = probe(&monitor_failure);
        assert_eq!(monitor_failure.class, TopologyClass::Unknown);
        assert!(monitor_failure.monitor_count.0.is_none());
        assert!(monitor_failure.monitors.is_empty());
        assert_eq!(
            attempts(&plan(&monitor_failure)),
            vec![(ArtifactRole::KohborView, None)]
        );
        assert_eq!(
            monitor_failure.unavailable,
            vec![
                (
                    ArtifactRole::DotaMonitor,
                    UnavailableReason::MonitorQueryFailed
                ),
                (
                    ArtifactRole::KohborMonitor,
                    UnavailableReason::MonitorQueryFailed
                ),
            ]
        );

        let zero_monitors = probe(&source(
            Vec::new(),
            DotaWindowFact::Visible(rect(10, 10, 40, 40)),
            ControlWindowFact::Visible(rect(20, 20, 40, 40)),
        ));
        assert_eq!(zero_monitors.class, TopologyClass::Unknown);
        assert_eq!(zero_monitors.monitor_count.0, Some(0));
        assert_eq!(
            zero_monitors.unavailable,
            vec![
                (
                    ArtifactRole::DotaMonitor,
                    UnavailableReason::WindowQueryFailed
                ),
                (
                    ArtifactRole::KohborMonitor,
                    UnavailableReason::WindowQueryFailed
                ),
                (
                    ArtifactRole::KohborView,
                    UnavailableReason::WindowQueryFailed
                ),
            ]
        );
        assert!(plan(&zero_monitors).attempts.is_empty());

        let window_failure = FakeTopologySource::new()
            .with_monitors(vec![
                monitor(0, 0, 100, 100, Some(1.0)),
                monitor(100, 0, 100, 100, Some(1.0)),
            ])
            .with_dota_window_error()
            .with_control_window(ControlWindowFact::Visible(rect(110, 10, 40, 40)));
        let window_failure = probe(&window_failure);
        assert_eq!(window_failure.class, TopologyClass::Unknown);
        assert_eq!(
            attempts(&plan(&window_failure)),
            vec![
                (ArtifactRole::KohborMonitor, Some(1)),
                (ArtifactRole::KohborView, Some(1)),
            ]
        );
        assert_eq!(
            window_failure.unavailable,
            vec![(
                ArtifactRole::DotaMonitor,
                UnavailableReason::WindowQueryFailed
            )]
        );

        let outside_window = probe(&source(
            vec![monitor(0, 0, 100, 100, Some(1.0))],
            DotaWindowFact::Visible(rect(300, 10, 20, 20)),
            ControlWindowFact::Visible(rect(10, 10, 40, 40)),
        ));
        assert_eq!(outside_window.class, TopologyClass::Unknown);
        assert_eq!(
            attempts(&plan(&outside_window)),
            vec![
                (ArtifactRole::KohborMonitor, Some(0)),
                (ArtifactRole::KohborView, Some(0)),
            ]
        );
        assert_eq!(
            outside_window.unavailable,
            vec![(
                ArtifactRole::DotaMonitor,
                UnavailableReason::WindowQueryFailed
            )]
        );
    }

    #[test]
    fn sorting_is_stable_and_indices_are_positions() {
        let rect = rect(10, 20, 100, 80);
        let source = FakeTopologySource::new().with_monitors(vec![
            RawMonitor {
                rect: rect.clone(),
                primary: Some(false),
                scale_factor: Some(2.0),
            },
            RawMonitor {
                rect: rect.clone(),
                primary: None,
                scale_factor: None,
            },
            RawMonitor {
                rect: rect.clone(),
                primary: Some(false),
                scale_factor: Some(1.0),
            },
            RawMonitor {
                rect,
                primary: Some(true),
                scale_factor: Some(2.0),
            },
        ]);
        let snapshot = probe(&source);
        assert_eq!(snapshot.class, TopologyClass::Neither);
        assert_eq!(
            snapshot
                .monitors
                .iter()
                .map(|monitor| monitor.monitor_index)
                .collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        assert_eq!(snapshot.monitors[0].scale_factor.0, None);
        assert_eq!(snapshot.monitors[1].scale_factor.0, Some(1.0));
        assert_eq!(snapshot.monitors[2].scale_factor.0, Some(2.0));
        assert_eq!(snapshot.monitors[2].primary.0, Some(false));
        assert_eq!(snapshot.monitors[3].scale_factor.0, Some(2.0));
        assert_eq!(snapshot.monitors[3].primary.0, Some(true));
    }

    #[test]
    fn window_assignment_uses_center_then_largest_intersection() {
        let spanning = probe(&source(
            vec![
                monitor(0, 0, 40, 100, Some(1.0)),
                monitor(40, 0, 20, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(0, 0, 100, 100)),
            ControlWindowFact::Hidden,
        ));
        assert_eq!(spanning.dota_monitor_index, Some(1));

        let fallback = probe(&source(
            vec![
                monitor(10, 0, 15, 100, Some(1.0)),
                monitor(80, 0, 20, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(0, 0, 100, 100)),
            ControlWindowFact::Hidden,
        ));
        assert_eq!(fallback.dota_monitor_index, Some(1));

        let no_intersection = probe(&source(
            vec![monitor(200, 0, 50, 50, Some(1.0))],
            DotaWindowFact::Visible(rect(0, 0, 100, 100)),
            ControlWindowFact::Hidden,
        ));
        assert_eq!(no_intersection.class, TopologyClass::Unknown);
        assert_eq!(no_intersection.dota_monitor_index, None);
        assert_eq!(
            no_intersection.unavailable,
            vec![
                (
                    ArtifactRole::DotaMonitor,
                    UnavailableReason::WindowQueryFailed
                ),
                (ArtifactRole::KohborMonitor, UnavailableReason::KohborHidden),
                (ArtifactRole::KohborView, UnavailableReason::KohborHidden),
            ]
        );
    }

    #[test]
    fn source_methods_are_called_once_even_when_queries_fail() {
        let source = FakeTopologySource::new()
            .with_monitor_error()
            .with_dota_window_error()
            .with_control_window_error();
        let _snapshot = probe(&source);
        let calls = source.calls();
        assert_eq!(calls.monitors, 1);
        assert_eq!(calls.dota_window, 1);
        assert_eq!(calls.control_window, 1);
    }

    #[test]
    fn source_methods_are_called_once_on_successful_observations_too() {
        let source = FakeTopologySource::new()
            .with_monitors(vec![
                monitor(0, 0, 1920, 1080, Some(1.0)),
                monitor(1920, 0, 1920, 1080, Some(1.0)),
            ])
            .with_dota_window(DotaWindowFact::Visible(rect(100, 100, 800, 600)))
            .with_control_window(ControlWindowFact::Visible(rect(2000, 100, 800, 600)));
        let snapshot = probe(&source);
        assert_eq!(snapshot.class, TopologyClass::TwoMonitorSplit);
        let calls = source.calls();
        assert_eq!(calls.monitors, 1);
        assert_eq!(calls.dota_window, 1);
        assert_eq!(calls.control_window, 1);
    }

    #[test]
    fn topology_signature_and_tracker_only_follow_monitors_and_window_holders() {
        let first = probe(&source(
            vec![
                monitor(0, 0, 100, 100, Some(1.0)),
                monitor(100, 0, 100, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(10, 10, 20, 20)),
            ControlWindowFact::Visible(rect(110, 10, 20, 20)),
        ));
        let moved_inside = probe(&source(
            vec![
                monitor(0, 0, 100, 100, Some(1.0)),
                monitor(100, 0, 100, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(60, 60, 20, 20)),
            ControlWindowFact::Visible(rect(120, 20, 20, 20)),
        ));
        assert_eq!(first.signature(), moved_inside.signature());

        let moved_monitor = probe(&source(
            vec![
                monitor(0, 0, 100, 100, Some(1.0)),
                monitor(100, 0, 100, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(110, 10, 20, 20)),
            ControlWindowFact::Visible(rect(120, 20, 20, 20)),
        ));
        assert_ne!(first.signature(), moved_monitor.signature());

        let resolution_changed = probe(&source(
            vec![
                monitor(0, 0, 120, 100, Some(1.0)),
                monitor(120, 0, 100, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(10, 10, 20, 20)),
            ControlWindowFact::Visible(rect(130, 10, 20, 20)),
        ));
        assert_ne!(first.signature(), resolution_changed.signature());

        let scale_changed = probe(&source(
            vec![
                monitor(0, 0, 100, 100, Some(1.25)),
                monitor(100, 0, 100, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(10, 10, 20, 20)),
            ControlWindowFact::Visible(rect(110, 10, 20, 20)),
        ));
        assert_ne!(first.signature(), scale_changed.signature());

        let monitor_added = probe(&source(
            vec![
                monitor(0, 0, 100, 100, Some(1.0)),
                monitor(100, 0, 100, 100, Some(1.0)),
                monitor(200, 0, 100, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(10, 10, 20, 20)),
            ControlWindowFact::Visible(rect(110, 10, 20, 20)),
        ));
        assert_ne!(first.signature(), monitor_added.signature());

        let monitor_removed = probe(&source(
            vec![
                monitor(0, 0, 100, 100, Some(1.0)),
                monitor(100, 0, 100, 100, Some(1.0)),
            ],
            DotaWindowFact::Visible(rect(10, 10, 20, 20)),
            ControlWindowFact::Visible(rect(110, 10, 20, 20)),
        ));
        assert_ne!(monitor_added.signature(), monitor_removed.signature());

        let primary_changed = probe(
            &FakeTopologySource::new()
                .with_monitors(vec![
                    RawMonitor {
                        rect: rect(0, 0, 100, 100),
                        primary: Some(false),
                        scale_factor: Some(1.0),
                    },
                    RawMonitor {
                        rect: rect(100, 0, 100, 100),
                        primary: Some(false),
                        scale_factor: Some(1.0),
                    },
                ])
                .with_dota_window(DotaWindowFact::Visible(rect(10, 10, 20, 20)))
                .with_control_window(ControlWindowFact::Visible(rect(110, 10, 20, 20))),
        );
        assert_ne!(first.signature(), primary_changed.signature());

        let mut tracker = TopologyTracker::default();
        assert_eq!(
            tracker.observe(&first),
            TrackerState {
                topology_seq: 1,
                changed_since_run_start: false,
            }
        );
        assert_eq!(tracker.observe(&moved_inside).topology_seq, 1);
        let changed = tracker.observe(&moved_monitor);
        assert_eq!(changed.topology_seq, 2);
        assert!(changed.changed_since_run_start);
        let unchanged_after_change = tracker.observe(&moved_monitor);
        assert_eq!(unchanged_after_change.topology_seq, 2);
        assert!(unchanged_after_change.changed_since_run_start);
        let next_change = tracker.observe(&resolution_changed);
        assert_eq!(next_change.topology_seq, 3);
        assert!(next_change.changed_since_run_start);
    }

    #[test]
    fn extreme_and_empty_rectangles_do_not_overflow() {
        let extreme = probe(&source(
            vec![monitor(i64::MIN, i64::MIN, u32::MAX, u32::MAX, Some(1.0))],
            DotaWindowFact::Visible(rect(i64::MIN, i64::MIN, u32::MAX, u32::MAX)),
            ControlWindowFact::Hidden,
        ));
        assert_eq!(extreme.dota_monitor_index, Some(0));

        let other_extreme = probe(&source(
            vec![monitor(i64::MAX, i64::MAX, u32::MAX, u32::MAX, Some(1.0))],
            DotaWindowFact::Visible(rect(i64::MAX, i64::MAX, u32::MAX, u32::MAX)),
            ControlWindowFact::Hidden,
        ));
        assert_eq!(other_extreme.dota_monitor_index, Some(0));
        let full_area = intersection_area(
            &rect(i64::MIN, i64::MIN, u32::MAX, u32::MAX),
            &rect(i64::MIN, i64::MIN, u32::MAX, u32::MAX),
        );
        assert_eq!(full_area, i128::from(u32::MAX) * i128::from(u32::MAX));

        let empty_window = probe(&source(
            vec![monitor(0, 0, 100, 100, Some(1.0))],
            DotaWindowFact::Visible(rect(10, 10, 0, u32::MAX)),
            ControlWindowFact::Hidden,
        ));
        assert_eq!(empty_window.dota_monitor_index, None);
        assert_eq!(empty_window.class, TopologyClass::Unknown);

        let invalid_monitor = probe(&source(
            vec![monitor(0, 0, u32::MAX, 0, Some(1.0))],
            DotaWindowFact::NoVisibleWindow,
            ControlWindowFact::Hidden,
        ));
        assert_eq!(invalid_monitor.class, TopologyClass::Unknown);
        assert!(invalid_monitor.monitor_count.0.is_none());
        assert!(invalid_monitor.monitors.is_empty());
    }

    #[test]
    fn model_topology_uses_null_only_for_a_failed_monitor_query_and_matches_schema(
    ) -> Result<(), Box<dyn Error>> {
        let validator = topology_validator().map_err(std::io::Error::other)?;
        let failed_monitor_query = FakeTopologySource::new()
            .with_monitor_error()
            .with_dota_window(DotaWindowFact::NotRunning)
            .with_control_window(ControlWindowFact::Hidden);
        let mut class_cases = class_sources();
        class_cases.push((failed_monitor_query, TopologyClass::Unknown));

        for (source, expected_class) in class_cases {
            let snapshot = probe(&source);
            assert_eq!(snapshot.class, expected_class);
            let state = TrackerState {
                topology_seq: 1,
                changed_since_run_start: false,
            };
            let topology = TopologyTracker::build_topology(&snapshot, state);
            let serialized = serde_json::to_value(&topology)?;
            if !validator.is_valid(&serialized) {
                return Err(
                    format!("topology schema rejected {expected_class:?}: {serialized}").into(),
                );
            }
            let run = run_with_topology(topology)?;
            if let Err(error) = run.validate() {
                return Err(
                    format!("model validation rejected {expected_class:?}: {error}").into(),
                );
            }
        }

        let failed = probe(&FakeTopologySource::new().with_monitor_error());
        let built = TopologyTracker::build_topology(
            &failed,
            TrackerState {
                topology_seq: 1,
                changed_since_run_start: false,
            },
        );
        assert!(built.monitor_count.0.is_none());
        assert!(built.monitors.is_empty());
        Ok(())
    }
}
