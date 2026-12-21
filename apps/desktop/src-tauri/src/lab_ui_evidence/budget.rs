//! Pure trigger debounce, queue, rate, run-budget, and byte-cap state machine.

use super::model::{RunBudgetWhich, TriggerKind, TriggerRecord};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) const AUTO_SET_CAP: u64 = 200;
pub(crate) const MANUAL_SET_CAP: u64 = 100;
pub(crate) const RUN_BYTE_CAP: u64 = 400_000_000;
pub(crate) const TOTAL_BYTE_CAP: u64 = 1_000_000_000;
pub(crate) const RATE_CAP: u32 = 12;
pub(crate) const RATE_WINDOW_MS: u64 = 300_000;

type FlapObservation = (
    Option<(String, String)>,
    Option<(String, String, u32)>,
    bool,
);

/// Time comes from the owner of the state machine. This core never reads a system clock.
pub(crate) trait MonotonicClock {
    fn now_ms(&self) -> u64;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TriggerRequest {
    pub(crate) trigger: TriggerRecord,
    pub(crate) dedupe_key: Option<String>,
    pub(crate) transition: Option<(String, String)>,
    /// Worst-case bytes for the complete set, checked before a writer opens any files.
    pub(crate) worst_case_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PendingSet {
    pub(crate) first_trigger: TriggerKind,
    pub(crate) triggers: Vec<TriggerRecord>,
    pub(crate) settle_until_ms: u64,
    pub(crate) worst_case_bytes: u64,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum SkipReason {
    Disabled,
    Duplicate,
    KindCap,
    Spacing,
    Rate,
    Busy,
    AutoSets,
    ManualSets,
    RunBytes,
    TotalCap,
    FlapSuppressed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum BudgetOutcome {
    Scheduled,
    Merged,
    Started,
    Queued,
    Idle,
    Saved,
    Released,
    Skipped {
        reason: SkipReason,
        count: u64,
        reported_now: bool,
    },
    BoundExceeded,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum BudgetEvent {
    SkipReported {
        reason: SkipReason,
        count: u64,
    },
    FlapSuppressed {
        from: String,
        to: String,
        count: u32,
        suppress_ms: u64,
    },
    RunBudgetReached {
        which: RunBudgetWhich,
    },
    CapReached {
        total_bytes: u64,
        cap_bytes: u64,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BudgetTransition {
    pub(crate) state: BudgetState,
    pub(crate) outcome: BudgetOutcome,
    pub(crate) events: Vec<BudgetEvent>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BudgetConfig {
    pub(crate) auto_set_cap: u64,
    pub(crate) manual_set_cap: u64,
    pub(crate) run_byte_cap: u64,
    pub(crate) total_byte_cap: u64,
    pub(crate) auto_spacing_ms: u64,
    pub(crate) manual_spacing_ms: u64,
    pub(crate) rate_cap: u32,
    pub(crate) rate_window_ms: u64,
    pub(crate) queue_cap: usize,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            auto_set_cap: AUTO_SET_CAP,
            manual_set_cap: MANUAL_SET_CAP,
            run_byte_cap: RUN_BYTE_CAP,
            total_byte_cap: TOTAL_BYTE_CAP,
            auto_spacing_ms: 3_000,
            manual_spacing_ms: 1_000,
            rate_cap: RATE_CAP,
            rate_window_ms: RATE_WINDOW_MS,
            queue_cap: 2,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BudgetState {
    pub(crate) config: BudgetConfig,
    pub(crate) auto_sets: u64,
    pub(crate) manual_sets: u64,
    pub(crate) run_bytes: u64,
    pub(crate) total_bytes: u64,
    pub(crate) total_stopped: bool,
    per_kind: BTreeMap<TriggerKind, u32>,
    last_dedupe: BTreeMap<(TriggerKind, String), u64>,
    last_auto_ms: Option<u64>,
    last_manual_ms: Option<u64>,
    tokens: u32,
    token_refill_ms: u64,
    token_remainder_ms: u64,
    pub(crate) active: Option<PendingSet>,
    pub(crate) queue: VecDeque<PendingSet>,
    pub(crate) pending: Option<PendingSet>,
    reserved_run_bytes: u64,
    reserved_total_bytes: u64,
    flap_history: BTreeMap<(String, String), VecDeque<u64>>,
    flap_until: BTreeMap<(String, String), u64>,
    skip_counts: BTreeMap<SkipReason, u64>,
    skip_reported: BTreeSet<SkipReason>,
    reached_reported: BTreeSet<RunBudgetWhich>,
    cap_reported: bool,
}

impl Default for BudgetState {
    fn default() -> Self {
        Self::with_config(BudgetConfig::default(), 0)
    }
}

impl BudgetState {
    pub(crate) fn with_config(config: BudgetConfig, now_ms: u64) -> Self {
        Self {
            tokens: config.rate_cap,
            config,
            auto_sets: 0,
            manual_sets: 0,
            run_bytes: 0,
            total_bytes: 0,
            total_stopped: false,
            per_kind: BTreeMap::new(),
            last_dedupe: BTreeMap::new(),
            last_auto_ms: None,
            last_manual_ms: None,
            token_refill_ms: now_ms,
            token_remainder_ms: 0,
            active: None,
            queue: VecDeque::new(),
            pending: None,
            reserved_run_bytes: 0,
            reserved_total_bytes: 0,
            flap_history: BTreeMap::new(),
            flap_until: BTreeMap::new(),
            skip_counts: BTreeMap::new(),
            skip_reported: BTreeSet::new(),
            reached_reported: BTreeSet::new(),
            cap_reported: false,
        }
    }

    /// Pure state transition at an explicitly supplied monotonic time.
    pub(crate) fn transition(&self, request: TriggerRequest, now_ms: u64) -> BudgetTransition {
        let mut next = self.clone();
        let mut events = Vec::new();
        let outcome = next.admit(request, now_ms, &mut events);
        BudgetTransition {
            state: next,
            outcome,
            events,
        }
    }

    /// Convenience adapter for callers that inject a clock. It performs one clock read and no
    /// scheduling, sleeping, or I/O.
    pub(crate) fn transition_with_clock(
        &self,
        request: TriggerRequest,
        clock: &dyn MonotonicClock,
    ) -> BudgetTransition {
        self.transition(request, clock.now_ms())
    }

    /// Promote a settled set to the active slot or the bounded queue. The caller invokes this
    /// when it next observes state; the core owns no timer.
    pub(crate) fn advance(&self, now_ms: u64) -> BudgetTransition {
        let mut next = self.clone();
        let mut events = Vec::new();
        let outcome = next.promote_due(now_ms, &mut events);
        BudgetTransition {
            state: next,
            outcome,
            events,
        }
    }

    /// Mark the active set saved after the caller has written it. Actual bytes replace that set's
    /// reservation and determine whether the run or total byte cap is reached.
    pub(crate) fn saved(&self, actual_bytes: u64) -> BudgetTransition {
        let mut next = self.clone();
        let mut events = Vec::new();
        let Some(active) = next.active.take() else {
            return BudgetTransition {
                state: next,
                outcome: BudgetOutcome::BoundExceeded,
                events,
            };
        };
        if next.run_bytes.saturating_add(actual_bytes) > next.config.run_byte_cap
            || next.total_bytes.saturating_add(actual_bytes) > next.config.total_byte_cap
        {
            next.active = Some(active);
            return BudgetTransition {
                state: next,
                outcome: BudgetOutcome::BoundExceeded,
                events,
            };
        }
        next.reserved_run_bytes = next
            .reserved_run_bytes
            .saturating_sub(active.worst_case_bytes);
        next.reserved_total_bytes = next
            .reserved_total_bytes
            .saturating_sub(active.worst_case_bytes);
        next.run_bytes = next.run_bytes.saturating_add(actual_bytes);
        next.total_bytes = next.total_bytes.saturating_add(actual_bytes);
        next.active = next.queue.pop_front();
        if next.total_bytes >= next.config.total_byte_cap {
            next.total_stopped = true;
            if !next.cap_reported {
                events.push(BudgetEvent::CapReached {
                    total_bytes: next.total_bytes,
                    cap_bytes: next.config.total_byte_cap,
                });
                next.cap_reported = true;
            }
        }
        BudgetTransition {
            state: next,
            outcome: BudgetOutcome::Saved,
            events,
        }
    }

    /// Release the active set's reservation after a failed or cancelled capture.
    pub(crate) fn release_active(&self) -> BudgetTransition {
        let mut next = self.clone();
        let Some(active) = next.active.take() else {
            return BudgetTransition {
                state: next,
                outcome: BudgetOutcome::BoundExceeded,
                events: Vec::new(),
            };
        };
        next.reserved_run_bytes = next
            .reserved_run_bytes
            .saturating_sub(active.worst_case_bytes);
        next.reserved_total_bytes = next
            .reserved_total_bytes
            .saturating_sub(active.worst_case_bytes);
        next.active = next.queue.pop_front();
        BudgetTransition {
            state: next,
            outcome: BudgetOutcome::Released,
            events: Vec::new(),
        }
    }

    pub(crate) fn skip_count(&self, reason: SkipReason) -> u64 {
        self.skip_counts.get(&reason).copied().unwrap_or(0)
    }

    fn admit(
        &mut self,
        request: TriggerRequest,
        now_ms: u64,
        events: &mut Vec<BudgetEvent>,
    ) -> BudgetOutcome {
        if request.trigger.kind == TriggerKind::Interval {
            return self.skip(SkipReason::Disabled, events);
        }
        let _ = self.promote_due(now_ms, events);
        if self.total_stopped || self.total_bytes >= self.config.total_byte_cap {
            return self.stop_total(events);
        }

        let (pair, new_flap, third_flip) = self.observe_flap(&request, now_ms);
        if !third_flip {
            if let Some(pair_key) = pair.as_ref() {
                if self
                    .flap_until
                    .get(pair_key)
                    .is_some_and(|until| now_ms < *until)
                {
                    return self.skip(SkipReason::FlapSuppressed, events);
                }
            }
        }
        if let Some((from, to, count)) = new_flap.as_ref() {
            events.push(BudgetEvent::FlapSuppressed {
                from: from.clone(),
                to: to.clone(),
                count: *count,
                suppress_ms: FLAP_SUPPRESS_MS,
            });
        }
        let dedupe_window = request.trigger.kind.dedupe_window_ms();
        let mut dedupe_entry = None;
        if !third_flip && dedupe_window > 0 {
            if let Some(key) = request.dedupe_key.as_ref() {
                let index_key = (request.trigger.kind, key.clone());
                if self
                    .last_dedupe
                    .get(&index_key)
                    .is_some_and(|previous| now_ms.saturating_sub(*previous) < dedupe_window)
                {
                    return self.skip(SkipReason::Duplicate, events);
                }
                dedupe_entry = Some(index_key);
            }
        }

        let kind = request.trigger.kind;
        let manual = kind == TriggerKind::Manual;
        if manual {
            if self.manual_sets >= self.config.manual_set_cap {
                self.report_budget_limit(RunBudgetWhich::ManualSets, events);
                return self.skip(SkipReason::ManualSets, events);
            }
            if self
                .last_manual_ms
                .is_some_and(|last| now_ms.saturating_sub(last) < self.config.manual_spacing_ms)
            {
                return self.skip(SkipReason::Spacing, events);
            }
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| now_ms <= pending.settle_until_ms)
        {
            let kind_count = self.per_kind.get(&kind).copied().unwrap_or(0);
            if kind_count >= kind.per_run_cap() {
                return self.skip(SkipReason::KindCap, events);
            }
            let additional_bytes = self.pending.as_ref().map_or(0, |pending| {
                request
                    .worst_case_bytes
                    .saturating_sub(pending.worst_case_bytes)
            });
            if self
                .run_bytes
                .saturating_add(self.reserved_run_bytes)
                .saturating_add(additional_bytes)
                > self.config.run_byte_cap
            {
                self.report_budget_limit(RunBudgetWhich::Bytes, events);
                return self.skip(SkipReason::RunBytes, events);
            }
            if self
                .total_bytes
                .saturating_add(self.reserved_total_bytes)
                .saturating_add(additional_bytes)
                > self.config.total_byte_cap
            {
                return self.stop_total(events);
            }
            if let Some(pending) = self.pending.as_mut() {
                pending.triggers.push(request.trigger);
                pending.settle_until_ms = pending
                    .settle_until_ms
                    .max(now_ms.saturating_add(kind.settle_ms()));
                pending.worst_case_bytes = pending.worst_case_bytes.max(request.worst_case_bytes);
            }
            self.reserved_run_bytes = self.reserved_run_bytes.saturating_add(additional_bytes);
            self.reserved_total_bytes = self.reserved_total_bytes.saturating_add(additional_bytes);
            self.increment_kind(kind);
            if manual {
                self.manual_sets = self.manual_sets.saturating_add(1);
                self.last_manual_ms = Some(now_ms);
            }
            if let Some(key) = dedupe_entry {
                self.last_dedupe.insert(key, now_ms);
            }
            return BudgetOutcome::Merged;
        }

        if self.active.is_some()
            && self.queue.len() + usize::from(self.pending.is_some()) >= self.config.queue_cap
        {
            return self.skip(SkipReason::Busy, events);
        }
        if !manual {
            if self.auto_sets >= self.config.auto_set_cap {
                self.report_budget_limit(RunBudgetWhich::AutoSets, events);
                return self.skip(SkipReason::AutoSets, events);
            }
            if self
                .last_auto_ms
                .is_some_and(|last| now_ms.saturating_sub(last) < self.config.auto_spacing_ms)
            {
                return self.skip(SkipReason::Spacing, events);
            }
            self.refill_tokens(now_ms);
            if self.tokens == 0 {
                return self.skip(SkipReason::Rate, events);
            }
        }
        if request.worst_case_bytes == 0
            || self
                .run_bytes
                .saturating_add(self.reserved_run_bytes)
                .saturating_add(request.worst_case_bytes)
                > self.config.run_byte_cap
        {
            self.report_budget_limit(RunBudgetWhich::Bytes, events);
            return self.skip(SkipReason::RunBytes, events);
        }
        if self
            .total_bytes
            .saturating_add(self.reserved_total_bytes)
            .saturating_add(request.worst_case_bytes)
            > self.config.total_byte_cap
        {
            return self.stop_total(events);
        }

        let kind_count = self
            .per_kind
            .get(&request.trigger.kind)
            .copied()
            .unwrap_or(0);
        if kind_count >= request.trigger.kind.per_run_cap() {
            return self.skip(SkipReason::KindCap, events);
        }

        self.increment_kind(request.trigger.kind);
        if let Some(key) = dedupe_entry {
            self.last_dedupe.insert(key, now_ms);
        }
        if manual {
            self.manual_sets = self.manual_sets.saturating_add(1);
            self.last_manual_ms = Some(now_ms);
        } else {
            self.auto_sets = self.auto_sets.saturating_add(1);
            self.last_auto_ms = Some(now_ms);
            self.tokens = self.tokens.saturating_sub(1);
        }
        self.reserved_run_bytes = self
            .reserved_run_bytes
            .saturating_add(request.worst_case_bytes);
        self.reserved_total_bytes = self
            .reserved_total_bytes
            .saturating_add(request.worst_case_bytes);
        let settle = request.trigger.kind.settle_ms();
        self.pending = Some(PendingSet {
            first_trigger: request.trigger.kind,
            triggers: vec![request.trigger],
            settle_until_ms: now_ms.saturating_add(settle),
            worst_case_bytes: request.worst_case_bytes,
        });
        BudgetOutcome::Scheduled
    }

    fn promote_due(&mut self, now_ms: u64, events: &mut Vec<BudgetEvent>) -> BudgetOutcome {
        let due = self
            .pending
            .as_ref()
            .is_some_and(|pending| now_ms >= pending.settle_until_ms);
        if !due {
            return BudgetOutcome::Idle;
        }
        let Some(pending) = self.pending.take() else {
            return BudgetOutcome::Idle;
        };
        if self.active.is_none() {
            self.active = Some(pending);
            BudgetOutcome::Started
        } else if self.queue.len() < self.config.queue_cap {
            self.queue.push_back(pending);
            BudgetOutcome::Queued
        } else {
            self.reserved_run_bytes = self
                .reserved_run_bytes
                .saturating_sub(pending.worst_case_bytes);
            self.reserved_total_bytes = self
                .reserved_total_bytes
                .saturating_sub(pending.worst_case_bytes);
            self.skip(SkipReason::Busy, events)
        }
    }

    fn observe_flap(&mut self, request: &TriggerRequest, now_ms: u64) -> FlapObservation {
        if request.trigger.kind != TriggerKind::PhaseChanged {
            return (None, None, false);
        }
        let Some((from, to)) = request.transition.as_ref() else {
            return (None, None, false);
        };
        let pair = if from <= to {
            (from.clone(), to.clone())
        } else {
            (to.clone(), from.clone())
        };
        let Some(until) = self.flap_until.get(&pair) else {
            let history = self.flap_history.entry(pair.clone()).or_default();
            while history
                .front()
                .is_some_and(|at| now_ms.saturating_sub(*at) > FLAP_WINDOW_MS)
            {
                history.pop_front();
            }
            history.push_back(now_ms);
            let count = u32::try_from(history.len()).unwrap_or(u32::MAX);
            if count >= FLAP_TRIGGER_COUNT {
                self.flap_until
                    .insert(pair.clone(), now_ms.saturating_add(FLAP_SUPPRESS_MS));
                return (
                    Some(pair.clone()),
                    Some((from.clone(), to.clone(), count)),
                    true,
                );
            }
            return (Some(pair), None, false);
        };
        if now_ms >= *until {
            self.flap_until.remove(&pair);
            self.flap_history.remove(&pair);
            return self.observe_flap(request, now_ms);
        }
        (Some(pair), None, false)
    }

    fn refill_tokens(&mut self, now_ms: u64) {
        if self.config.rate_cap == 0 || self.config.rate_window_ms == 0 {
            self.tokens = 0;
            return;
        }
        let step_ms = self
            .config
            .rate_window_ms
            .div_ceil(u64::from(self.config.rate_cap));
        let elapsed = now_ms
            .saturating_sub(self.token_refill_ms)
            .saturating_add(self.token_remainder_ms);
        let added = elapsed / step_ms;
        if added > 0 {
            self.tokens = self
                .tokens
                .saturating_add(u32::try_from(added).unwrap_or(u32::MAX))
                .min(self.config.rate_cap);
            self.token_refill_ms = now_ms;
            self.token_remainder_ms = elapsed % step_ms;
        }
        if self.tokens >= self.config.rate_cap {
            self.token_remainder_ms = 0;
            self.token_refill_ms = now_ms;
        }
    }

    fn increment_kind(&mut self, kind: TriggerKind) {
        let count = self.per_kind.entry(kind).or_default();
        *count = count.saturating_add(1);
    }

    fn report_budget_limit(&mut self, which: RunBudgetWhich, events: &mut Vec<BudgetEvent>) {
        if self.reached_reported.insert(which) {
            events.push(BudgetEvent::RunBudgetReached { which });
        }
    }

    fn stop_total(&mut self, events: &mut Vec<BudgetEvent>) -> BudgetOutcome {
        self.total_stopped = true;
        if !self.cap_reported {
            events.push(BudgetEvent::CapReached {
                total_bytes: self.total_bytes.saturating_add(self.reserved_total_bytes),
                cap_bytes: self.config.total_byte_cap,
            });
            self.cap_reported = true;
        }
        self.skip(SkipReason::TotalCap, events)
    }

    fn skip(&mut self, reason: SkipReason, events: &mut Vec<BudgetEvent>) -> BudgetOutcome {
        let count = self.skip_counts.entry(reason).or_default();
        *count = count.saturating_add(1);
        let count_value = *count;
        let reported_now = self.skip_reported.insert(reason);
        if reported_now {
            events.push(BudgetEvent::SkipReported {
                reason,
                count: count_value,
            });
        }
        BudgetOutcome::Skipped {
            reason,
            count: count_value,
            reported_now,
        }
    }
}

const FLAP_WINDOW_MS: u64 = 60_000;
const FLAP_SUPPRESS_MS: u64 = 300_000;
const FLAP_TRIGGER_COUNT: u32 = 3;

impl TriggerKind {
    pub(crate) fn per_run_cap(self) -> u32 {
        match self {
            Self::PhaseChanged => 40,
            Self::DraftScreenChanged => 12,
            Self::IdleHeadlineChanged => 40,
            Self::LiveLayoutChanged => 40,
            Self::WindowSettled => 30,
            Self::PopoverOpened => 20,
            Self::TopologyChanged => 10,
            Self::StateDisagreement => 10,
            Self::RendererSilent => 5,
            Self::Manual => 100,
            Self::Interval => 60,
        }
    }

    pub(crate) fn settle_ms(self) -> u64 {
        match self {
            Self::PhaseChanged => 1_000,
            Self::DraftScreenChanged => 1_000,
            Self::IdleHeadlineChanged => 1_500,
            Self::LiveLayoutChanged => 800,
            Self::WindowSettled
            | Self::StateDisagreement
            | Self::RendererSilent
            | Self::Manual
            | Self::Interval => 0,
            Self::PopoverOpened => 300,
            Self::TopologyChanged => 2_000,
        }
    }

    fn dedupe_window_ms(self) -> u64 {
        match self {
            Self::PhaseChanged => 30_000,
            Self::DraftScreenChanged => 60_000,
            Self::IdleHeadlineChanged => 60_000,
            Self::LiveLayoutChanged => 30_000,
            Self::WindowSettled => 30_000,
            Self::PopoverOpened => 60_000,
            Self::TopologyChanged => 10_000,
            Self::StateDisagreement => 60_000,
            Self::RendererSilent => 120_000,
            Self::Manual | Self::Interval => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn request(worst_case_bytes: u64) -> TriggerRequest {
        TriggerRequest {
            trigger: TriggerRecord {
                kind: TriggerKind::Manual,
                source: super::super::model::TriggerSource::Manual,
                fired_mono_ms: 0,
                detail: BTreeMap::new(),
            },
            dedupe_key: None,
            transition: None,
            worst_case_bytes,
        }
    }

    fn active_budget(config: BudgetConfig, worst_case_bytes: u64) -> BudgetState {
        let state = BudgetState::with_config(config, 0);
        let scheduled = state.transition(request(worst_case_bytes), 0);
        assert_eq!(scheduled.outcome, BudgetOutcome::Scheduled);
        let active = scheduled.state.advance(0);
        assert_eq!(active.outcome, BudgetOutcome::Started);
        active.state
    }

    #[test]
    fn saved_bytes_replace_the_reservation_and_the_next_set_sees_them() {
        let config = BudgetConfig {
            run_byte_cap: 100,
            total_byte_cap: 100,
            manual_spacing_ms: 0,
            ..BudgetConfig::default()
        };
        let state = active_budget(config, 80);
        let saved = state.saved(25);
        assert_eq!(saved.outcome, BudgetOutcome::Saved);
        assert_eq!(saved.state.run_bytes, 25);
        assert_eq!(saved.state.total_bytes, 25);
        assert_eq!(saved.state.reserved_run_bytes, 0);
        assert_eq!(saved.state.reserved_total_bytes, 0);

        let next = saved.state.transition(request(75), 1);
        assert_eq!(next.outcome, BudgetOutcome::Scheduled);
        assert_eq!(next.state.reserved_run_bytes, 75);
        assert_eq!(next.state.run_bytes, 25);
        assert_eq!(next.state.advance(1).outcome, BudgetOutcome::Started);
    }

    #[test]
    fn release_returns_reservation_without_adding_saved_bytes() {
        let state = active_budget(
            BudgetConfig {
                run_byte_cap: 80,
                total_byte_cap: 100,
                manual_spacing_ms: 0,
                ..BudgetConfig::default()
            },
            80,
        );
        let released = state.release_active();
        assert_eq!(released.outcome, BudgetOutcome::Released);
        assert_eq!(released.state.run_bytes, 0);
        assert_eq!(released.state.total_bytes, 0);
        assert_eq!(released.state.reserved_run_bytes, 0);
        assert_eq!(released.state.reserved_total_bytes, 0);
        assert!(released.state.active.is_none());

        let next = released.state.transition(request(80), 1);
        assert_eq!(next.outcome, BudgetOutcome::Scheduled);
    }

    #[test]
    fn thirty_failed_sets_do_not_leak_reservations() {
        let config = BudgetConfig {
            run_byte_cap: 80,
            total_byte_cap: 100,
            manual_spacing_ms: 0,
            ..BudgetConfig::default()
        };
        let mut state = BudgetState::with_config(config, 0);
        for at in 0..30 {
            let transition = state.transition(request(80), at);
            assert_eq!(transition.outcome, BudgetOutcome::Scheduled);
            let active = transition.state.advance(at);
            assert_eq!(active.outcome, BudgetOutcome::Started);
            let released = active.state.release_active();
            assert_eq!(released.outcome, BudgetOutcome::Released);
            state = released.state;
            assert_eq!(state.reserved_run_bytes, 0);
            assert_eq!(state.reserved_total_bytes, 0);
            assert_eq!(state.run_bytes, 0);
            assert_eq!(state.total_bytes, 0);
        }
        assert!(state.active.is_none());
        assert!(state.pending.is_none());
        assert!(state.queue.is_empty());
    }

    #[test]
    fn total_cap_uses_actual_saved_bytes_not_the_reserved_bound() {
        let config = BudgetConfig {
            run_byte_cap: 200,
            total_byte_cap: 100,
            manual_spacing_ms: 0,
            ..BudgetConfig::default()
        };
        let first = active_budget(config, 100).saved(50);
        assert_eq!(first.outcome, BudgetOutcome::Saved);
        assert_eq!(first.state.total_bytes, 50);
        assert!(!first.state.total_stopped);
        assert!(first.events.is_empty());

        let second = first.state.transition(request(50), 1).state.advance(1);
        let completed = second.state.saved(50);
        assert_eq!(completed.outcome, BudgetOutcome::Saved);
        assert_eq!(completed.state.total_bytes, 100);
        assert!(completed.state.total_stopped);
        assert!(matches!(
            completed.events.as_slice(),
            [BudgetEvent::CapReached {
                total_bytes: 100,
                cap_bytes: 100
            }]
        ));
    }

    #[test]
    fn saved_actual_bytes_replace_a_smaller_trigger_reservation() {
        let config = BudgetConfig {
            run_byte_cap: 100,
            total_byte_cap: 100,
            manual_spacing_ms: 0,
            ..BudgetConfig::default()
        };
        let state = active_budget(config, 1);
        let saved = state.saved(75);
        assert_eq!(saved.outcome, BudgetOutcome::Saved);
        assert_eq!(saved.state.run_bytes, 75);
        assert_eq!(saved.state.total_bytes, 75);
        assert_eq!(saved.state.reserved_run_bytes, 0);
        assert_eq!(saved.state.reserved_total_bytes, 0);
        let next = saved.state.transition(request(25), 1);
        assert_eq!(next.outcome, BudgetOutcome::Scheduled);
    }
}
