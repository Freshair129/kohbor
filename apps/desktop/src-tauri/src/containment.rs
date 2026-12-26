//! Process containment and resource sampling (CORE-002, QUALITY-002, SDD §14).
//!
//! The job is created and the host assigned to it before any WebView or helper
//! process exists; children inherit membership. Breakaway is allowed only while the update
//! installer starts (`set_child_breakaway`), after every service has stopped.

use std::sync::OnceLock;

/// CPU hard cap in 1/100 percent units: 2500 = 25% of total system CPU (about 3 of 12
/// logical CPUs on the reference i7-8700K). Raised from 10% on 2026-11-30 under
/// DEC-RESOURCE-BUDGET-DEFER-20261130: the app's own CPU ceiling is suspended, and this
/// cap remains only as a safety net so the app can never take more than a few cores from
/// the game. Game FPS impact (QUALITY-003) stays the binding limit.
pub const CPU_RATE_HARD_CAP: u32 = 2500;

/// Soft throttle enters at 90% of the hard cap and exits at 80% of it.
pub const THROTTLE_ENTER_PERCENT: f64 = CPU_RATE_HARD_CAP as f64 / 100.0 * 0.9;
pub const THROTTLE_EXIT_PERCENT: f64 = CPU_RATE_HARD_CAP as f64 / 100.0 * 0.8;

/// Operations required to establish the process Job Object containment boundary.
///
/// Configuration is split into its two Win32 operations so setup can preserve
/// their existing failure identifiers (`cpu-rate` and `limits`).
///
/// A step reports only success or failure: the caller maps it to a fixed, safe
/// identifier and must not surface OS error text.
#[allow(clippy::result_unit_err)]
pub trait JobBackend {
    fn create(&mut self) -> Result<(), ()>;
    fn configure_cpu_rate(&mut self) -> Result<(), ()>;
    fn configure_limits(&mut self) -> Result<(), ()>;
    fn assign(&mut self) -> Result<(), ()>;
}

/// Establish containment through a backend, returning the failed setup step.
pub fn establish_with<B: JobBackend>(backend: &mut B) -> Result<(), &'static str> {
    backend.create().map_err(|_| "create")?;
    backend.configure_cpu_rate().map_err(|_| "cpu-rate")?;
    backend.configure_limits().map_err(|_| "limits")?;
    backend.assign().map_err(|_| "assign")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Normalized CPU over the last interval, 0..=100, or None if unavailable.
    pub cpu_percent: Option<f64>,
    /// Sum of full Working Set of job processes, or None if unavailable.
    pub working_set_bytes: Option<u64>,
    pub process_count: Option<u32>,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    struct Job(HANDLE);
    // The job handle is only used for queries after setup; HANDLE is a plain value.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    static JOB: OnceLock<Job> = OnceLock::new();

    #[derive(Default)]
    struct RealBackend {
        job: Option<Job>,
    }

    impl JobBackend for RealBackend {
        fn create(&mut self) -> Result<(), ()> {
            let job = unsafe { CreateJobObjectW(None, PCWSTR::null()).map_err(|_| ())? };
            self.job = Some(Job(job));
            Ok(())
        }

        fn configure_cpu_rate(&mut self) -> Result<(), ()> {
            let job = self.job.as_ref().ok_or(())?.0;
            unsafe {
                let mut rate = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
                    ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE
                        | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
                    ..Default::default()
                };
                rate.Anonymous.CpuRate = CPU_RATE_HARD_CAP;
                SetInformationJobObject(
                    job,
                    JobObjectCpuRateControlInformation,
                    &rate as *const _ as *const c_void,
                    size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
                )
                .map_err(|_| ())?;
            }
            Ok(())
        }

        fn configure_limits(&mut self) -> Result<(), ()> {
            set_limits(
                self.job.as_ref().ok_or(())?.0,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            )
        }

        fn assign(&mut self) -> Result<(), ()> {
            let job = self.job.as_ref().ok_or(())?.0;
            unsafe {
                AssignProcessToJobObject(job, GetCurrentProcess()).map_err(|_| ())?;
            }
            Ok(())
        }
    }

    fn set_limits(job: HANDLE, flags: JOB_OBJECT_LIMIT) -> Result<(), ()> {
        let mut ext = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        ext.BasicLimitInformation.LimitFlags = flags;
        unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &ext as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .map_err(|_| ())
        }
    }

    /// Create, configure and join the job. Must run before the WebView is created.
    pub fn establish() -> Result<(), &'static str> {
        let mut backend = RealBackend::default();
        establish_with(&mut backend)?;
        if let Some(job) = backend.job.take() {
            let _ = JOB.set(job);
        }
        Ok(())
    }

    /// Let new child processes start outside the job (`true`), or contain them again (`false`).
    /// Only for the update installer, which must outlive this process. The kill-on-close limit and
    /// the CPU cap stay, and processes already in the job stay in it.
    #[cfg_attr(not(feature = "updater"), allow(dead_code))]
    pub fn set_child_breakaway(allowed: bool) -> Result<(), ()> {
        let mut flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if allowed {
            flags |= JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        }
        set_limits(job().ok_or(())?, flags)
    }

    fn job() -> Option<HANDLE> {
        JOB.get().map(|j| j.0)
    }

    /// Total user+kernel CPU time of the job in 100 ns units.
    pub fn cpu_time_100ns() -> Option<u64> {
        let job = job()?;
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        unsafe {
            QueryInformationJobObject(
                Some(job),
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut c_void,
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                None,
            )
            .ok()?;
        }
        Some((info.TotalUserTime + info.TotalKernelTime) as u64)
    }

    /// Process IDs currently in the job.
    pub fn process_ids() -> Option<Vec<u32>> {
        let job = job()?;
        // Header (2 x u32) followed by up to 256 ULONG_PTR ids.
        let mut buf = vec![0usize; 2 + 256];
        unsafe {
            QueryInformationJobObject(
                Some(job),
                JobObjectBasicProcessIdList,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * size_of::<usize>()) as u32,
                None,
            )
            .ok()?;
            let list = &*(buf.as_ptr() as *const JOBOBJECT_BASIC_PROCESS_ID_LIST);
            let n = list.NumberOfProcessIdsInList as usize;
            let ids = std::slice::from_raw_parts(list.ProcessIdList.as_ptr(), n);
            Some(ids.iter().map(|id| *id as u32).collect())
        }
    }

    /// Sum of full Working Set for the given processes.
    pub fn working_set(pids: &[u32]) -> Option<u64> {
        let mut total = 0u64;
        for pid in pids {
            unsafe {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, *pid).ok()?;
                let mut pmc = PROCESS_MEMORY_COUNTERS {
                    cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                    ..Default::default()
                };
                let ok = K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb).as_bool();
                let _ = CloseHandle(h);
                if !ok {
                    return None;
                }
                total += pmc.WorkingSetSize as u64;
            }
        }
        Some(total)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn establish() -> Result<(), &'static str> {
        Err("unsupported-platform")
    }
    #[cfg_attr(not(feature = "updater"), allow(dead_code))]
    pub fn set_child_breakaway(_: bool) -> Result<(), ()> {
        Err(())
    }
    pub fn cpu_time_100ns() -> Option<u64> {
        None
    }
    pub fn process_ids() -> Option<Vec<u32>> {
        None
    }
    pub fn working_set(_: &[u32]) -> Option<u64> {
        None
    }
}

pub use imp::establish;
#[cfg(any(feature = "updater", test))]
pub(crate) use imp::set_child_breakaway;

/// Per-second sampler state: normalized CPU from job accounting deltas.
pub struct Sampler {
    last: Option<(std::time::Instant, u64)>,
    logical_cpus: f64,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        Self {
            last: None,
            logical_cpus: cpus as f64,
        }
    }

    pub fn sample(&mut self) -> Sample {
        let now = std::time::Instant::now();
        let cpu_now = imp::cpu_time_100ns();
        let cpu_percent = match (self.last, cpu_now) {
            (Some((t0, c0)), Some(c1)) if c1 >= c0 => {
                let wall_100ns = now.duration_since(t0).as_nanos() as f64 / 100.0;
                (wall_100ns > 0.0).then(|| {
                    ((c1 - c0) as f64 / (wall_100ns * self.logical_cpus) * 100.0).min(100.0)
                })
            }
            _ => None,
        };
        self.last = cpu_now.map(|c| (now, c));
        let pids = imp::process_ids();
        let working_set_bytes = pids.as_deref().and_then(imp::working_set);
        Sample {
            cpu_percent,
            working_set_bytes,
            process_count: pids.map(|p| p.len() as u32),
        }
    }
}

/// Soft throttle with hysteresis (SDD §14): enter at ≥THROTTLE_ENTER_PERCENT or on metric
/// loss; exit after three consecutive samples ≤THROTTLE_EXIT_PERCENT. Memory never throttles.
#[derive(Debug, Default)]
pub struct Throttle {
    pub throttled: bool,
    calm_samples: u8,
}

impl Throttle {
    pub fn update(&mut self, s: &Sample) -> bool {
        // Memory is measured and reported, never limited: no RAM limit exists until the owner sets one (DEC-RESOURCE-BUDGET).
        match s.cpu_percent {
            None => {
                self.throttled = true;
                self.calm_samples = 0;
            }
            Some(c) if c >= THROTTLE_ENTER_PERCENT => {
                self.throttled = true;
                self.calm_samples = 0;
            }
            Some(c) if self.throttled && c <= THROTTLE_EXIT_PERCENT => {
                self.calm_samples += 1;
                if self.calm_samples >= 3 {
                    self.throttled = false;
                    self.calm_samples = 0;
                }
            }
            Some(_) => self.calm_samples = 0,
        }
        self.throttled
    }
}

/// Samples per resource summary line; the sampler runs once per second.
pub const RESOURCE_SUMMARY_SAMPLES: u32 = 30;

/// Diagnostic summary of one window of resource samples. Monitoring only:
/// nothing may admit, throttle or refuse work from it.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceSummary {
    pub samples: u32,
    /// Samples whose CPU metric was unavailable; they are excluded from the CPU figures.
    pub cpu_missing: u32,
    /// Mean of the available CPU samples (percent of total system CPU), or None if none were available.
    pub cpu_mean: Option<f64>,
    pub cpu_max: Option<f64>,
    /// Available samples at or above 95% of the job hard cap (9.5% of total CPU).
    pub near_cap_samples: u32,
    pub throttled_samples: u32,
    pub working_set_mb_max: Option<f64>,
    pub process_count_max: Option<u32>,
}

/// Accumulates one sample per tick and yields a summary every `RESOURCE_SUMMARY_SAMPLES` samples.
#[derive(Debug, Default)]
pub struct ResourceWindow {
    samples: u32,
    cpu_missing: u32,
    cpu_sum: f64,
    cpu_max: Option<f64>,
    near_cap: u32,
    throttled: u32,
    working_set_max: Option<u64>,
    process_count_max: Option<u32>,
}

impl ResourceWindow {
    pub fn push(&mut self, s: &Sample, throttled: bool) -> Option<ResourceSummary> {
        self.samples += 1;
        match s.cpu_percent {
            Some(c) => {
                self.cpu_sum += c;
                self.cpu_max = Some(self.cpu_max.map_or(c, |m| m.max(c)));
                if c >= f64::from(CPU_RATE_HARD_CAP) / 100.0 * 0.95 {
                    self.near_cap += 1;
                }
            }
            None => self.cpu_missing += 1,
        }
        if throttled {
            self.throttled += 1;
        }
        if let Some(w) = s.working_set_bytes {
            self.working_set_max = Some(self.working_set_max.map_or(w, |m| m.max(w)));
        }
        if let Some(p) = s.process_count {
            self.process_count_max = Some(self.process_count_max.map_or(p, |m| m.max(p)));
        }
        if self.samples < RESOURCE_SUMMARY_SAMPLES {
            return None;
        }
        let available = self.samples - self.cpu_missing;
        let summary = ResourceSummary {
            samples: self.samples,
            cpu_missing: self.cpu_missing,
            cpu_mean: (available > 0).then(|| self.cpu_sum / f64::from(available)),
            cpu_max: self.cpu_max,
            near_cap_samples: self.near_cap,
            throttled_samples: self.throttled,
            working_set_mb_max: self.working_set_max.map(|w| w as f64 / (1024.0 * 1024.0)),
            process_count_max: self.process_count_max,
        };
        *self = Self::default();
        Some(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_window_summarizes_every_30_samples_and_keeps_missing_cpu_unknown() {
        const NEAR: f64 = CPU_RATE_HARD_CAP as f64 / 100.0 * 0.96;
        let mut w = ResourceWindow::default();
        for i in 0..29 {
            let cpu = if i == 0 {
                None
            } else {
                Some(if i == 1 { NEAR } else { 2.0 })
            };
            let sample = Sample {
                cpu_percent: cpu,
                working_set_bytes: Some(if i == 5 {
                    300 * 1024 * 1024
                } else {
                    1024 * 1024
                }),
                process_count: Some(if i == 7 { 9 } else { 4 }),
            };
            assert_eq!(w.push(&sample, i < 3), None);
        }
        let last = Sample {
            cpu_percent: Some(2.0),
            working_set_bytes: None,
            process_count: None,
        };
        let summary = w.push(&last, false).expect("30th sample closes the window");
        assert_eq!(summary.samples, 30);
        assert_eq!(summary.cpu_missing, 1);
        let mean = summary.cpu_mean.unwrap();
        assert!((mean - (NEAR + 2.0 * 28.0) / 29.0).abs() < 1e-9);
        assert_eq!(summary.cpu_max, Some(NEAR));
        assert_eq!(summary.near_cap_samples, 1);
        assert_eq!(summary.throttled_samples, 3);
        assert_eq!(summary.working_set_mb_max, Some(300.0));
        assert_eq!(summary.process_count_max, Some(9));

        let mut empty = ResourceWindow::default();
        let none = Sample {
            cpu_percent: None,
            working_set_bytes: None,
            process_count: None,
        };
        let mut out = None;
        for _ in 0..30 {
            out = empty.push(&none, true);
        }
        let out = out.expect("window closes without metrics");
        assert_eq!(
            (out.cpu_mean, out.cpu_max, out.cpu_missing),
            (None, None, 30)
        );
        assert_eq!(out.working_set_mb_max, None);
        assert_eq!(
            w.push(&last, false),
            None,
            "the window restarts after a summary"
        );
    }

    fn s(cpu: Option<f64>, mem: u64) -> Sample {
        Sample {
            cpu_percent: cpu,
            working_set_bytes: Some(mem),
            process_count: Some(1),
        }
    }

    #[test]
    fn throttle_enters_at_90pct_of_cap_and_needs_three_calm_samples_to_exit() {
        let (enter, exit) = (THROTTLE_ENTER_PERCENT, THROTTLE_EXIT_PERCENT);
        assert!((enter - 22.5).abs() < 1e-9 && (exit - 20.0).abs() < 1e-9);
        let mut t = Throttle::default();
        assert!(!t.update(&s(Some(enter - 0.1), 1)));
        assert!(t.update(&s(Some(enter), 1)));
        assert!(t.update(&s(Some(exit), 1)));
        assert!(t.update(&s(Some(exit - 1.0), 1)));
        assert!(
            t.update(&s(Some(exit + 0.5), 1)),
            "above the exit threshold resets the calm count"
        );
        assert!(t.update(&s(Some(1.0), 1)));
        assert!(t.update(&s(Some(1.0), 1)));
        assert!(!t.update(&s(Some(1.0), 1)));
    }

    #[test]
    fn metric_loss_throttles_and_memory_alone_never_does() {
        let mut t = Throttle::default();
        assert!(t.update(&s(None, 1)));
        let mut t = Throttle::default();
        assert!(
            !t.update(&s(Some(1.0), u64::MAX)),
            "no memory limit exists: a large Working Set must not throttle"
        );
    }
}

#[cfg(all(test, windows))]
mod breakaway_tests {
    use super::{establish, set_child_breakaway};
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    const OUTPUT_ENV: &str = "KOHBOR_TEST_JOB_OWNER_OUTPUT";

    fn start_child() -> u32 {
        Command::new("ping.exe")
            .args(["-n", "60", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
            .id()
    }

    /// Whether the process ends within `wait`.
    fn ends_within(pid: u32, wait: Duration) -> bool {
        // SAFETY: the handle is closed below.
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
                return true;
            };
            let result = WaitForSingleObject(process, wait.as_millis() as u32);
            let _ = CloseHandle(process);
            result != WAIT_TIMEOUT
        }
    }

    fn end(pid: u32) {
        // SAFETY: the handle is closed below; the pid is a child that this test started.
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(process, 0);
                let _ = CloseHandle(process);
            }
        }
    }

    /// Not a check of its own: the process that the test below starts. It joins the real job, so
    /// the test runner never does.
    #[test]
    fn job_owner_process() {
        let Some(output) = std::env::var_os(OUTPUT_ENV) else {
            return;
        };
        establish().unwrap();
        let before = start_child();
        set_child_breakaway(true).unwrap();
        let allowed = start_child();
        set_child_breakaway(false).unwrap();
        let after = start_child();
        std::fs::write(Path::new(&output), format!("{before} {allowed} {after}")).unwrap();
        // The process end closes the only job handle, as it does when the installer has started.
        std::process::exit(0);
    }

    #[test]
    fn only_a_child_started_during_breakaway_survives_the_app() {
        let output =
            std::env::temp_dir().join(format!("kohbor-breakaway-{}.txt", std::process::id()));
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "containment::breakaway_tests::job_owner_process",
                "--test-threads=1",
            ])
            .env(OUTPUT_ENV, &output)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        let pids = std::fs::read_to_string(&output).expect("the job owner started its children");
        let _ = std::fs::remove_file(&output);
        let pids: Vec<u32> = pids.split(' ').map(|pid| pid.parse().unwrap()).collect();

        let started = Instant::now();
        let before_ended = ends_within(pids[0], Duration::from_secs(10));
        let after_ended = ends_within(pids[2], Duration::from_secs(10));
        let allowed_ended = ends_within(pids[1], Duration::from_secs(1));
        let elapsed = started.elapsed();
        pids.iter().copied().for_each(end);

        assert!(status.success());
        assert!(elapsed < Duration::from_secs(30), "ping itself had ended");
        assert!(before_ended, "a child started before must end with the app");
        assert!(!allowed_ended, "the installer must outlive the app");
        assert!(after_ended, "containment must return after a failed start");
    }
}
