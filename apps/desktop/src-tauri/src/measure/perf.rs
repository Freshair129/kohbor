//! The `perf_session` sampler (MEASURE-002): median and p95 of app CPU, RAM, frame time and detection
//! latency over one app run, which is the "per app open" the consent text names.
//!
//! What the two timing values mean here is written in `docs/data/measure-health-events.json`. Samples are
//! taken only while the purpose is on and never leave memory; what is stored is the summary, so a run that
//! ends by exit, crash or kill is still reported at the next start.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use kohbor_measure::Stat;
use serde_json::{json, Value};

/// A series keeps at most this many samples; when full it halves itself and takes every other one from then on.
const CAP: usize = 20_000;
/// Fewer samples than this do not make a median or a p95: no event.
const MIN_SAMPLES: usize = 30;

struct Series {
    values: Vec<f32>,
    stride: u32,
    skipped: u32,
}

impl Series {
    const fn new() -> Self {
        Self {
            values: Vec::new(),
            stride: 1,
            skipped: 0,
        }
    }

    fn push(&mut self, value: f64) {
        if !value.is_finite() || value < 0.0 {
            return;
        }
        self.skipped += 1;
        if self.skipped < self.stride {
            return;
        }
        self.skipped = 0;
        if self.values.len() >= CAP {
            let mut index = 0_usize;
            self.values.retain(|_| {
                index += 1;
                index % 2 == 1
            });
            self.stride = self.stride.saturating_mul(2);
        }
        self.values.push(value as f32);
    }

    /// Nearest-rank median and p95, clamped to the closed list's upper bound.
    fn stat(&self, max: f64) -> Option<Stat> {
        if self.values.len() < MIN_SAMPLES {
            return None;
        }
        let mut sorted = self.values.clone();
        sorted.sort_by(f32::total_cmp);
        let rank = |percent: usize| {
            let index = (sorted.len() * percent).div_ceil(100).saturating_sub(1);
            f64::from(sorted[index]).min(max)
        };
        Some(Stat {
            median: rank(50),
            p95: rank(95),
        })
    }
}

/// The four values of one run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Summary {
    pub(super) cpu_pct: Stat,
    pub(super) ram_mb: Stat,
    pub(super) frame_ms: Stat,
    pub(super) detect_ms: Stat,
}

impl Summary {
    pub(super) fn to_json(self, app_version: &str) -> String {
        let stat = |s: Stat| json!([s.median, s.p95]);
        json!({
            "app_version": app_version,
            "cpu_pct": stat(self.cpu_pct),
            "ram_mb": stat(self.ram_mb),
            "frame_ms": stat(self.frame_ms),
            "detect_ms": stat(self.detect_ms),
        })
        .to_string()
    }

    /// The stored summary and the version that measured it; `None` when the file is not one.
    pub(super) fn from_json(text: &str) -> Option<(Self, String)> {
        let value: Value = serde_json::from_str(text).ok()?;
        let stat = |key: &str| {
            Some(Stat {
                median: value.get(key)?.get(0)?.as_f64()?,
                p95: value.get(key)?.get(1)?.as_f64()?,
            })
        };
        let summary = Self {
            cpu_pct: stat("cpu_pct")?,
            ram_mb: stat("ram_mb")?,
            frame_ms: stat("frame_ms")?,
            detect_ms: stat("detect_ms")?,
        };
        Some((summary, value.get("app_version")?.as_str()?.to_owned()))
    }
}

pub(super) struct Collector {
    cpu_pct: Series,
    ram_mb: Series,
    frame_ms: Series,
    detect_ms: Series,
}

impl Collector {
    pub(super) const fn new() -> Self {
        Self {
            cpu_pct: Series::new(),
            ram_mb: Series::new(),
            frame_ms: Series::new(),
            detect_ms: Series::new(),
        }
    }

    pub(super) fn resource(&mut self, cpu_pct: Option<f64>, working_set_bytes: Option<u64>) {
        if let Some(cpu) = cpu_pct {
            self.cpu_pct.push(cpu);
        }
        if let Some(bytes) = working_set_bytes {
            self.ram_mb.push(bytes as f64 / 1_048_576.0);
        }
    }

    pub(super) fn frame(&mut self, ms: f64) {
        self.frame_ms.push(ms);
    }

    pub(super) fn detect(&mut self, ms: f64) {
        self.detect_ms.push(ms);
    }

    /// `None` until all four have enough samples: a value nobody measured is not filled in.
    pub(super) fn summary(&self) -> Option<Summary> {
        Some(Summary {
            cpu_pct: self.cpu_pct.stat(1000.0)?,
            ram_mb: self.ram_mb.stat(262_144.0)?,
            frame_ms: self.frame_ms.stat(10_000.0)?,
            detect_ms: self.detect_ms.stat(60_000.0)?,
        })
    }
}

/// Follows consent: off means nothing is sampled.
static SAMPLING: AtomicBool = AtomicBool::new(false);
static RUN: Mutex<Collector> = Mutex::new(Collector::new());

fn run() -> MutexGuard<'static, Collector> {
    crate::util::lock(&RUN)
}

/// Switching off also forgets what was sampled.
pub(super) fn set_sampling(on: bool) {
    if !on {
        *run() = Collector::new();
    }
    SAMPLING.store(on, Ordering::Release);
}

fn record(sample: impl FnOnce(&mut Collector)) {
    if SAMPLING.load(Ordering::Acquire) {
        sample(&mut run());
    }
}

pub(super) fn summary() -> Option<Summary> {
    run().summary()
}

/// One reading of the app's own job (the resource sampler, once a second).
pub(crate) fn resource(cpu_pct: Option<f64>, working_set_bytes: Option<u64>) {
    record(|run| run.resource(cpu_pct, working_set_bytes));
}

/// The duration of one capture cycle that delivered a frame.
pub(crate) fn frame(ms: f64) {
    record(|run| run.frame(ms));
}

/// From the start of a capture cycle to the minimap detection result of the frame it delivered.
pub(crate) fn detect(ms: f64) {
    record(|run| run.detect(ms));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(count: u32) -> Collector {
        let mut collector = Collector::new();
        for i in 1..=count {
            let v = f64::from(i);
            collector.resource(Some(v), Some(u64::from(i) * 1_048_576));
            collector.frame(v);
            collector.detect(v);
        }
        collector
    }

    #[test]
    fn median_and_p95_are_nearest_rank() {
        let summary = filled(100).summary().unwrap();
        for stat in [summary.cpu_pct, summary.ram_mb, summary.frame_ms] {
            assert_eq!(
                stat,
                Stat {
                    median: 50.0,
                    p95: 95.0
                }
            );
        }
    }

    #[test]
    fn a_missing_or_thin_series_gives_no_summary() {
        assert_eq!(filled(29).summary(), None);
        let mut no_detection = Collector::new();
        for _ in 0..100 {
            no_detection.resource(Some(1.0), Some(1));
            no_detection.frame(1.0);
        }
        assert_eq!(no_detection.summary(), None);
    }

    #[test]
    fn a_full_series_stays_bounded_and_keeps_its_shape() {
        let mut series = Series::new();
        for i in 0..200_000_u32 {
            series.push(f64::from(i % 100));
            assert!(series.values.len() <= CAP);
        }
        series.push(f64::NAN);
        series.push(-1.0);
        let stat = series.stat(1000.0).unwrap();
        assert!((40.0..=60.0).contains(&stat.median), "{stat:?}");
        assert!((90.0..=99.0).contains(&stat.p95), "{stat:?}");
    }

    #[test]
    fn the_stored_summary_round_trips() {
        let summary = filled(40).summary().unwrap();
        let (again, version) = Summary::from_json(&summary.to_json("0.4.0-alpha.7")).unwrap();
        assert_eq!((again, version.as_str()), (summary, "0.4.0-alpha.7"));
        assert!(Summary::from_json("{}").is_none());
    }
}
