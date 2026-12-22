//! Service-owned observer thread for host facts and trigger watchers.

use super::budget::TriggerRequest;
use super::config::UiEvidenceConfig;
use super::model::{TopologyClass, TriggerKind};
use super::service::{self, HostFactsSource, SubmitResult};
use super::topology::{self, ControlWindowFact, TopologySource};
use super::watchers::{WatcherFacts, Watchers};
use std::collections::BTreeSet;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
pub(crate) const OBSERVER_THREAD_NAME: &str = "lab-ui-evidence-observer";

pub(crate) type ObserverFailureSink = Arc<dyn Fn() + Send + Sync>;
pub(crate) type NowMs = Arc<dyn Fn() -> u64 + Send + Sync>;
pub(crate) type Submitter = Arc<dyn Fn(TriggerRequest) -> SubmitResult + Send + Sync>;

pub(crate) trait WatcherFactsSource: Send + Sync {
    fn read(&self) -> WatcherFacts;
}

struct AdapterFactsSource {
    topology: Arc<dyn TopologySource + Send + Sync>,
    host_facts: Arc<dyn HostFactsSource>,
}

impl AdapterFactsSource {
    fn new(
        topology: Arc<dyn TopologySource + Send + Sync>,
        host_facts: Arc<dyn HostFactsSource>,
    ) -> Self {
        Self {
            topology,
            host_facts,
        }
    }
}

impl WatcherFactsSource for AdapterFactsSource {
    fn read(&self) -> WatcherFacts {
        let snapshot = topology::probe(self.topology.as_ref());
        let control_fact = snapshot.control_window_fact();
        let control_outer = control_fact.and_then(|fact| match fact {
            ControlWindowFact::Visible(rect) => Some(rect.clone()),
            ControlWindowFact::Hidden | ControlWindowFact::Minimized => None,
        });
        let control_visible = control_fact.map(|fact| match fact {
            ControlWindowFact::Visible(_) => true,
            ControlWindowFact::Hidden | ControlWindowFact::Minimized => false,
        });
        let control_monitor_index = snapshot.control_monitor_index;
        let (topology_class, topology_signature) = if snapshot.class == TopologyClass::Unknown {
            (None, None)
        } else {
            (
                Some(snapshot.class.as_str().to_owned()),
                Some(snapshot.signature().to_owned()),
            )
        };

        let host = self.host_facts.host_facts();
        let report = self.host_facts.renderer_report();
        let renderer_report_ever = report.record.is_some();
        let renderer = match (report.age_ms, report.record) {
            (Some(age_ms), Some(record)) => Some((age_ms, record)),
            _ => None,
        };
        WatcherFacts {
            control_outer,
            control_inner_size: host
                .control
                .as_ref()
                .and_then(|control| control.inner_size.clone()),
            control_monitor_index,
            control_visible,
            topology_class,
            topology_signature,
            host_phase: host.phase,
            renderer,
            renderer_report_ever,
        }
    }
}

/// Inputs prepared by the host and started only after the service is installed in its slot.
pub(crate) struct PreparedObserver {
    source: Arc<dyn WatcherFactsSource>,
    enabled_kinds: BTreeSet<TriggerKind>,
}

impl PreparedObserver {
    pub(crate) fn from_service_sources(
        topology: Arc<dyn TopologySource + Send + Sync>,
        host_facts: Arc<dyn HostFactsSource>,
        config: &UiEvidenceConfig,
    ) -> Self {
        let enabled_kinds = [
            TriggerKind::WindowSettled,
            TriggerKind::TopologyChanged,
            TriggerKind::StateDisagreement,
            TriggerKind::RendererSilent,
        ]
        .into_iter()
        .filter(|kind| config.trigger_enabled(*kind))
        .collect();
        Self {
            source: Arc::new(AdapterFactsSource::new(topology, host_facts)),
            enabled_kinds,
        }
    }

    pub(crate) fn start(
        self,
        started_at_ms: u64,
        failure_sink: ObserverFailureSink,
    ) -> Result<ObserverHandle, ObserverStartError> {
        spawn_with(
            self.source,
            self.enabled_kinds,
            started_at_ms,
            Arc::new(super::view_capture::monotonic_ms),
            Arc::new(service::submit),
            failure_sink,
            POLL_INTERVAL,
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ObserverStartError {
    ThreadUnavailable,
}

/// Stored in the service control block. Shutdown interrupts the 250 ms wait and joins the thread
/// before the service worker closes or the process-wide slot can be replaced.
pub(crate) struct ObserverHandle {
    stop_requested: Arc<AtomicBool>,
    submit_gate: Arc<Mutex<()>>,
    wake: Sender<()>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl ObserverHandle {
    fn request_stop(&self) {
        // Linearize stop against a submission already in flight. Once this returns, the thread
        // cannot pass another request to the replaceable service slot.
        let _gate = self
            .submit_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.stop_requested.store(true, Ordering::Release);
        let _ = self.wake.send(());
    }

    pub(crate) fn shutdown(&mut self) {
        self.request_stop();
        let join = self
            .join
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(join) = join {
            let _ = join.join();
        }
    }

    pub(crate) fn shutdown_timeout(&mut self, timeout: Duration) -> bool {
        self.request_stop();
        let deadline = Instant::now().checked_add(timeout);
        let mut slot = self
            .join
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            let Some(join) = slot.as_ref() else {
                return true;
            };
            if join.is_finished() {
                let join = slot
                    .take()
                    .expect("finished observer handle remains present");
                let _ = join.join();
                return true;
            }
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return false;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

fn spawn_with(
    source: Arc<dyn WatcherFactsSource>,
    enabled_kinds: BTreeSet<TriggerKind>,
    started_at_ms: u64,
    now_ms: NowMs,
    submit: Submitter,
    failure_sink: ObserverFailureSink,
    poll_interval: Duration,
) -> Result<ObserverHandle, ObserverStartError> {
    let (wake, receiver) = mpsc::channel();
    let stop_requested = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop_requested);
    let submit_gate = Arc::new(Mutex::new(()));
    let thread_submit_gate = Arc::clone(&submit_gate);
    let join = thread::Builder::new()
        .name(OBSERVER_THREAD_NAME.to_owned())
        .spawn(move || {
            #[cfg(test)]
            let _active = ActiveObserver::new();
            let result = panic::catch_unwind(AssertUnwindSafe(|| {
                run_loop(
                    source,
                    enabled_kinds,
                    started_at_ms,
                    now_ms,
                    submit,
                    receiver,
                    thread_stop,
                    thread_submit_gate,
                    poll_interval,
                );
            }));
            if result.is_err() {
                let _ = panic::catch_unwind(AssertUnwindSafe(|| failure_sink()));
            }
        })
        .map_err(|_| ObserverStartError::ThreadUnavailable)?;
    Ok(ObserverHandle {
        stop_requested,
        submit_gate,
        wake,
        join: Mutex::new(Some(join)),
    })
}

// The loop owns everything the thread needs; a one-use parameter struct would add no clarity.
#[allow(clippy::too_many_arguments)]
fn run_loop(
    source: Arc<dyn WatcherFactsSource>,
    enabled_kinds: BTreeSet<TriggerKind>,
    started_at_ms: u64,
    now_ms: NowMs,
    submit: Submitter,
    receiver: Receiver<()>,
    stop_requested: Arc<AtomicBool>,
    submit_gate: Arc<Mutex<()>>,
    poll_interval: Duration,
) {
    let mut watchers = Watchers::new(started_at_ms);
    loop {
        if stop_requested.load(Ordering::Acquire) {
            return;
        }
        let now = now_ms();
        let facts = source.read();
        if stop_requested.load(Ordering::Acquire) {
            return;
        }
        for request in watchers.tick(now, &facts, &enabled_kinds) {
            let _gate = submit_gate
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if stop_requested.load(Ordering::Acquire) {
                return;
            }
            let _ = submit(request);
        }
        match receiver.recv_timeout(poll_interval) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

#[cfg(test)]
pub(crate) fn start_fake_for_test(
    source: Arc<dyn WatcherFactsSource>,
    enabled_kinds: BTreeSet<TriggerKind>,
    started_at_ms: u64,
    now_ms: NowMs,
    submit: Submitter,
    failure_sink: ObserverFailureSink,
    poll_interval: Duration,
) -> Result<ObserverHandle, ObserverStartError> {
    spawn_with(
        source,
        enabled_kinds,
        started_at_ms,
        now_ms,
        submit,
        failure_sink,
        poll_interval,
    )
}

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) static ACTIVE_OBSERVERS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
struct ActiveObserver;

#[cfg(test)]
impl ActiveObserver {
    fn new() -> Self {
        ACTIVE_OBSERVERS.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

#[cfg(test)]
impl Drop for ActiveObserver {
    fn drop(&mut self) {
        ACTIVE_OBSERVERS.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        start_fake_for_test, ObserverFailureSink, WatcherFactsSource, ACTIVE_OBSERVERS, TEST_LOCK,
    };
    use crate::lab::ui_evidence::model::{TriggerKind, TriggerRecord};
    use crate::lab::ui_evidence::service::SubmitResult;
    use crate::lab::ui_evidence::watchers::WatcherFacts;
    use std::collections::BTreeSet;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    struct FakeFacts {
        facts: WatcherFacts,
        reads: AtomicUsize,
        panic_once: std::sync::atomic::AtomicBool,
    }

    impl WatcherFactsSource for FakeFacts {
        fn read(&self) -> WatcherFacts {
            self.reads.fetch_add(1, Ordering::AcqRel);
            if self.panic_once.swap(false, Ordering::AcqRel) {
                panic!("fact read panic is contained by the observer");
            }
            self.facts.clone()
        }
    }

    fn wait_until(predicate: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if predicate() {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(predicate(), "condition did not become true before deadline");
    }

    #[test]
    fn stop_interrupts_poll_wait_and_prevents_later_triggers() {
        let _test_guard = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let source = Arc::new(FakeFacts {
            facts: WatcherFacts {
                control_visible: Some(true),
                ..WatcherFacts::default()
            },
            reads: AtomicUsize::new(0),
            panic_once: std::sync::atomic::AtomicBool::new(false),
        });
        let now = Arc::new(AtomicU64::new(0));
        let (sender, receiver) = mpsc::channel::<TriggerRecord>();
        let submit = Arc::new(move |request: super::super::budget::TriggerRequest| {
            let _ = sender.send(request.trigger);
            SubmitResult::Accepted
        });
        let failure_count = Arc::new(AtomicUsize::new(0));
        let failure_sink: ObserverFailureSink = {
            let failure_count = Arc::clone(&failure_count);
            Arc::new(move || {
                failure_count.fetch_add(1, Ordering::AcqRel);
            })
        };
        let enabled = BTreeSet::from([TriggerKind::RendererSilent]);
        let mut observer = start_fake_for_test(
            source.clone(),
            enabled,
            0,
            Arc::new({
                let now = Arc::clone(&now);
                move || now.load(Ordering::Acquire)
            }),
            submit,
            failure_sink,
            Duration::from_secs(3),
        )
        .expect("spawn observer");
        wait_until(|| source.reads.load(Ordering::Acquire) > 0);
        assert_eq!(receiver.try_recv().err(), Some(mpsc::TryRecvError::Empty));
        let before_stop_reads = source.reads.load(Ordering::Acquire);
        let stop_started = Instant::now();
        assert!(observer.shutdown_timeout(Duration::from_secs(1)));
        assert!(stop_started.elapsed() < Duration::from_millis(250));
        assert_eq!(ACTIVE_OBSERVERS.load(Ordering::Acquire), 0);
        now.store(20_000, Ordering::Release);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(source.reads.load(Ordering::Acquire), before_stop_reads);
        // The submit closure (and its sender) is dropped with the observer, so the channel may read as
        // disconnected; what matters is that nothing was sent after the stop.
        assert!(receiver.try_recv().is_err());
        assert_eq!(failure_count.load(Ordering::Acquire), 0);
    }

    #[test]
    fn fact_read_panic_is_contained_and_reports_once() {
        let _test_guard = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let source = Arc::new(FakeFacts {
            facts: WatcherFacts::default(),
            reads: AtomicUsize::new(0),
            panic_once: std::sync::atomic::AtomicBool::new(true),
        });
        let failure_count = Arc::new(AtomicUsize::new(0));
        let failure_sink: ObserverFailureSink = {
            let failure_count = Arc::clone(&failure_count);
            Arc::new(move || {
                failure_count.fetch_add(1, Ordering::AcqRel);
            })
        };
        let mut observer = start_fake_for_test(
            source,
            BTreeSet::new(),
            0,
            Arc::new(|| 0),
            Arc::new(|_| SubmitResult::Accepted),
            failure_sink,
            Duration::from_millis(250),
        )
        .expect("spawn observer");
        wait_until(|| failure_count.load(Ordering::Acquire) == 1);
        assert!(observer.shutdown_timeout(Duration::from_secs(1)));
        assert_eq!(failure_count.load(Ordering::Acquire), 1);
        assert_eq!(ACTIVE_OBSERVERS.load(Ordering::Acquire), 0);
    }

    #[test]
    fn two_quick_replace_cycles_join_the_old_observer_before_starting_the_next() {
        let _test_guard = TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for _ in 0..2 {
            let source = Arc::new(FakeFacts {
                facts: WatcherFacts::default(),
                reads: AtomicUsize::new(0),
                panic_once: std::sync::atomic::AtomicBool::new(false),
            });
            let mut observer = start_fake_for_test(
                source.clone(),
                BTreeSet::new(),
                0,
                Arc::new(|| 0),
                Arc::new(|_| SubmitResult::Accepted),
                Arc::new(|| {}),
                Duration::from_secs(3),
            )
            .expect("spawn observer");
            wait_until(|| source.reads.load(Ordering::Acquire) > 0);
            assert_eq!(ACTIVE_OBSERVERS.load(Ordering::Acquire), 1);
            assert!(observer.shutdown_timeout(Duration::from_secs(1)));
            assert_eq!(ACTIVE_OBSERVERS.load(Ordering::Acquire), 0);
        }
    }
}
