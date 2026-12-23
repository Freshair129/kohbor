//! The worker thread and the non-blocking hand-over from the intake thread.
//!
//! `tap` runs on the latency-sensitive intake thread under the `Shared` mutex: it only clones the
//! payload and offers it to a bounded queue. Redaction, serialisation and file I/O happen on the worker.

use super::config;
use super::recorder::{used_bytes, Limits, Recorder, Settings, Snapshot, FOOTER_RESERVE};
use kohbor_gsi::admission::{Outcome, UnsupportedReason};
use kohbor_gsi::Phase;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// About 12 seconds at the game's fastest rate (one payload each 0.1 s).
const QUEUE_CAPACITY: usize = 128;
const TICK: Duration = Duration::from_secs(1);
const STOP_TIMEOUT: Duration = Duration::from_secs(3);

/// `(unix_ms, monotonic_ms)`.
pub(crate) type Clock = Arc<dyn Fn() -> (u64, u64) + Send + Sync>;

pub(crate) struct Packet {
    pub(crate) body: Value,
    pub(crate) match_id: Option<String>,
    pub(crate) phase: Phase,
    pub(crate) unix_ms: u64,
    pub(crate) mono_ms: u64,
}

pub(crate) enum Message {
    Packet(Box<Packet>),
    Left {
        unix_ms: u64,
    },
    /// A payload that is neither recorded nor the end of a game (a game state this build does not know).
    Alive {
        unix_ms: u64,
        mono_ms: u64,
    },
    Wake,
}

#[derive(Clone)]
pub(crate) struct Sink {
    tx: SyncSender<Message>,
    drops: Arc<AtomicU64>,
    clock: Clock,
}

impl Sink {
    pub(crate) fn new(tx: SyncSender<Message>, drops: Arc<AtomicU64>, clock: Clock) -> Self {
        Self { tx, drops, clock }
    }

    pub(crate) fn offer(&self, body: &Value, outcome: &Outcome) {
        let (unix_ms, mono_ms) = (self.clock)();
        let message = match outcome {
            Outcome::Admitted(admitted) => {
                let packet = Message::Packet(Box::new(Packet {
                    body: body.clone(),
                    match_id: admitted.match_id.clone(),
                    phase: admitted.phase,
                    unix_ms,
                    mono_ms,
                }));
                if self.tx.try_send(packet).is_err() {
                    self.drops.fetch_add(1, Ordering::Relaxed);
                }
                return;
            }
            Outcome::NotPlaying
            | Outcome::Unsupported(UnsupportedReason::Spectating | UnsupportedReason::CustomGame) => {
                Message::Left { unix_ms }
            }
            Outcome::Unsupported(UnsupportedReason::UnknownGameState) => {
                Message::Alive { unix_ms, mono_ms }
            }
            Outcome::Rejected(_) => return,
        };
        // Not a packet, so not a drop. The game repeats these every second.
        let _ = self.tx.try_send(message);
    }
}

struct Stop {
    reason: &'static str,
    unix_ms: u64,
}

struct Shared {
    stop: Mutex<Option<Stop>>,
    snapshot: Mutex<Snapshot>,
}

pub(crate) struct Service {
    sink: Sink,
    shared: Arc<Shared>,
    done: Mutex<Receiver<()>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `None`, with nothing created, unless `lab_env` (KOHBOR_LAB=1) and the saved switch are both on.
pub(crate) fn start_if_enabled(
    data_dir: &Path,
    lab_env: bool,
    settings: Settings,
    clock: Clock,
) -> Result<Option<Service>, &'static str> {
    if !lab_env || !config::load(data_dir).enabled {
        return Ok(None);
    }
    Service::spawn(config::root(data_dir), settings, clock).map(Some)
}

impl Service {
    fn spawn(root: PathBuf, settings: Settings, clock: Clock) -> Result<Self, &'static str> {
        let (tx, rx) = mpsc::sync_channel(QUEUE_CAPACITY);
        let (done_tx, done) = mpsc::channel();
        let drops = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(Shared {
            stop: Mutex::new(None),
            snapshot: Mutex::new(Snapshot::default()),
        });
        let worker_shared = Arc::clone(&shared);
        let worker_drops = Arc::clone(&drops);
        let worker_clock = Arc::clone(&clock);
        std::thread::Builder::new()
            .name("lab-match-recorder".into())
            .spawn(move || {
                settings.kohbor_build();
                let recorder = Recorder::new(root, settings, worker_drops);
                run(recorder, &rx, &worker_shared, &worker_clock);
                let _ = done_tx.send(());
            })
            .map_err(|_| "MATCH_RECORDER_START_FAILED")?;
        Ok(Self {
            sink: Sink::new(tx, drops, clock),
            shared,
            done: Mutex::new(done),
        })
    }

    pub(crate) fn sink(&self) -> Sink {
        self.sink.clone()
    }

    fn snapshot(&self) -> Snapshot {
        lock(&self.shared.snapshot).clone()
    }

    /// Ask the worker to write the footer and end. `false` if it did not answer in time.
    pub(crate) fn stop(&self, reason: &'static str, unix_ms: u64) -> bool {
        *lock(&self.shared.stop) = Some(Stop { reason, unix_ms });
        // A full queue already keeps the worker busy; it checks the request after every message.
        let _ = self.sink.tx.try_send(Message::Wake);
        lock(&self.done).recv_timeout(STOP_TIMEOUT).is_ok()
    }
}

fn run(mut recorder: Recorder, rx: &Receiver<Message>, shared: &Shared, clock: &Clock) {
    loop {
        match rx.recv_timeout(TICK) {
            Ok(message) => recorder.handle(message),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let stop = lock(&shared.stop).take();
        if let Some(stop) = stop {
            // The intake no longer offers to this queue; keep what it already accepted.
            for _ in 0..QUEUE_CAPACITY {
                match rx.try_recv() {
                    Ok(message) => recorder.handle(message),
                    Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
                }
            }
            recorder.stop(stop.reason, stop.unix_ms);
            *lock(&shared.snapshot) = recorder.snapshot();
            return;
        }
        recorder.tick(clock().1);
        *lock(&shared.snapshot) = recorder.snapshot();
    }
}

/// The running recorder, if any. `SINK` is separate so the intake never waits for a status read.
static SINK: Mutex<Option<Sink>> = Mutex::new(None);
static SERVICE: Mutex<Option<Service>> = Mutex::new(None);

/// Called by the intake for every payload that was not rejected. Never blocks.
pub(crate) fn tap(body: &Value, outcome: &Outcome) {
    let Ok(sink) = SINK.try_lock() else {
        return;
    };
    if let Some(sink) = sink.as_ref() {
        sink.offer(body, outcome);
    }
}

/// Start or stop the process-wide recorder so it matches the gate. Safe to call again.
pub(crate) fn apply(
    data_dir: &Path,
    lab_env: bool,
    settings: Settings,
    clock: Clock,
) -> Result<(), &'static str> {
    let mut service = lock(&SERVICE);
    let wanted = lab_env && config::load(data_dir).enabled;
    if !wanted {
        stop_locked(&mut service, "recorder_disabled", clock().0);
        return Ok(());
    }
    if service.is_none() {
        let started = start_if_enabled(data_dir, lab_env, settings, clock)?;
        *lock(&SINK) = started.as_ref().map(Service::sink);
        *service = started;
    }
    Ok(())
}

fn stop_locked(service: &mut Option<Service>, reason: &'static str, unix_ms: u64) {
    *lock(&SINK) = None;
    if let Some(running) = service.take() {
        if !running.stop(reason, unix_ms) {
            crate::log_warn!(
                "lab",
                "match_recorder_stop_timeout",
                "match recorder did not stop in time"
            );
        }
    }
}

/// Application exit: write the footer of the recording in progress, waiting at most a few seconds.
pub(crate) fn shutdown() {
    stop_locked(&mut lock(&SERVICE), "app_exit", crate::util::unix_ms());
}

/// The reply of `lab_match_recorder_status`. No path and no payload content.
pub(crate) fn status_value(data_dir: &Path) -> Value {
    let load = config::load(data_dir);
    let limits = Limits::default();
    let (running, snapshot) = match lock(&SERVICE).as_ref() {
        Some(service) => (true, service.snapshot()),
        None => (false, Snapshot::default()),
    };
    let total = snapshot
        .total_bytes
        .or_else(|| used_bytes(&config::root(data_dir)).ok());
    let cap_reached = snapshot.cap_reached
        || total.is_some_and(|total| total.saturating_add(FOOTER_RESERVE) >= limits.total);
    json!({
        "enabled": load.enabled,
        "running": running,
        "configProblem": load.problem,
        "runId": snapshot.run_id,
        "recording": snapshot.recording,
        "totalBytes": total,
        "perRecordingCapBytes": limits.per_recording,
        "totalCapBytes": limits.total,
        "capReached": cap_reached,
        "packetsDropped": snapshot.packets_dropped,
        "blocked": snapshot.blocked,
        "lastStopReason": snapshot.last_stop_reason,
        "lastError": snapshot.last_error,
    })
}
