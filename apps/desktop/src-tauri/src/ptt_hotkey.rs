//! VOICE-002 push-to-talk hotkey (default Ctrl+Alt+V), the sibling of `show_hotkey`.
//!
//! PM decision, not owner-confirmed: key release is found by polling `GetAsyncKeyState` after a
//! `WM_HOTKEY` (plan option A, docs in F:\kohbor-coord\reports\voice-host-wiring-plan-20261204.md
//! section 1). There is no keyboard hook, no raw input and no read of any other process: a hook
//! looks like input-capture software next to an online game. The key is registered with
//! `RegisterHotKey` + `MOD_NOREPEAT`; the same message thread polls the chord keys every 10 ms
//! until one of them is up, the 15 s cap is reached or the registration is stopped.
//!
//! Release rule (PM decision under the same delegation): the turn ends when ANY key of the chord
//! (a modifier or the main key) is up. UNVERIFIED: `GetAsyncKeyState` may read "up" while an
//! elevated window has focus (UIPI); the owner native test must cover Dota running elevated.
//!
//! NOTES (kept as comments so nothing outside this slice is touched):
//! - TODO(S1 merge): `kohbor-voice` is not yet a dependency of this crate when this slice was
//!   written, so `PttEdge` carries its own millisecond timestamps and `MIN_HOLD_MS` /
//!   `MAX_HOLD_MS` below repeat the crate's `turn::MIN_HOLD_MS` / `MAX_HOLD_MS` (250 / 15 000).
//!   Once the dependency exists, convert `PttEdge` to `TurnMachine::press/release` calls in the
//!   voice worker (S4) and add a test that feeds 249 / 250 ms edges through `TurnMachine`.
//! - Wired in the host slice: `ptt_hotkey_get/set` commands, `AppState.ptt_hotkey`, edges go to
//!   `voice::host::VoiceHost::edge_sink`, `stop_for_exit` runs in the exit sequence. Default off:
//!   nothing is registered with Windows until the user enables it.
//! - The `PTT_HOTKEY_*` codes are not in `contracts/error-catalog.json` (integration owner).
#![allow(dead_code)]

use crate::command_error::{CommandError, CommandResult};
use crate::hotkeys::StartFailure;
use crate::show_hotkey::{Binding, SharedBinding, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) type Millis = u64;

/// VOICE-003: minimum hold 250 ms (held 249 ms is too short, 250 ms is accepted).
pub(crate) const MIN_HOLD_MS: Millis = 250;
/// VOICE-003: capture cap 15 s.
pub(crate) const MAX_HOLD_MS: Millis = 15_000;
/// Poll period for the key state after a `WM_HOTKEY`.
pub(crate) const POLL_INTERVAL_MS: Millis = 10;

const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_LWIN: u32 = 0x5B;

// ---------------------------------------------------------------------------------------------
// Edges, hold rule, polling.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReleaseCause {
    /// A key of the chord was seen up.
    KeyUp,
    /// The 15 s cap was reached while the key was still down.
    CapReached,
    /// The registration was stopped (remap, disable, exit) while the key was down.
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PttEdge {
    Press {
        at: Millis,
    },
    Release {
        at: Millis,
        held_ms: Millis,
        cause: ReleaseCause,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HoldVerdict {
    TooShort,
    Accepted,
}

impl HoldVerdict {
    pub(crate) fn of(held_ms: Millis) -> Self {
        if held_ms < MIN_HOLD_MS {
            Self::TooShort
        } else {
            Self::Accepted
        }
    }
}

/// Reads whether a virtual key is physically down.
pub(crate) trait KeyState {
    fn is_down(&mut self, vk: u32) -> bool;
}

/// Injected time so tests never sleep.
pub(crate) trait Clock {
    fn now_ms(&self) -> Millis;
    fn sleep_ms(&self, ms: Millis);
}

/// The virtual keys that make up a chord: its modifiers and its main key.
pub(crate) fn chord_keys(binding: Binding) -> Vec<u32> {
    let mut keys = Vec::new();
    for (bit, vk) in [
        (MOD_CONTROL, VK_CONTROL),
        (MOD_ALT, VK_MENU),
        (MOD_SHIFT, VK_SHIFT),
        (MOD_WIN, VK_LWIN),
    ] {
        if binding.modifiers() & bit != 0 {
            keys.push(vk);
        }
    }
    keys.push(binding.key());
    keys
}

/// Runs on the hotkey thread right after a `WM_HOTKEY`: emits Press, polls until the chord is
/// released, the cap is reached or `stop` turns true, then emits exactly one Release.
pub(crate) fn track_hold<K: KeyState, C: Clock>(
    binding: Binding,
    keys: &mut K,
    clock: &C,
    poll_ms: Millis,
    stop: &dyn Fn() -> bool,
    emit: &dyn Fn(PttEdge),
) {
    let chord = chord_keys(binding);
    let started = clock.now_ms();
    emit(PttEdge::Press { at: started });
    loop {
        clock.sleep_ms(poll_ms);
        let now = clock.now_ms();
        let held_ms = now.saturating_sub(started);
        let cause = if chord.iter().any(|vk| !keys.is_down(*vk)) {
            Some(ReleaseCause::KeyUp)
        } else if held_ms >= MAX_HOLD_MS {
            Some(ReleaseCause::CapReached)
        } else if stop() {
            Some(ReleaseCause::Stopped)
        } else {
            None
        };
        if let Some(cause) = cause {
            emit(PttEdge::Release {
                at: now,
                held_ms,
                cause,
            });
            return;
        }
    }
}

/// Tracks whether a turn is in progress so a remap cannot lose a release edge.
#[derive(Default)]
pub(crate) struct TurnGate {
    held: AtomicBool,
    busy: AtomicBool,
}

pub(crate) type EdgeSink = Arc<dyn Fn(PttEdge) + Send + Sync + 'static>;

impl TurnGate {
    /// The voice worker (S4) marks the pipeline busy from press until it is idle again.
    pub(crate) fn set_busy(&self, busy: bool) {
        self.busy.store(busy, Ordering::SeqCst);
    }

    pub(crate) fn is_idle(&self) -> bool {
        !self.held.load(Ordering::SeqCst) && !self.busy.load(Ordering::SeqCst)
    }

    /// Update the gate from each edge, then forward it unchanged.
    pub(crate) fn wrap(self: &Arc<Self>, sink: EdgeSink) -> EdgeSink {
        let gate = self.clone();
        Arc::new(move |edge| {
            match edge {
                PttEdge::Press { .. } => gate.held.store(true, Ordering::SeqCst),
                PttEdge::Release { .. } => gate.held.store(false, Ordering::SeqCst),
            }
            sink(edge);
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Binding rules (cross-reservation with the show-app hotkey).

/// Parse push-to-talk text: its own default is allowed, the show-app key (`peer`), Alt+M, Ctrl+Alt+S
/// and Alt+F4 are refused. Error codes carry the `PTT_HOTKEY_` prefix.
pub(crate) fn parse_binding(text: &str, peer: Option<Binding>) -> Result<Binding, String> {
    Binding::parse_for(text, Some(Binding::PTT_DEFAULT), peer).map_err(|error| {
        let code = error.code();
        format!(
            "PTT_HOTKEY_{}",
            code.strip_prefix("SHOW_HOTKEY_").unwrap_or(code)
        )
    })
}

// ---------------------------------------------------------------------------------------------
// Preferences: `ptt-hotkey.json` in the data directory.

const SCHEMA_VERSION: u8 = 1;
pub(crate) const FILE_NAME: &str = "ptt-hotkey.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PttPrefs {
    pub(crate) enabled: bool,
    pub(crate) binding: Binding,
}

impl Default for PttPrefs {
    /// Off by default like every voice setting; the default key is Ctrl+Alt+V.
    fn default() -> Self {
        Self {
            enabled: false,
            binding: Binding::PTT_DEFAULT,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredPttPrefs {
    schema_version: u8,
    enabled: bool,
    binding: String,
}

pub(crate) fn parse_prefs_or_default(bytes: &[u8]) -> PttPrefs {
    let Ok(stored) = serde_json::from_slice::<StoredPttPrefs>(bytes) else {
        return PttPrefs::default();
    };
    if stored.schema_version != SCHEMA_VERSION {
        return PttPrefs::default();
    }
    // The peer key is not known while reading; the Service re-checks at start.
    let Ok(binding) = parse_binding(&stored.binding, None) else {
        return PttPrefs::default();
    };
    PttPrefs {
        enabled: stored.enabled,
        binding,
    }
}

pub(crate) fn encode_prefs(prefs: &PttPrefs) -> Vec<u8> {
    serde_json::to_vec(&StoredPttPrefs {
        schema_version: SCHEMA_VERSION,
        enabled: prefs.enabled,
        binding: prefs.binding.label(),
    })
    .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Registration with transactional replacement.

pub(crate) trait Registrar: Send {
    type Handle: Send;
    fn register(
        &mut self,
        binding: Binding,
        on_edge: EdgeSink,
    ) -> Result<Self::Handle, StartFailure>;
    fn unregister(&mut self, handle: Self::Handle);
}

pub(crate) struct Controller<R: Registrar> {
    registrar: R,
    active: Option<(Binding, R::Handle)>,
}

impl<R: Registrar> Controller<R> {
    pub(crate) fn new(registrar: R) -> Self {
        Self {
            registrar,
            active: None,
        }
    }

    pub(crate) fn registered(&self) -> Option<Binding> {
        self.active.as_ref().map(|(binding, _)| *binding)
    }

    /// Register the new key before the old one is released; on failure the old one stays.
    pub(crate) fn apply(
        &mut self,
        enabled: bool,
        binding: Binding,
        on_edge: EdgeSink,
    ) -> Result<(), StartFailure> {
        if !enabled {
            if let Some((_, handle)) = self.active.take() {
                self.registrar.unregister(handle);
            }
            return Ok(());
        }
        if self.registered() == Some(binding) {
            return Ok(());
        }
        let handle = self.registrar.register(binding, on_edge)?;
        if let Some((_, old)) = self.active.replace((binding, handle)) {
            self.registrar.unregister(old);
        }
        Ok(())
    }
}

impl<R: Registrar> Drop for Controller<R> {
    fn drop(&mut self) {
        if let Some((_, handle)) = self.active.take() {
            self.registrar.unregister(handle);
        }
    }
}

/// The Win32 registrar: `RegisterHotKey` on its own message thread plus key-state polling.
#[derive(Default)]
pub(crate) struct NativeRegistrar;

pub(crate) struct NativeHandle {
    #[cfg(windows)]
    worker: std::thread::JoinHandle<()>,
    #[cfg(windows)]
    thread_id: u32,
    #[cfg(windows)]
    stop: Arc<AtomicBool>,
}

#[cfg(windows)]
struct NativeKeys;

#[cfg(windows)]
impl KeyState for NativeKeys {
    fn is_down(&mut self, vk: u32) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        // The high bit of the returned i16 is "currently down".
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }
}

#[cfg(windows)]
struct SystemClock(std::time::Instant);

#[cfg(windows)]
impl Clock for SystemClock {
    fn now_ms(&self) -> Millis {
        self.0.elapsed().as_millis() as Millis
    }
    fn sleep_ms(&self, ms: Millis) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

impl Registrar for NativeRegistrar {
    type Handle = NativeHandle;

    #[cfg(windows)]
    fn register(
        &mut self,
        binding: Binding,
        on_edge: EdgeSink,
    ) -> Result<NativeHandle, StartFailure> {
        use std::sync::mpsc;
        use windows::Win32::Foundation::GetLastError;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetMessageW, PeekMessageW, MSG, PM_NOREMOVE, WM_HOTKEY,
        };

        const HOTKEY_ID: i32 = 1;
        const MOD_NOREPEAT: u32 = 0x4000;
        let (startup_tx, startup_rx) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let worker = std::thread::Builder::new()
            .name("ptt-hotkey".to_owned())
            .spawn(move || unsafe {
                let thread_id = GetCurrentThreadId();
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let modifiers = HOT_KEY_MODIFIERS(binding.modifiers() | MOD_NOREPEAT);
                if let Err(error) = RegisterHotKey(None, HOTKEY_ID, modifiers, binding.key()) {
                    let last = GetLastError().0;
                    let code = if last != 0 {
                        last
                    } else {
                        (error.code().0 as u32) & 0xffff
                    };
                    let _ = startup_tx.send(Err(code));
                    return;
                }
                if startup_tx.send(Ok(thread_id)).is_err() {
                    let _ = UnregisterHotKey(None, HOTKEY_ID);
                    return;
                }
                let clock = SystemClock(std::time::Instant::now());
                let mut keys = NativeKeys;
                loop {
                    if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                        break;
                    }
                    if message.message == WM_HOTKEY && message.wParam.0 as i32 == HOTKEY_ID {
                        let lparam = message.lParam.0 as u32;
                        if binding.matches(lparam & 0xffff, (lparam >> 16) & 0xffff) {
                            track_hold(
                                binding,
                                &mut keys,
                                &clock,
                                POLL_INTERVAL_MS,
                                &|| thread_stop.load(Ordering::SeqCst),
                                &|edge| on_edge(edge),
                            );
                        }
                    }
                }
                let _ = UnregisterHotKey(None, HOTKEY_ID);
            })
            .map_err(StartFailure::Thread)?;
        match startup_rx.recv() {
            Ok(Ok(thread_id)) => Ok(NativeHandle {
                worker,
                thread_id,
                stop,
            }),
            Ok(Err(code)) => {
                let _ = worker.join();
                Err(StartFailure::Registration(code))
            }
            Err(_) => {
                let _ = worker.join();
                Err(StartFailure::Thread(std::io::Error::other(
                    "push-to-talk hotkey thread ended before registration completed",
                )))
            }
        }
    }

    #[cfg(not(windows))]
    fn register(
        &mut self,
        _binding: Binding,
        _on_edge: EdgeSink,
    ) -> Result<NativeHandle, StartFailure> {
        Err(StartFailure::Thread(std::io::Error::other(
            "global hotkeys need Windows",
        )))
    }

    fn unregister(&mut self, handle: NativeHandle) {
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            handle.stop.store(true, Ordering::SeqCst);
            unsafe {
                let _ = PostThreadMessageW(handle.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            let _ = handle.worker.join();
        }
        #[cfg(not(windows))]
        let _ = handle;
    }
}

// ---------------------------------------------------------------------------------------------
// Service.

/// The renderer contract for a future `ptt_hotkey_get` / `ptt_hotkey_set`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PttHotkeyReply {
    pub(crate) enabled: bool,
    pub(crate) binding: String,
    pub(crate) registered: bool,
    pub(crate) error_code: Option<String>,
}

pub(crate) struct Service<R: Registrar = NativeRegistrar> {
    own_key: SharedBinding,
    peer_key: Mutex<Option<SharedBinding>>,
    path: Option<PathBuf>,
    prefs: Mutex<PttPrefs>,
    controller: Mutex<Controller<R>>,
    last_error: Mutex<Option<String>>,
    gate: Arc<TurnGate>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn failure_code(failure: &StartFailure) -> String {
    match failure {
        StartFailure::Registration(code) => format!("PTT_HOTKEY_REGISTER_FAILED:{code}"),
        StartFailure::Thread(_) => "PTT_HOTKEY_THREAD_START_FAILED".to_owned(),
    }
}

impl Service<NativeRegistrar> {
    pub(crate) fn open(data_dir: &Path) -> Self {
        let path = data_dir.join(FILE_NAME);
        let prefs = fs::read(&path)
            .map(|bytes| parse_prefs_or_default(&bytes))
            .unwrap_or_default();
        Self::with(Some(path), prefs, NativeRegistrar)
    }
}

impl<R: Registrar> Service<R> {
    pub(crate) fn with(path: Option<PathBuf>, prefs: PttPrefs, registrar: R) -> Self {
        Self {
            own_key: Arc::new(Mutex::new(Some(prefs.binding))),
            peer_key: Mutex::new(None),
            path,
            prefs: Mutex::new(prefs),
            controller: Mutex::new(Controller::new(registrar)),
            last_error: Mutex::new(None),
            gate: Arc::new(TurnGate::default()),
        }
    }

    pub(crate) fn gate(&self) -> Arc<TurnGate> {
        self.gate.clone()
    }

    /// The cell holding this hotkey's current key, for the show-app service to watch.
    pub(crate) fn own_key(&self) -> SharedBinding {
        self.own_key.clone()
    }

    /// Refuse whatever key the show-app hotkey currently holds (read live on every change).
    pub(crate) fn watch_peer(&self, peer: SharedBinding) {
        *lock(&self.peer_key) = Some(peer);
    }

    fn peer_binding(&self) -> Option<Binding> {
        let cell = lock(&self.peer_key).clone()?;
        let value = *lock(&cell);
        value
    }

    pub(crate) fn reply(&self) -> PttHotkeyReply {
        let prefs = *lock(&self.prefs);
        let registered = lock(&self.controller).registered() == Some(prefs.binding);
        PttHotkeyReply {
            enabled: prefs.enabled,
            binding: prefs.binding.label(),
            registered: prefs.enabled && registered,
            error_code: lock(&self.last_error).clone(),
        }
    }

    /// Register the stored preference at start-up. A stored key that now collides with the
    /// show-app key falls back to the default; a failure is kept for the Settings reply.
    pub(crate) fn start(&self, sink: EdgeSink) -> PttHotkeyReply {
        let mut prefs = lock(&self.prefs);
        if self.peer_binding() == Some(prefs.binding) {
            prefs.binding = Binding::PTT_DEFAULT;
            *lock(&self.own_key) = Some(prefs.binding);
        }
        let current = *prefs;
        drop(prefs);
        let result =
            lock(&self.controller).apply(current.enabled, current.binding, self.gate.wrap(sink));
        *lock(&self.last_error) = result.as_ref().err().map(failure_code);
        self.reply()
    }

    /// Transactional change; refused with `PTT_HOTKEY_TURN_ACTIVE` while a turn is held or the
    /// pipeline is busy (the release edge of the old key must not be lost).
    pub(crate) fn set(
        &self,
        enabled: bool,
        binding_text: &str,
        sink: EdgeSink,
    ) -> Result<PttHotkeyReply, String> {
        if !self.gate.is_idle() {
            return Err("PTT_HOTKEY_TURN_ACTIVE".to_owned());
        }
        let binding = parse_binding(binding_text, self.peer_binding())?;
        let mut prefs = lock(&self.prefs);
        let previous = *prefs;
        let next = PttPrefs { enabled, binding };
        let mut controller = lock(&self.controller);
        let on_edge = self.gate.wrap(sink);
        if let Err(failure) = controller.apply(enabled, binding, on_edge.clone()) {
            let code = failure_code(&failure);
            *lock(&self.last_error) = Some(code.clone());
            return Err(code);
        }
        if next != previous {
            if let Err(code) = self.save(&next) {
                let _ = controller.apply(previous.enabled, previous.binding, on_edge);
                return Err(code);
            }
        }
        *prefs = next;
        *lock(&self.own_key) = Some(binding);
        *lock(&self.last_error) = None;
        drop(controller);
        drop(prefs);
        Ok(self.reply())
    }

    /// Release the Windows registration at exit (a held key emits its Release first). The stored
    /// preference is left untouched.
    pub(crate) fn stop_for_exit(&self) {
        let sink: EdgeSink = Arc::new(|_| {});
        let _ = lock(&self.controller).apply(false, Binding::PTT_DEFAULT, sink);
    }

    fn save(&self, prefs: &PttPrefs) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        crate::atomic::write(path, &encode_prefs(prefs))
            .map_err(|_| "PTT_HOTKEY_PREFS_WRITE_FAILED".to_owned())
    }
}

/// Register the stored preference during setup. Default off: nothing is registered with
/// Windows unless the user turned push-to-talk on (`ptt_hotkey_set`).
pub(crate) fn start(app: &tauri::AppHandle) {
    use tauri::Manager;
    let state = app.state::<crate::AppState>();
    let reply = state.ptt_hotkey.start(state.voice.edge_sink());
    if let Some(code) = &reply.error_code {
        crate::log_warn!(
            "app",
            "ptt_hotkey_register_failed",
            "push-to-talk hotkey registration failed",
            code = code.clone()
        );
    }
}

#[tauri::command(async)]
pub(crate) fn ptt_hotkey_get(
    webview: tauri::Webview,
    state: tauri::State<'_, crate::AppState>,
) -> CommandResult<PttHotkeyReply> {
    crate::commands::require_control(&webview)?;
    Ok(state.ptt_hotkey.reply())
}

#[tauri::command(async)]
pub(crate) fn ptt_hotkey_set(
    webview: tauri::Webview,
    state: tauri::State<'_, crate::AppState>,
    enabled: bool,
    binding: String,
) -> CommandResult<PttHotkeyReply> {
    crate::commands::require_control(&webview)?;
    state
        .ptt_hotkey
        .set(enabled, &binding, state.voice.edge_sink())
        .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show_hotkey::{Registrar as ShowRegistrar, Service as ShowService, ShellPrefs};
    use std::sync::atomic::AtomicU64;

    // ---- fakes -------------------------------------------------------------------------------

    fn sink() -> (EdgeSink, Arc<Mutex<Vec<PttEdge>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let inner = log.clone();
        (Arc::new(move |edge| lock(&inner).push(edge)), log)
    }

    /// Keys in `taken` fail as if another program held them; `edges` keeps each live callback.
    #[derive(Default)]
    struct FakeRegistrar {
        taken: Vec<Binding>,
        live: Arc<Mutex<Vec<Binding>>>,
        edges: Arc<Mutex<Vec<(Binding, EdgeSink)>>>,
    }

    impl Registrar for FakeRegistrar {
        type Handle = Binding;
        fn register(
            &mut self,
            binding: Binding,
            on_edge: EdgeSink,
        ) -> Result<Binding, StartFailure> {
            if self.taken.contains(&binding) {
                return Err(StartFailure::Registration(1409));
            }
            lock(&self.live).push(binding);
            lock(&self.edges).push((binding, on_edge));
            Ok(binding)
        }
        fn unregister(&mut self, handle: Binding) {
            lock(&self.live).retain(|b| *b != handle);
            lock(&self.edges).retain(|(b, _)| *b != handle);
        }
    }

    struct Fixture {
        service: Service<FakeRegistrar>,
        live: Arc<Mutex<Vec<Binding>>>,
        edges: Arc<Mutex<Vec<(Binding, EdgeSink)>>>,
    }

    fn fixture(taken: &[&str], enabled: bool) -> Fixture {
        let live = Arc::new(Mutex::new(Vec::new()));
        let edges = Arc::new(Mutex::new(Vec::new()));
        let registrar = FakeRegistrar {
            taken: taken
                .iter()
                .map(|t| Binding::parse_for(t, Some(Binding::PTT_DEFAULT), None).unwrap())
                .collect(),
            live: live.clone(),
            edges: edges.clone(),
        };
        let prefs = PttPrefs {
            enabled,
            binding: Binding::PTT_DEFAULT,
        };
        Fixture {
            service: Service::with(None, prefs, registrar),
            live,
            edges,
        }
    }

    fn b(text: &str) -> Binding {
        Binding::parse(text).unwrap()
    }

    struct FakeClock(Arc<AtomicU64>);
    impl Clock for FakeClock {
        fn now_ms(&self) -> Millis {
            self.0.load(Ordering::SeqCst)
        }
        fn sleep_ms(&self, ms: Millis) {
            self.0.fetch_add(ms, Ordering::SeqCst);
        }
    }

    /// A key is down until its `up_at` time; keys without an entry stay down.
    struct FakeKeys {
        now: Arc<AtomicU64>,
        up_at: Vec<(u32, Millis)>,
    }
    impl KeyState for FakeKeys {
        fn is_down(&mut self, vk: u32) -> bool {
            let now = self.now.load(Ordering::SeqCst);
            self.up_at
                .iter()
                .find(|(key, _)| *key == vk)
                .is_none_or(|(_, up)| now < *up)
        }
    }

    fn run_hold(up_at: &[(u32, Millis)], poll_ms: Millis, stop_at: Option<Millis>) -> Vec<PttEdge> {
        let now = Arc::new(AtomicU64::new(1_000));
        let clock = FakeClock(now.clone());
        let mut keys = FakeKeys {
            now: now.clone(),
            up_at: up_at.iter().map(|(k, t)| (*k, 1_000 + t)).collect(),
        };
        let (edge_sink, log) = sink();
        let stop_clock = now.clone();
        track_hold(
            Binding::PTT_DEFAULT,
            &mut keys,
            &clock,
            poll_ms,
            &move || stop_at.is_some_and(|t| stop_clock.load(Ordering::SeqCst) >= 1_000 + t),
            &|edge| edge_sink(edge),
        );
        let edges = lock(&log).clone();
        edges
    }

    const V: u32 = 0x56;

    // ---- remap -------------------------------------------------------------------------------

    #[test]
    fn start_registers_the_default_when_enabled() {
        let f = fixture(&[], true);
        let (s, _) = sink();
        let reply = f.service.start(s);
        assert!(reply.registered && reply.error_code.is_none());
        assert_eq!(reply.binding, "Ctrl+Alt+V");
        assert_eq!(*lock(&f.live), vec![Binding::PTT_DEFAULT]);
    }

    #[test]
    fn default_is_off_until_the_owner_enables_it() {
        let prefs = PttPrefs::default();
        assert!(!prefs.enabled);
        let f = fixture(&[], false);
        let (s, _) = sink();
        let reply = f.service.start(s);
        assert!(!reply.registered);
        assert!(lock(&f.live).is_empty());
    }

    #[test]
    fn start_failure_is_reported_not_hidden() {
        let f = fixture(&["Ctrl+Alt+V"], true);
        let (s, _) = sink();
        let reply = f.service.start(s);
        assert!(!reply.registered);
        assert_eq!(
            reply.error_code.as_deref(),
            Some("PTT_HOTKEY_REGISTER_FAILED:1409")
        );
    }

    #[test]
    fn remap_replaces_the_old_key_after_the_new_one_registers() {
        let f = fixture(&[], true);
        let (s, _) = sink();
        f.service.start(s.clone());
        let reply = f.service.set(true, "Ctrl+Shift+F9", s).unwrap();
        assert_eq!(reply.binding, "Ctrl+Shift+F9");
        assert_eq!(*lock(&f.live), vec![b("Ctrl+Shift+F9")]);
    }

    #[test]
    fn ptt_accepts_ctrl_space_saves_it_and_can_switch_back_to_default() {
        let dir = std::env::temp_dir().join(format!("ptt-space-prefs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE_NAME);
        let prefs = PttPrefs {
            enabled: true,
            binding: Binding::PTT_DEFAULT,
        };
        let live = Arc::new(Mutex::new(Vec::new()));
        let edges = Arc::new(Mutex::new(Vec::new()));
        let service = Service::with(
            Some(path.clone()),
            prefs,
            FakeRegistrar {
                live: live.clone(),
                edges,
                ..FakeRegistrar::default()
            },
        );
        let (s, _) = sink();
        service.start(s.clone());

        let reply = service.set(true, "Ctrl+Space", s.clone()).unwrap();
        assert_eq!(reply.binding, "Ctrl+Space");
        assert!(reply.registered);
        assert_eq!(*lock(&live), vec![b("Ctrl+Space")]);
        assert_eq!(
            parse_prefs_or_default(&fs::read(&path).unwrap()).binding,
            b("Ctrl+Space")
        );

        let reply = service.set(true, "Ctrl+Alt+V", s).unwrap();
        assert_eq!(reply.binding, "Ctrl+Alt+V");
        assert!(reply.registered);
        assert_eq!(*lock(&live), vec![Binding::PTT_DEFAULT]);
        assert_eq!(
            parse_prefs_or_default(&fs::read(&path).unwrap()).binding,
            Binding::PTT_DEFAULT
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn taken_ctrl_space_keeps_the_old_key_registered_and_persisted() {
        let dir = std::env::temp_dir().join(format!("ptt-space-taken-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE_NAME);
        let previous = PttPrefs {
            enabled: true,
            binding: Binding::PTT_DEFAULT,
        };
        fs::write(&path, encode_prefs(&previous)).unwrap();
        let live = Arc::new(Mutex::new(Vec::new()));
        let edges = Arc::new(Mutex::new(Vec::new()));
        let service = Service::with(
            Some(path.clone()),
            previous,
            FakeRegistrar {
                taken: vec![b("Ctrl+Space")],
                live: live.clone(),
                edges,
            },
        );
        let (s, _) = sink();
        assert!(service.start(s.clone()).registered);

        assert_eq!(
            service.set(true, "Ctrl+Space", s).unwrap_err(),
            "PTT_HOTKEY_REGISTER_FAILED:1409"
        );
        let reply = service.reply();
        assert_eq!(reply.binding, "Ctrl+Alt+V");
        assert!(
            reply.registered,
            "only the previous Ctrl+Alt+V remains registered"
        );
        assert_eq!(
            reply.error_code.as_deref(),
            Some("PTT_HOTKEY_REGISTER_FAILED:1409")
        );
        assert_eq!(*lock(&live), vec![Binding::PTT_DEFAULT]);
        assert_eq!(parse_prefs_or_default(&fs::read(&path).unwrap()), previous);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_remap_keeps_the_old_key_working() {
        let f = fixture(&["Ctrl+Shift+F9"], true);
        let (s, _) = sink();
        f.service.start(s.clone());
        let result = f.service.set(true, "Ctrl+Shift+F9", s);
        assert_eq!(result.unwrap_err(), "PTT_HOTKEY_REGISTER_FAILED:1409");
        assert_eq!(*lock(&f.live), vec![Binding::PTT_DEFAULT]);
        let reply = f.service.reply();
        assert_eq!(reply.binding, "Ctrl+Alt+V");
        assert!(reply.registered);
        assert_eq!(
            reply.error_code.as_deref(),
            Some("PTT_HOTKEY_REGISTER_FAILED:1409")
        );
    }

    #[test]
    fn bad_text_changes_nothing() {
        let f = fixture(&[], true);
        let (s, _) = sink();
        f.service.start(s.clone());
        assert_eq!(
            f.service.set(true, "Ctrl+Tab", s).unwrap_err(),
            "PTT_HOTKEY_UNSUPPORTED_KEY"
        );
        assert_eq!(*lock(&f.live), vec![Binding::PTT_DEFAULT]);
    }

    #[test]
    fn remap_is_refused_while_the_key_is_held_and_after_release_it_works() {
        let f = fixture(&[], true);
        let (s, _) = sink();
        f.service.start(s.clone());
        let edge = lock(&f.edges)[0].1.clone();
        edge(PttEdge::Press { at: 10 });
        assert_eq!(
            f.service.set(true, "Ctrl+Shift+F9", s.clone()).unwrap_err(),
            "PTT_HOTKEY_TURN_ACTIVE"
        );
        assert_eq!(
            f.service.set(false, "Ctrl+Alt+V", s.clone()).unwrap_err(),
            "PTT_HOTKEY_TURN_ACTIVE"
        );
        assert_eq!(*lock(&f.live), vec![Binding::PTT_DEFAULT]);
        edge(PttEdge::Release {
            at: 400,
            held_ms: 390,
            cause: ReleaseCause::KeyUp,
        });
        f.service.set(true, "Ctrl+Shift+F9", s).unwrap();
        assert_eq!(*lock(&f.live), vec![b("Ctrl+Shift+F9")]);
    }

    #[test]
    fn remap_is_refused_while_the_pipeline_is_busy() {
        let f = fixture(&[], true);
        let (s, _) = sink();
        f.service.start(s.clone());
        f.service.gate().set_busy(true);
        assert_eq!(
            f.service.set(true, "Ctrl+Shift+F9", s.clone()).unwrap_err(),
            "PTT_HOTKEY_TURN_ACTIVE"
        );
        f.service.gate().set_busy(false);
        assert!(f.service.set(true, "Ctrl+Shift+F9", s).is_ok());
    }

    #[test]
    fn failed_save_puts_the_previous_registration_back() {
        let dir = std::env::temp_dir().join(format!("ptt-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // The path is a directory, so the atomic write fails.
        fs::create_dir_all(dir.join(FILE_NAME)).unwrap();
        let live = Arc::new(Mutex::new(Vec::new()));
        let registrar = FakeRegistrar {
            live: live.clone(),
            ..FakeRegistrar::default()
        };
        let prefs = PttPrefs {
            enabled: true,
            binding: Binding::PTT_DEFAULT,
        };
        let service = Service::with(Some(dir.join(FILE_NAME)), prefs, registrar);
        let (s, _) = sink();
        service.start(s.clone());
        assert_eq!(
            service.set(true, "Ctrl+Shift+F9", s).unwrap_err(),
            "PTT_HOTKEY_PREFS_WRITE_FAILED"
        );
        assert_eq!(*lock(&live), vec![Binding::PTT_DEFAULT]);
        assert_eq!(service.reply().binding, "Ctrl+Alt+V");
        let _ = fs::remove_dir_all(&dir);
    }

    // ---- cross-reservation -------------------------------------------------------------------

    #[derive(Default)]
    struct ShowFake;
    impl ShowRegistrar for ShowFake {
        type Handle = ();
        fn register(
            &mut self,
            _binding: Binding,
            _on_press: Arc<dyn Fn() + Send + Sync + 'static>,
        ) -> Result<(), StartFailure> {
            Ok(())
        }
        fn unregister(&mut self, _handle: ()) {}
    }

    fn pair() -> (ShowService<ShowFake>, Service<FakeRegistrar>) {
        let show = ShowService::with(None, ShellPrefs::default(), ShowFake);
        let ptt = Service::with(
            None,
            PttPrefs {
                enabled: true,
                binding: Binding::PTT_DEFAULT,
            },
            FakeRegistrar::default(),
        );
        show.watch_peer(ptt.own_key());
        ptt.watch_peer(show.own_key());
        (show, ptt)
    }

    #[test]
    fn show_hotkey_rejects_the_ptt_key_and_ptt_rejects_the_show_key() {
        let (show, ptt) = pair();
        let (s, _) = sink();
        let noop: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        // Default PTT key stays reserved for show-app (static list), whatever the peer says.
        assert_eq!(
            show.set(true, "Ctrl+Alt+V", noop.clone()).unwrap_err(),
            "SHOW_HOTKEY_RESERVED"
        );
        // PTT remapped to a new key: show-app must refuse that key too.
        ptt.set(true, "Ctrl+Shift+F9", s.clone()).unwrap();
        assert_eq!(
            show.set(true, "Ctrl+Shift+F9", noop.clone()).unwrap_err(),
            "SHOW_HOTKEY_RESERVED_BY_OTHER"
        );
        // And the other direction: PTT refuses the current show-app key.
        assert_eq!(
            ptt.set(true, "Ctrl+Alt+X", s.clone()).unwrap_err(),
            "PTT_HOTKEY_RESERVED_BY_OTHER"
        );
        show.set(true, "Ctrl+Shift+F10", noop).unwrap();
        assert_eq!(
            ptt.set(true, "Ctrl+Shift+F10", s).unwrap_err(),
            "PTT_HOTKEY_RESERVED_BY_OTHER"
        );
    }

    #[test]
    fn ctrl_space_is_cross_reserved_for_show_and_ptt_and_released_keys_are_free() {
        let (show, ptt) = pair();
        let (s, _) = sink();
        let noop: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});

        show.set(true, "Ctrl+Space", noop.clone()).unwrap();
        assert_eq!(
            ptt.set(true, "Ctrl+Space", s.clone()).unwrap_err(),
            "PTT_HOTKEY_RESERVED_BY_OTHER"
        );

        show.set(true, "Ctrl+Shift+F10", noop.clone()).unwrap();
        ptt.set(true, "Ctrl+Space", s.clone()).unwrap();
        assert_eq!(
            show.set(true, "Ctrl+Space", noop.clone()).unwrap_err(),
            "SHOW_HOTKEY_RESERVED_BY_OTHER"
        );

        ptt.set(true, "Ctrl+Alt+V", s).unwrap();
        show.set(true, "Ctrl+Space", noop).unwrap();
    }

    #[test]
    fn released_keys_become_free_for_the_other_owner() {
        let (show, ptt) = pair();
        let (s, _) = sink();
        let noop: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        ptt.set(true, "Ctrl+Shift+F9", s.clone()).unwrap();
        ptt.set(true, "Ctrl+Alt+V", s).unwrap();
        show.set(true, "Ctrl+Shift+F9", noop).unwrap();
    }

    #[test]
    fn alt_m_stays_mute_and_is_never_remappable_by_either_owner() {
        let (show, ptt) = pair();
        let (s, _) = sink();
        let noop: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        assert_eq!(
            show.set(true, "Alt+M", noop).unwrap_err(),
            "SHOW_HOTKEY_RESERVED"
        );
        assert_eq!(
            ptt.set(true, "Alt+M", s.clone()).unwrap_err(),
            "PTT_HOTKEY_RESERVED"
        );
        for text in ["Ctrl+Alt+S", "Alt+F4"] {
            assert_eq!(
                ptt.set(true, text, s.clone()).unwrap_err(),
                "PTT_HOTKEY_RESERVED"
            );
        }
    }

    #[test]
    fn show_default_parse_is_unchanged_without_a_peer() {
        assert_eq!(Binding::parse("Ctrl+Alt+X").unwrap(), Binding::DEFAULT);
        assert_eq!(
            Binding::parse("Ctrl+Alt+V"),
            Err(crate::show_hotkey::BindingError::Reserved)
        );
        assert_eq!(
            parse_binding("Ctrl+Alt+V", None).unwrap(),
            Binding::PTT_DEFAULT
        );
    }

    #[test]
    fn a_stored_key_that_now_collides_falls_back_at_start() {
        let (_show, ptt) = pair();
        let (s, _) = sink();
        // Simulate a stored PTT key equal to the show key.
        *lock(&ptt.prefs) = PttPrefs {
            enabled: true,
            binding: Binding::DEFAULT,
        };
        let reply = ptt.start(s);
        assert_eq!(reply.binding, "Ctrl+Alt+V");
    }

    // ---- edges, hold rule, cap ---------------------------------------------------------------

    #[test]
    fn chord_is_modifiers_then_key() {
        assert_eq!(
            chord_keys(Binding::PTT_DEFAULT),
            vec![VK_CONTROL, VK_MENU, V]
        );
    }

    #[test]
    fn ctrl_space_chord_contains_control_then_vk_space() {
        assert_eq!(chord_keys(b("Ctrl+Space")), vec![VK_CONTROL, 0x20]);
    }

    #[test]
    fn press_edge_then_one_release_edge_on_key_up() {
        let edges = run_hold(&[(V, 400)], 10, None);
        assert_eq!(
            edges,
            vec![
                PttEdge::Press { at: 1_000 },
                PttEdge::Release {
                    at: 1_400,
                    held_ms: 400,
                    cause: ReleaseCause::KeyUp
                }
            ]
        );
    }

    #[test]
    fn a_modifier_up_also_releases() {
        let edges = run_hold(&[(VK_MENU, 300)], 10, None);
        assert!(matches!(
            edges[1],
            PttEdge::Release {
                held_ms: 300,
                cause: ReleaseCause::KeyUp,
                ..
            }
        ));
    }

    #[test]
    fn minimum_hold_edges_249_and_250() {
        let short = run_hold(&[(V, 249)], 1, None);
        let PttEdge::Release { held_ms, .. } = short[1] else {
            panic!("no release")
        };
        assert_eq!(held_ms, 249);
        assert_eq!(HoldVerdict::of(held_ms), HoldVerdict::TooShort);
        let exact = run_hold(&[(V, 250)], 1, None);
        let PttEdge::Release { held_ms, .. } = exact[1] else {
            panic!("no release")
        };
        assert_eq!(held_ms, 250);
        assert_eq!(HoldVerdict::of(held_ms), HoldVerdict::Accepted);
        assert_eq!(HoldVerdict::of(0), HoldVerdict::TooShort);
    }

    #[test]
    fn polling_stops_at_the_15_second_cap_with_the_key_still_down() {
        // Key never goes up; the poller must not run forever.
        let edges = run_hold(&[], 10, None);
        assert_eq!(
            edges,
            vec![
                PttEdge::Press { at: 1_000 },
                PttEdge::Release {
                    at: 16_000,
                    held_ms: MAX_HOLD_MS,
                    cause: ReleaseCause::CapReached
                }
            ]
        );
    }

    #[test]
    fn key_up_just_before_the_cap_is_a_key_up() {
        let edges = run_hold(&[(V, 14_990)], 10, None);
        assert!(matches!(
            edges[1],
            PttEdge::Release {
                cause: ReleaseCause::KeyUp,
                held_ms: 14_990,
                ..
            }
        ));
    }

    #[test]
    fn stopping_the_registration_mid_hold_still_emits_one_release() {
        let edges = run_hold(&[], 10, Some(500));
        assert_eq!(edges.len(), 2);
        assert!(matches!(
            edges[1],
            PttEdge::Release {
                cause: ReleaseCause::Stopped,
                held_ms: 500,
                ..
            }
        ));
    }

    // ---- prefs -------------------------------------------------------------------------------

    #[test]
    fn prefs_round_trip_and_bad_files_fall_back_to_default() {
        let prefs = PttPrefs {
            enabled: true,
            binding: b("Ctrl+Shift+F9"),
        };
        assert_eq!(parse_prefs_or_default(&encode_prefs(&prefs)), prefs);
        assert_eq!(
            parse_prefs_or_default(&encode_prefs(&PttPrefs::default())),
            PttPrefs::default()
        );
        assert_eq!(parse_prefs_or_default(b"nope"), PttPrefs::default());
        assert_eq!(
            parse_prefs_or_default(br#"{"schema_version":1,"enabled":true,"binding":"Alt+M"}"#),
            PttPrefs::default()
        );
        assert_eq!(
            parse_prefs_or_default(
                br#"{"schema_version":2,"enabled":true,"binding":"Ctrl+Alt+V"}"#
            ),
            PttPrefs::default()
        );
    }

    #[test]
    fn ptt_prefs_round_trip_ctrl_space_and_bad_space_labels_fall_back_to_default() {
        let prefs = PttPrefs {
            enabled: true,
            binding: b("Ctrl+Space"),
        };
        let encoded = encode_prefs(&prefs);
        assert!(String::from_utf8_lossy(&encoded).contains("\"binding\":\"Ctrl+Space\""));
        assert_eq!(parse_prefs_or_default(&encoded), prefs);

        for binding in ["Space", "Ctrl+Spacebar"] {
            let bytes = format!(r#"{{"schema_version":1,"enabled":true,"binding":"{binding}"}}"#);
            assert_eq!(
                parse_prefs_or_default(bytes.as_bytes()),
                PttPrefs::default(),
                "{binding}"
            );
        }
    }
    // ---- link to the voice host ------------------------------------------------------------

    #[test]
    fn nothing_registers_and_no_edge_reaches_the_worker_while_ptt_is_off() {
        use crate::voice::host::testing::rig;
        let r = rig(true);
        let fixture = fixture(&[], false);
        let reply = fixture.service.start(r.host.edge_sink());
        assert!(!reply.enabled && !reply.registered && reply.error_code.is_none());
        assert!(lock(&fixture.live).is_empty());
        assert!(lock(&fixture.edges).is_empty());
        assert_eq!(r.opens.load(Ordering::SeqCst), 0);
        // Turning it on through the settings path registers it once.
        fixture
            .service
            .set(true, "Ctrl+Alt+V", r.host.edge_sink())
            .unwrap();
        assert_eq!(lock(&fixture.live).len(), 1);
    }

    #[test]
    fn registered_press_and_release_edges_reach_the_worker_through_the_adapter() {
        use crate::voice::host::testing::rig;
        use crate::voice::host::Outcome;
        let r = rig(true);
        let fixture = fixture(&[], true);
        fixture.service.start(r.host.edge_sink());
        let on_edge = lock(&fixture.edges)[0].1.clone();
        on_edge(PttEdge::Press { at: 0 });
        r.wait(|s| s.last_outcome == Some(Outcome::Failed));
        // The unavailable capture stub was asked once; consent was read on that press.
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
        on_edge(PttEdge::Release {
            at: 5,
            held_ms: 5,
            cause: ReleaseCause::KeyUp,
        });
        // With consent off the same edge cannot open anything.
        r.consent.store(false, Ordering::SeqCst);
        on_edge(PttEdge::Press { at: 10 });
        r.wait(|s| s.last_outcome == Some(Outcome::MicConsentOff));
        assert_eq!(r.opens.load(Ordering::SeqCst), 1);
    }
}
