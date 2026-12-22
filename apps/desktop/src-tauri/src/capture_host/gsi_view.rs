//! Public GSI and resource views of the capture host (events, phase, snapshot, `GsiView`, `ResourceView`). Moved out of `capture_host.rs` unchanged.

use super::*;

/// An intake health event with its original observation timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GsiEvent {
    pub id: &'static str,
    pub at_ms: u64,
}

/// Phase supplied by the intake, separate from the risk engine's Live-only in_match flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePhase {
    Draft,
    Pregame,
    Live,
    PostGame,
}

impl From<kohbor_gsi::Phase> for GamePhase {
    fn from(phase: kohbor_gsi::Phase) -> Self {
        match phase {
            kohbor_gsi::Phase::Draft => Self::Draft,
            kohbor_gsi::Phase::Pregame => Self::Pregame,
            kohbor_gsi::Phase::Live => Self::Live,
            kohbor_gsi::Phase::PostGame => Self::PostGame,
        }
    }
}

pub(super) fn game_phase_allows_capture(phase: Option<GamePhase>) -> bool {
    matches!(phase, Some(GamePhase::Pregame | GamePhase::Live))
}

pub(crate) fn draft_epoch(snapshot: &GsiSnapshot) -> Option<u64> {
    draft_gate(snapshot).ok()
}

/// Draft Bar capture gate with the first failed condition as a log-safe reason code.
pub(super) fn draft_gate(snapshot: &GsiSnapshot) -> Result<u64, &'static str> {
    if snapshot.game_phase != Some(GamePhase::Draft) {
        return Err("not_draft_phase");
    }
    if !snapshot.draft_bar_allowed {
        return Err("draft_bar_not_allowed");
    }
    if snapshot
        .draft_age_ms
        .is_none_or(|age| age > kohbor_gsi::FRESH_MAX_AGE_MS)
    {
        return Err("gsi_not_fresh");
    }
    snapshot.session_epoch.ok_or("no_session_epoch")
}

/// Own-hero facts read from the intake snapshot. Unknown fields remain unknown unless observed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GsiSnapshot {
    /// "radiant" or "dire".
    pub team: Option<String>,
    /// The admitted match/session generation, if one is present in the read model.
    pub session_epoch: Option<u64>,
    pub alive: Option<bool>,
    pub hp_pct: Option<u8>,
    /// Set by the intake producer only while its phase is Live.
    pub in_match: bool,
    /// Current intake phase. Unknown/no GSI must not authorize screen capture.
    pub game_phase: Option<GamePhase>,
    /// Native-only eligibility for the three draft screens.
    pub draft_bar_allowed: bool,
    pub age_ms: Option<u64>,
    /// Age of the latest admitted payload, read from intake for the draft gate only. The own
    /// snapshot withholds `source.age_ms` outside Pregame/Live, so `age_ms` is always unknown
    /// during the draft and cannot gate Draft Bar capture.
    pub draft_age_ms: Option<u64>,
    /// Own team and own hero key (`npc_dota_hero_*`) from verified GSI in a draft screen, for
    /// the roster's own slot. Unknown otherwise.
    pub own_side: Option<crate::hero_stats::counters::Side>,
    pub own_hero_key: Option<String>,
    /// Exact draft screen ("hero_selection" | "strategy_time") from verified GSI while the
    /// Draft Bar is allowed; `None` otherwise, including TEAM_SHOWCASE. Draft Bar frames are
    /// scored and merged into the roster only while this is known (owner 2026-12-11).
    pub draft_screen: Option<&'static str>,
    /// Health events detected in the recent GSI window. Defaults to empty.
    pub recent_events: Vec<GsiEvent>,
    /// Game clock in seconds (`map.clock_time.value`, negative before the horn); evidence log only.
    pub game_clock_s: Option<i64>,
}

impl GsiSnapshot {
    /// Parses an own-snapshot 2.0.0 value. Missing or invalid fields stay `None`.
    pub fn from_snapshot(snapshot: &Value) -> Self {
        let own = &snapshot["own"];
        let value = |name: &str| &own["fields"][name]["value"];
        let hp = value("hp").as_u64();
        let max_hp = value("max_hp").as_u64();
        let hp_pct = match (hp, max_hp) {
            (Some(hp), Some(max)) if max > 0 => {
                Some(((u128::from(hp) * 100) / u128::from(max)).min(100) as u8)
            }
            _ => None,
        };
        Self {
            team: own["team"].as_str().map(str::to_owned),
            session_epoch: snapshot["session_epoch"].as_u64(),
            alive: value("alive").as_bool(),
            hp_pct,
            in_match: false,
            game_phase: None,
            draft_bar_allowed: false,
            age_ms: snapshot["source"]["age_ms"].as_u64(),
            draft_age_ms: None,
            own_side: None,
            own_hero_key: None,
            draft_screen: None,
            recent_events: Vec::new(),
            game_clock_s: snapshot["map"]["clock_time"]["value"].as_i64(),
        }
    }
}

/// GSI snapshot plus the Lab recorder's intake snapshot, read together.
#[cfg(feature = "lab")]
pub(super) type RecorderRead = Arc<
    dyn Fn() -> (
            GsiSnapshot,
            Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
        ) + Send
        + Sync,
>;

/// Read-only accessor for the own-hero facts.
pub(super) type DeadMarkSink =
    dyn Fn(&[String], crate::hero_stats::counters::Side, u64) + Send + Sync;

#[derive(Clone)]
pub struct GsiView {
    pub(super) read: Arc<dyn Fn() -> GsiSnapshot + Send + Sync>,
    dead_mark: Arc<DeadMarkSink>,
    #[cfg(feature = "lab")]
    recorder_read: Option<RecorderRead>,
}

impl GsiView {
    // A Lab build wires the host through `with_minimap_recorder`; tests still use `new`.
    #[cfg_attr(feature = "lab", allow(dead_code))]
    pub fn new(read: impl Fn() -> GsiSnapshot + Send + Sync + 'static) -> Self {
        Self {
            read: Arc::new(read),
            dead_mark: Arc::new(|_, _, _| {}),
            #[cfg(feature = "lab")]
            recorder_read: None,
        }
    }

    /// Attach the intake-owned mark sink. Keys are passed only after the capture host has
    /// released the roster lock, so the intake callback never participates in nested locking.
    pub fn with_dead_mark_sink(
        mut self,
        sink: impl Fn(&[String], crate::hero_stats::counters::Side, u64) + Send + Sync + 'static,
    ) -> Self {
        self.dead_mark = Arc::new(sink);
        self
    }

    pub(super) fn remove_dead_enemy_marks(
        &self,
        keys: &[String],
        live_team: crate::hero_stats::counters::Side,
        session_epoch: u64,
    ) {
        if !keys.is_empty() {
            (self.dead_mark)(keys, live_team, session_epoch);
        }
    }

    #[cfg(feature = "lab")]
    pub fn with_minimap_recorder(
        read: impl Fn() -> (
                GsiSnapshot,
                Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
            ) + Send
            + Sync
            + 'static,
    ) -> Self {
        let paired: Arc<
            dyn Fn() -> (
                    GsiSnapshot,
                    Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
                ) + Send
                + Sync,
        > = Arc::new(read);
        let gsi_read = Arc::clone(&paired);
        Self {
            read: Arc::new(move || gsi_read().0),
            dead_mark: Arc::new(|_, _, _| {}),
            recorder_read: Some(paired),
        }
    }

    pub fn read(&self) -> GsiSnapshot {
        (self.read)()
    }

    #[cfg(feature = "lab")]
    pub(super) fn read_with_minimap_recorder(
        &self,
    ) -> (
        GsiSnapshot,
        Option<crate::lab::minimap_recorder::RecorderIntakeSnapshot>,
    ) {
        self.recorder_read
            .as_ref()
            .map(|read| read())
            .unwrap_or_else(|| ((self.read)(), None))
    }
}

/// App-group resource sample (the same one `runtime_get_status` uses). `None` is unknown, never 0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ResourceSample {
    pub cpu_percent: Option<f64>,
    pub working_set_bytes: Option<u64>,
}

/// Read-only accessor. Monitoring only: no code path may use it to admit, throttle or refuse anything.
#[derive(Clone)]
pub struct ResourceView(Arc<dyn Fn() -> ResourceSample + Send + Sync>);

impl ResourceView {
    pub fn new(read: impl Fn() -> ResourceSample + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }
    pub fn read(&self) -> ResourceSample {
        (self.0)()
    }
}
