//! Frame pacing and rate helpers of the capture host (deadline waiter, duration and rate windows,
//! display limiter, latest-value slot, retry backoff). Moved out of `capture_host.rs` unchanged.

use super::*;

pub(super) fn display_ready(last_sent: Option<Instant>, now: Instant, interval: Duration) -> bool {
    last_sent.is_none_or(|last| {
        now.saturating_duration_since(last)
            .as_nanos()
            .saturating_mul(10)
            >= interval.as_nanos().saturating_mul(9)
    })
}

pub(super) fn next_deadline(previous: Instant, now: Instant, period: Duration) -> Instant {
    if period.is_zero() {
        return now;
    }
    let Some(candidate) = previous.checked_add(period) else {
        return now;
    };
    if candidate > now {
        return candidate;
    }
    let period_nanos = period.as_nanos();
    let elapsed_nanos = now.saturating_duration_since(previous).as_nanos();
    let steps = elapsed_nanos / period_nanos + 1;
    let advanced_nanos = steps.saturating_mul(period_nanos);
    let seconds = u64::try_from(advanced_nanos / 1_000_000_000).unwrap_or(u64::MAX);
    let subsecond = (advanced_nanos % 1_000_000_000) as u32;
    previous
        .checked_add(Duration::new(seconds, subsecond))
        .unwrap_or(now)
}

pub(super) struct DeadlineWaiter {
    #[cfg(windows)]
    pub(super) timer: Option<windows::Win32::Foundation::HANDLE>,
}

impl DeadlineWaiter {
    pub(super) fn new() -> Self {
        #[cfg(windows)]
        {
            use windows::Win32::System::Threading::{
                CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
            };
            let timer = unsafe {
                CreateWaitableTimerExW(
                    None,
                    windows::core::PCWSTR::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
            }
            .ok();
            Self { timer }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    pub(super) fn wait_until(&mut self, deadline: Instant) {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let remaining = deadline.saturating_duration_since(now);
        #[cfg(windows)]
        if let Some(timer) = self.timer {
            use windows::Win32::System::Threading::{
                SetWaitableTimer, WaitForSingleObject, INFINITE,
            };
            if remaining > PACER_SPIN_TAIL {
                let wait = remaining.saturating_sub(PACER_SPIN_TAIL);
                let due_ticks = wait.as_nanos().saturating_add(99) / 100;
                if let Ok(due_ticks) = i64::try_from(due_ticks) {
                    let due_time = -due_ticks;
                    if unsafe { SetWaitableTimer(timer, &due_time, 0, None, None, false) }.is_ok() {
                        let _ = unsafe { WaitForSingleObject(timer, INFINITE) };
                        spin_until(deadline);
                        return;
                    }
                }
            }
        }
        if remaining > PACER_SPIN_TAIL {
            thread::sleep(remaining.saturating_sub(PACER_SPIN_TAIL));
        }
        spin_until(deadline);
    }
}

#[cfg(windows)]
impl Drop for DeadlineWaiter {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(timer) };
        }
    }
}

pub(super) fn spin_until(deadline: Instant) {
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

#[derive(Default)]
pub(super) struct DurationWindow {
    pub(super) samples: VecDeque<(Instant, Duration)>,
}

impl DurationWindow {
    pub(super) fn record(&mut self, at: Instant, duration: Duration) {
        self.samples.push_back((at, duration));
        self.prune(at);
    }

    pub(super) fn mean_ms(&mut self, now: Instant) -> Option<f64> {
        self.prune(now);
        if self.samples.is_empty() {
            return None;
        }
        let total_ms = self
            .samples
            .iter()
            .map(|(_, duration)| duration.as_secs_f64() * 1000.0)
            .sum::<f64>();
        Some(total_ms / self.samples.len() as f64)
    }

    pub(super) fn max_ms(&mut self, now: Instant) -> Option<f64> {
        self.prune(now);
        self.samples
            .iter()
            .map(|(_, duration)| duration.as_secs_f64() * 1000.0)
            .reduce(f64::max)
    }

    fn prune(&mut self, now: Instant) {
        while self
            .samples
            .front()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) > Duration::from_secs(1))
        {
            self.samples.pop_front();
        }
    }
}

/// Capacity-one overwrite slot shared by the display and analysis consumers.
pub(super) struct LatestValue<T> {
    pub(super) value: Mutex<Option<Arc<T>>>,
}

impl<T> LatestValue<T> {
    pub(super) fn new() -> Self {
        Self {
            value: Mutex::new(None),
        }
    }

    pub(super) fn replace(&self, value: T) {
        *lock(&self.value) = Some(Arc::new(value));
    }

    pub(super) fn read(&self) -> Option<Arc<T>> {
        lock(&self.value).clone()
    }

    pub(super) fn clear(&self) {
        *lock(&self.value) = None;
    }
}

#[derive(Default)]
pub(super) struct RateWindow {
    began: Option<Instant>,
    pub(super) samples: VecDeque<Instant>,
}

impl RateWindow {
    pub(super) fn start(&mut self, at: Instant) {
        self.began = Some(at);
    }

    pub(super) fn record(&mut self, at: Instant) {
        if self.began.is_none() {
            self.began = Some(at);
        }
        self.samples.push_back(at);
        self.prune(at);
    }

    pub(super) fn rate(&mut self, now: Instant) -> Option<u32> {
        if self
            .began
            .is_none_or(|began| now.saturating_duration_since(began) < RESOURCE_INTERVAL)
        {
            return None;
        }
        self.prune(now);
        u32::try_from(self.samples.len()).ok()
    }

    fn prune(&mut self, now: Instant) {
        while self
            .samples
            .front()
            .is_some_and(|sample| now.saturating_duration_since(*sample) > RESOURCE_INTERVAL)
        {
            self.samples.pop_front();
        }
    }
}

#[derive(Default)]
pub(super) struct DisplayLimiter {
    interval: Duration,
    max_per_second: u32,
    next_send_at: Option<Instant>,
    pub(super) last_sequence: Option<u64>,
    pub(super) sent_rate: RateWindow,
    pub(super) sent_total: u64,
}

impl DisplayLimiter {
    pub(super) fn new(started_at: Instant) -> Self {
        Self {
            // The limiter's test/default interval is 30 fps. Runtime cycles set the configured
            // interval from CaptureConfig before publishing.
            interval: DISPLAY_INTERVAL,
            max_per_second: 30,
            next_send_at: None,
            last_sequence: None,
            sent_total: 0,
            sent_rate: RateWindow {
                began: Some(started_at),
                samples: VecDeque::new(),
            },
        }
    }

    pub(super) fn can_send(&mut self, now: Instant, sequence: u64, crop_visible: bool) -> bool {
        self.sent_rate.prune(now);
        crop_visible
            && self.last_sequence != Some(sequence)
            && self.sent_rate.samples.len() < self.max_per_second as usize
            && display_ready(
                self.next_send_at
                    .and_then(|due| due.checked_sub(self.interval)),
                now,
                self.interval,
            )
    }

    pub(super) fn set_interval(&mut self, interval: Duration) {
        if interval != self.interval {
            self.next_send_at = None;
        }
        self.interval = interval;
        let interval_nanos = interval.as_nanos().max(1);
        self.max_per_second =
            u32::try_from(1_000_000_000_u128.saturating_add(interval_nanos - 1) / interval_nanos)
                .unwrap_or(u32::MAX)
                .max(1);
    }

    pub(super) fn record_sent(&mut self, now: Instant, sequence: u64) {
        // Preserve the send schedule across late wakes. Measuring from the last actual
        // send would reject the following on-time frame after a coarse Windows wake.
        self.next_send_at = Some(self.next_send_at.map_or(now + self.interval, |due| {
            next_deadline(due, now + self.interval / 10, self.interval)
        }));
        self.last_sequence = Some(sequence);
        self.sent_total = self.sent_total.saturating_add(1);
        self.sent_rate.record(now);
    }
}

#[derive(Default)]
pub(super) struct RetryBackoff {
    pub(super) next: Option<Duration>,
}

impl RetryBackoff {
    pub(super) fn delay(&mut self) -> Duration {
        let delay = self.next.unwrap_or(RETRY_INITIAL);
        self.next = Some(delay.saturating_mul(2).min(RETRY_MAX).max(RETRY_INITIAL));
        delay
    }

    pub(super) fn reset(&mut self) {
        self.next = None;
    }
}
