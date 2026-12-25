//! Decides when the main thread has stopped answering. Pure: the caller supplies the clock.

/// Windows shows "Not Responding" after about five seconds.
pub(crate) const THRESHOLD_MS: u64 = 5_000;
pub(crate) const STILL_MS: u64 = 30_000;
pub(crate) const INTERVAL_MS: u64 = 1_000;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Report {
    Unresponsive { blocked_ms: u64 },
    StillUnresponsive { blocked_ms: u64 },
    Recovered { blocked_ms: u64 },
}

#[derive(Default)]
pub(crate) struct Watch {
    last_beat_ms: u64,
    last_observe_ms: u64,
    /// Reports made for the current silence, and the beat it started from.
    reports: u8,
    silent_since_ms: u64,
}

impl Watch {
    pub(crate) fn beat(&mut self, now_ms: u64) {
        self.last_beat_ms = now_ms;
    }

    pub(crate) fn observe(&mut self, now_ms: u64) -> Option<Report> {
        // The watching thread itself slept far past its interval: the computer was suspended.
        let gap = now_ms.saturating_sub(self.last_observe_ms);
        self.last_observe_ms = now_ms;
        if gap > THRESHOLD_MS {
            self.last_beat_ms = now_ms;
            self.reports = 0;
            return None;
        }
        if self.reports > 0 && self.last_beat_ms != self.silent_since_ms {
            self.reports = 0;
            return Some(Report::Recovered {
                blocked_ms: self.last_beat_ms - self.silent_since_ms,
            });
        }
        let blocked_ms = now_ms.saturating_sub(self.last_beat_ms);
        if self.reports == 0 && blocked_ms >= THRESHOLD_MS {
            self.reports = 1;
            self.silent_since_ms = self.last_beat_ms;
            return Some(Report::Unresponsive { blocked_ms });
        }
        if self.reports == 1 && blocked_ms >= STILL_MS {
            self.reports = 2;
            return Some(Report::StillUnresponsive { blocked_ms });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(watch: &mut Watch, from: u64, to: u64) -> Vec<Report> {
        (from..=to)
            .step_by(INTERVAL_MS as usize)
            .filter_map(|now| watch.observe(now))
            .collect()
    }

    #[test]
    fn a_blocked_thread_is_reported_at_5s_and_30s_only() {
        let mut watch = Watch::default();
        watch.beat(0);
        assert_eq!(run(&mut watch, 1_000, 4_000), vec![]);
        assert_eq!(
            run(&mut watch, 5_000, 60_000),
            vec![
                Report::Unresponsive { blocked_ms: 5_000 },
                Report::StillUnresponsive { blocked_ms: 30_000 }
            ]
        );
    }

    #[test]
    fn recovery_is_reported_once_and_arms_the_watch_again() {
        let mut watch = Watch::default();
        watch.beat(0);
        run(&mut watch, 1_000, 7_000);
        watch.beat(7_500);
        assert_eq!(
            watch.observe(8_000),
            Some(Report::Recovered { blocked_ms: 7_500 })
        );
        assert_eq!(watch.observe(9_000), None);
        assert_eq!(
            run(&mut watch, 10_000, 13_000),
            vec![Report::Unresponsive { blocked_ms: 5_500 }]
        );
    }

    #[test]
    fn a_suspended_computer_is_not_a_hang() {
        let mut watch = Watch::default();
        watch.beat(0);
        watch.observe(1_000);
        assert_eq!(watch.observe(3_600_000), None);
        assert_eq!(watch.observe(3_601_000), None);
    }
}
