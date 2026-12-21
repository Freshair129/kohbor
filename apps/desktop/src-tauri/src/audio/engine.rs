//! The audio engine: one thread that owns the audio owner and the prewarm table
//! (design docs/design/S3-5-HOST-CRITICAL-PATH.md sections 1, 2, 5, 7 and 8).
//! Admission-path code: no file, network, lock, blocking call or panic source.

#![allow(dead_code, unused_variables)]

use std::collections::{HashSet, VecDeque};
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TryRecvError, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use kohbor_audio::{
    pcm::Pcm, AudioClass, AudioOwner, CancelReason, Config, Decision, Notice, Outcome, PlaybackId,
    Request, Sink, PREEMPT_FADE_MS,
};
use kohbor_events::{arbitrate, Event, EventId};

use super::lanes::{
    AuditionRefusal, AuditionRequest, ClipVariantLog, Control, EngineOut, EngineRx, EngineShared,
    EngineTx, ObjectiveToneOutcome, TickMsg,
};
use super::outcome::{
    playback_ended, playback_started, pre_owner_record, preempted_record, record, EndReason,
    OutcomeDetails, PlaybackEnd,
};
use super::resolve::{
    class_of, instance_id, BindingLookup, PrewarmTable, SelectedClip, PREWARM_CAP_REASON,
};
use super::slot_sink::SlotSink;
use crate::clock::MonoClock;
use crate::media::selection::{SelectionFailure, VariantSelector};

fn variant_log(selected: &SelectedClip) -> ClipVariantLog {
    ClipVariantLog {
        variant_id: selected.variant_id.clone(),
        clip_id: selected.clip_id.clone(),
        selection: selected
            .selection
            .map(|selection| selection.as_str().to_owned()),
        has_visual: selected.media.visual_url.is_some(),
    }
}

fn outcome_details(
    tier: Option<u8>,
    variant: Option<&ClipVariantLog>,
    game_clock_seconds: Option<u64>,
) -> OutcomeDetails {
    OutcomeDetails {
        tier,
        variant_id: variant.map(|value| value.variant_id.clone()),
        clip_id: variant.and_then(|value| value.clip_id.clone()),
        selection: variant.and_then(|value| value.selection.clone()),
        game_clock_seconds,
    }
}

const CONTROL_BUDGET: usize = 32;
const ORDINARY_BUDGET: usize = 16;
const REBUILD_WINDOW_MS: u64 = 60_000;
const MAX_REBUILDS_IN_WINDOW: usize = 3;
const AUDITION_GENERATION: u64 = u64::MAX - 1;
// Outside the contract's match epoch range. The owner can cancel the audition
// and its visual tail through the normal session fence.
const AUDITION_EPOCH: u64 = u64::MAX;

struct LivePlayback {
    id: PlaybackId,
    decision: Decision,
    ordinary_rank: u32,
    audio_ends_at_ms: Option<u64>,
    expected_frames: Option<u64>,
    details: OutcomeDetails,
}

struct PendingClip {
    instance_id: String,
    tier: Option<u8>,
    selected: SelectedClip,
    game_clock_seconds: Option<u64>,
}

/// An objective cue waits up to five seconds for an idle sink.
const OBJECTIVE_TONE_WAIT_MS: u64 = 5_000;
/// A blink booster cue is useful only right after the blink; drop it after this wait.
pub(crate) const BOOSTER_CUE_WAIT_MS: u64 = 250;
/// The test-only missing-enemy siren waits this long for an idle sink, then is dropped.
pub(crate) const RISK_TEST_CUE_WAIT_MS: u64 = 1_000;
/// Placeholder (owner decision): spoken answers wait this long behind a playing game clip, then
/// the rest of the answer is dropped (a late answer is stale).
pub(crate) const VOICE_WAIT_MS: u64 = 1_000;
/// Placeholder: clauses of one answer the engine will hold.
pub(crate) const MAX_VOICE_QUEUE: usize = 8;

/// Speech state owned by the engine thread.
#[derive(Default)]
struct VoiceSpeech {
    generation: u64,
    queue: VecDeque<Pcm>,
    playing: Option<PlaybackId>,
    wait_since: Option<u64>,
    cancel_seen: u64,
    /// True while the engine itself cuts speech, so that cut is not reported as a preemption.
    self_cut: bool,
}

struct PendingObjectiveTone {
    pcm: Pcm,
    expires_at_ms: u64,
    deferred: bool,
    reply: SyncSender<ObjectiveToneOutcome>,
}

pub struct Engine {
    clock: MonoClock,
    shared: Arc<EngineShared>,
    critical: mpsc::Receiver<TickMsg>,
    ordinary: mpsc::Receiver<TickMsg>,
    audition: mpsc::Receiver<AuditionRequest>,
    control: mpsc::Receiver<Control>,
    out: SyncSender<EngineOut>,
    owner: AudioOwner<SlotSink>,
    config: Config,
    table: Arc<PrewarmTable>,
    selector: VariantSelector,
    reported_invalid_variants: HashSet<(EventId, Option<u8>, usize)>,
    latency: bool,
    session_epoch: u64,
    audition_session: bool,
    audition_match_reported: bool,
    muted: bool,
    /// Required-sign-in output gate is closed (S4): the same silence as a mute, but never the user's
    /// own mute state. Synced once per step from one atomic.
    gate_closed: bool,
    last_issued_id: u64,
    live: Vec<LivePlayback>,
    pending_clips: Vec<PendingClip>,
    rebuild_instants: VecDeque<u64>,
    need_sink_requested: bool,
    replacement_pending: bool,
    pending_sink: Option<Box<dyn Sink + Send>>,
    pending_objective_tone: Option<PendingObjectiveTone>,
    voice: VoiceSpeech,
    /// The C6 interface sound that is playing, if any (VOICE-006). It is never in `live`: a C6 has
    /// no outcome record, no playback event and no visual state.
    interface_playing: Option<(PlaybackId, super::interface::InterfaceCue)>,
    /// The log line of a C6 cut, held until the end of the step so it never takes an output slot
    /// ahead of the records of the clip that cut it (a critical cue keeps its outputs first).
    interface_cut_log: Option<(super::interface::InterfaceCue, kohbor_audio::Outcome)>,
    shutdown: bool,
}

impl Engine {
    /// Build an engine that drains `rx` and writes to `out`. `sink` is the first sink
    /// (`None`: the owner starts with the device marked unavailable and the engine emits
    /// `EngineOut::NeedSink` on the first step). `latency` turns on `EngineOut::Latency`.
    /// The initial table is `PrewarmTable::empty()`, the initial mute state false, the
    /// initial session 0, the first playback id 1.
    pub fn new(
        clock: MonoClock,
        shared: Arc<EngineShared>,
        rx: EngineRx,
        sink: Option<Box<dyn Sink + Send>>,
        out: SyncSender<EngineOut>,
        latency: bool,
    ) -> Engine {
        let device_available = sink.is_some();
        let mut slot = SlotSink::empty();
        if let Some(sink) = sink {
            let _ = slot.install(sink);
        }

        let config = Config::default();
        let mut owner = AudioOwner::with_first_playback_id(slot, config, 1);
        owner.set_device_available(clock.now_ms(), device_available);

        Engine {
            clock,
            shared,
            critical: rx.critical,
            ordinary: rx.ordinary,
            audition: rx.audition,
            control: rx.control,
            out,
            owner,
            config,
            table: PrewarmTable::empty(),
            selector: VariantSelector::from_entropy(),
            reported_invalid_variants: HashSet::new(),
            latency,
            session_epoch: 0,
            audition_session: false,
            audition_match_reported: false,
            muted: false,
            gate_closed: false,
            last_issued_id: 0,
            live: Vec::with_capacity(2),
            pending_clips: Vec::with_capacity(2),
            rebuild_instants: VecDeque::new(),
            need_sink_requested: false,
            replacement_pending: false,
            pending_sink: None,
            pending_objective_tone: None,
            voice: VoiceSpeech::default(),
            interface_playing: None,
            interface_cut_log: None,
            shutdown: false,
        }
    }

    /// One iteration at `now_ms` (the caller supplies the time; tests never sleep).
    /// Order: (1) drain the whole critical lane; (2) drain up to 32 control messages;
    /// (3) drain up to 16 ordinary ticks; (4) `owner.pump_sink_events(now)` and
    /// `owner.tick(now)`, convert `drain_notices()` into outputs; (5) consider one
    /// audition only after game audio; (6) store the atomics of
    /// `EngineShared` (heartbeat_ms = now_ms, muted, device_available, lease_active, fence).
    /// Returns how long the caller may park: 10 ms while the owner has an active playback or
    /// a visual, otherwise 250 ms.
    ///
    /// `step` never panics: the body runs under `catch_unwind`; on a caught panic the engine
    /// increments `shared.rebuilds`, hands the old sink to `EngineOut::ReleaseSink`, rebuilds
    /// the owner with `AudioOwner::with_first_playback_id(SlotSink::empty(), config,
    /// last_issued_id + 1)`, re-applies mute, session and table, emits `EngineOut::NeedSink`,
    /// emits `ended cancelled_device_lost` for the playback that was live, and returns.
    /// More than 3 rebuilds within 60,000 ms sets `shared.degraded`: from then on every request
    /// is recorded `channel_busy` without touching a sink, until the process restarts.
    pub fn step(&mut self, now_ms: u64) -> Duration {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.step_body(now_ms)));
        if result.is_err() {
            self.rebuild_after_panic(now_ms);
        }

        self.publish_shared(now_ms);
        self.wait_duration(now_ms)
    }

    /// Mirror the required-sign-in output gate into the owner's mute. One atomic read per step;
    /// closing cuts live playback exactly like a mute, opening restores the user's own mute state.
    fn sync_output_gate(&mut self, now_ms: u64) {
        let closed = !self.shared.output_open();
        if closed != self.gate_closed {
            self.gate_closed = closed;
            self.owner.set_muted(now_ms, self.silenced());
            self.drain_notices();
        }
    }

    fn silenced(&self) -> bool {
        self.muted || self.gate_closed
    }

    fn step_body(&mut self, now_ms: u64) {
        if !self.shutdown {
            self.sync_output_gate(now_ms);
            let match_active = self.shared.audition_match_active();
            if match_active {
                self.stop_audition(now_ms, false);
            }
            if match_active != self.audition_match_reported
                && self.try_output(EngineOut::AuditionMatchChanged(match_active))
            {
                self.audition_match_reported = match_active;
            }
            self.service_voice_cancel(now_ms);
            let mut real_event_seen = false;
            if !self.is_degraded()
                && (self.owner.sink().is_empty()
                    || self.replacement_pending
                    || !self.owner.device_available())
            {
                self.request_sink_if_needed();
            }

            while let Ok(message) = self.critical.try_recv() {
                real_event_seen |= !message.events.is_empty();
                self.handle_tick(message, now_ms);
            }

            for _ in 0..CONTROL_BUDGET {
                match self.control.try_recv() {
                    Ok(message) => {
                        if self.handle_control(message, now_ms) {
                            break;
                        }
                    }
                    Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
                }
            }

            if !self.shutdown {
                for _ in 0..ORDINARY_BUDGET {
                    match self.ordinary.try_recv() {
                        Ok(message) => {
                            real_event_seen |= !message.events.is_empty();
                            self.handle_tick(message, now_ms);
                        }
                        Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
                    }
                }
            }

            if !self.shutdown && !self.is_degraded() {
                let was_available = self.owner.device_available();
                self.owner.pump_sink_events(now_ms);
                let device_changed = self.owner.sink_mut().take_changed();
                let is_available = self.owner.device_available();

                if was_available && !is_available {
                    let _ = self.try_output(EngineOut::DeviceLost);
                    self.drain_notices();
                    self.request_sink(true);
                } else {
                    self.drain_notices();
                }

                if device_changed {
                    self.replacement_pending = true;
                    self.request_sink_if_needed();
                }

                self.owner.tick(now_ms);
                self.drain_notices();
                self.install_pending_if_idle(now_ms);
            }

            if !self.shutdown {
                if let Ok(request) = self.audition.try_recv() {
                    let result = self.admit_audition(&request, now_ms, real_event_seen);
                    let _ = request.reply.try_send(result);
                }
            }

            if !self.shutdown {
                self.service_pending_objective_tone(now_ms);
                self.service_voice(now_ms);
            }
        }

        self.flush_interface_cut_log();
        if self.shutdown {
            self.finish_shutdown(now_ms);
        }
    }

    fn handle_control(&mut self, message: Control, now_ms: u64) -> bool {
        match message {
            Control::Session { epoch } => {
                if epoch > self.session_epoch {
                    self.session_epoch = epoch;
                    self.selector.reset_for_session(epoch);
                    self.reported_invalid_variants.clear();
                    self.owner.set_session(now_ms, epoch);
                    self.audition_session = false;
                    self.drain_notices();
                }
            }
            Control::SetMuted { muted, ack } => {
                self.muted = muted;
                self.owner.set_muted(now_ms, self.silenced());
                self.drain_notices();
                let _ = ack.try_send(muted);
            }
            Control::SwapTable { table } => {
                if table.fence != self.table.fence {
                    self.reported_invalid_variants.clear();
                }
                self.owner.set_revision(now_ms, table.fence);
                self.drain_notices();
                let old = std::mem::replace(&mut self.table, table);
                self.shared.fence.store(self.table.fence, Ordering::Relaxed);
                let _ = self.try_output(EngineOut::ReleaseTable(old));
            }
            Control::SinkReady(sink) => {
                if self.is_degraded() {
                    self.need_sink_requested = true;
                    let _ = self.try_output(EngineOut::ReleaseSink(sink));
                } else {
                    self.need_sink_requested = true;
                    if self.owner.active(now_ms).is_some() {
                        if let Some(previous) = self.pending_sink.replace(sink) {
                            let _ = self.try_output(EngineOut::ReleaseSink(previous));
                        }
                    } else {
                        self.install_sink(sink, now_ms);
                    }
                }
            }
            Control::ObjectiveTone { pcm, reply } => {
                self.queue_cue(pcm, reply, now_ms, OBJECTIVE_TONE_WAIT_MS);
            }
            Control::BoosterCue { pcm, reply } => {
                self.queue_cue(pcm, reply, now_ms, BOOSTER_CUE_WAIT_MS);
            }
            Control::RiskTestCue { pcm, reply } => {
                self.queue_cue(pcm, reply, now_ms, RISK_TEST_CUE_WAIT_MS);
            }
            Control::VoiceClause { generation, pcm } => {
                self.accept_voice_clause(generation, pcm, now_ms);
            }
            Control::InterfaceSound { cue, pcm } => {
                self.admit_interface_sound(cue, pcm, now_ms);
            }
            Control::Shutdown => {
                self.shutdown = true;
                return true;
            }
        }
        false
    }

    fn queue_cue(
        &mut self,
        pcm: Pcm,
        reply: SyncSender<ObjectiveToneOutcome>,
        now_ms: u64,
        wait_ms: u64,
    ) {
        if self.is_degraded() || !self.owner.device_available() {
            let _ = reply.try_send(ObjectiveToneOutcome::Off);
        } else if self.silenced() {
            let _ = reply.try_send(ObjectiveToneOutcome::Muted);
        } else if self.pending_objective_tone.is_some() {
            let _ = reply.try_send(ObjectiveToneOutcome::Suppressed);
        } else {
            self.pending_objective_tone = Some(PendingObjectiveTone {
                pcm,
                expires_at_ms: now_ms.saturating_add(wait_ms),
                deferred: false,
                reply,
            });
        }
    }

    /// True while a playback other than a C6 interface sound holds the channel. A C6 sound never
    /// delays another class: the owner hard-cuts it for any class that starts, so cues and speech
    /// that would wait for an idle channel do not wait for a C6 sound (VOICE-006).
    fn foreign_audio_active(&self, now_ms: u64) -> bool {
        !matches!(
            self.owner.active_class(now_ms),
            None | Some(AudioClass::Interface)
        )
    }

    /// Admit one C6 interface sound, or drop it at once. Never queued, no wait, no outcome record:
    /// the reason is a closed name sent to the log (`EngineOut::InterfaceSound`).
    fn admit_interface_sound(
        &mut self,
        cue: super::interface::InterfaceCue,
        pcm: Pcm,
        now_ms: u64,
    ) {
        self.flush_interface_cut_log();
        if self.is_degraded() {
            let _ = self.try_output(EngineOut::InterfaceSound {
                cue,
                reason: Outcome::ChannelBusy,
            });
            return;
        }
        let next = self.last_issued_id.saturating_add(1);
        let decision = self.owner.request(
            now_ms,
            Request {
                instance_id: format!("interface_s{next}"),
                event_type: None,
                // After an announcer preview the owner stays on the audition epoch until the next
                // real session event; a C6 sound follows the owner's session, not the host's.
                session_epoch: if self.audition_session {
                    AUDITION_EPOCH
                } else {
                    self.session_epoch
                },
                class: AudioClass::Interface,
                ordinary_rank: 0,
                episode: None,
                package_revision: None,
                pcm,
                visual_tail_ms: 0,
            },
        );
        // Anything the request made visible (an expiry of a waiting C2/C4 at this instant) is
        // published first, in order.
        self.drain_notices();
        let Some(decision) = decision else {
            return;
        };
        if decision.outcome == Outcome::Admitted {
            if let Some(id) = decision.playback_id {
                self.last_issued_id = self.last_issued_id.max(id.0);
                self.interface_playing = Some((id, cue));
            }
        }
        let _ = self.try_output(EngineOut::InterfaceSound {
            cue,
            reason: decision.outcome,
        });
    }

    /// Publish the held C6 cut line, if any (closed names only, never queued).
    fn flush_interface_cut_log(&mut self) {
        if let Some((cue, reason)) = self.interface_cut_log.take() {
            let _ = self.try_output(EngineOut::InterfaceSound { cue, reason });
        }
    }

    fn cut_voice(&mut self, now_ms: u64) {
        self.voice.queue.clear();
        self.voice.wait_since = None;
        self.voice.self_cut = true;
        self.owner.cancel_voice(now_ms);
        self.drain_notices();
        self.voice.self_cut = false;
    }

    fn service_voice_cancel(&mut self, now_ms: u64) {
        let seen = self.shared.voice_cancel.load(Ordering::SeqCst);
        if seen != self.voice.cancel_seen {
            self.voice.cancel_seen = seen;
            self.cut_voice(now_ms);
        }
    }

    fn accept_voice_clause(&mut self, generation: u64, pcm: Pcm, now_ms: u64) {
        if self.silenced() || self.is_degraded() || !self.owner.device_available() {
            return;
        }
        if generation < self.voice.generation {
            return;
        }
        if generation > self.voice.generation {
            self.voice.generation = generation;
            self.cut_voice(now_ms);
        }
        if self.voice.queue.len() < MAX_VOICE_QUEUE {
            self.voice.queue.push_back(pcm);
        }
    }

    /// Start the next queued clause when the channel is free. A foreign playback is waited out for
    /// at most `VOICE_WAIT_MS`; speech never replaces a game clip.
    fn service_voice(&mut self, now_ms: u64) {
        if self.voice.queue.is_empty() {
            return;
        }
        if self.silenced() || self.is_degraded() || !self.owner.device_available() {
            self.voice.queue.clear();
            self.voice.wait_since = None;
            return;
        }
        if let Some(id) = self.owner.active(now_ms) {
            if self.voice.playing == Some(id) {
                return;
            }
            // Only a C6 sound holds the channel: the voice request below cuts it, speech never
            // waits for it (EVENT-AUDIO-SPEC section 4).
            if self.foreign_audio_active(now_ms) {
                let since = *self.voice.wait_since.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) > VOICE_WAIT_MS {
                    self.voice.queue.clear();
                    self.voice.wait_since = None;
                }
                return;
            }
        }
        self.voice.playing = None;
        let Some(pcm) = self.voice.queue.pop_front() else {
            return;
        };
        let next = self.last_issued_id.saturating_add(1);
        let decision = self.owner.request(
            now_ms,
            Request {
                instance_id: format!("ev_g{}_s{}_0", AUDITION_GENERATION - 1, next),
                event_type: None,
                session_epoch: self.session_epoch,
                class: AudioClass::Voice,
                ordinary_rank: 0,
                episode: None,
                package_revision: None,
                pcm,
                visual_tail_ms: 0,
            },
        );
        self.voice.wait_since = None;
        match decision {
            Some(decision) if decision.outcome == Outcome::Admitted => {
                if let Some(id) = decision.playback_id {
                    self.last_issued_id = self.last_issued_id.max(id.0);
                    self.voice.playing = Some(id);
                }
            }
            _ => self.voice.queue.clear(),
        }
    }

    fn service_pending_objective_tone(&mut self, now_ms: u64) {
        let Some(expires_at_ms) = self
            .pending_objective_tone
            .as_ref()
            .map(|pending| pending.expires_at_ms)
        else {
            return;
        };
        if self.is_degraded() || !self.owner.device_available() {
            let Some(pending) = self.pending_objective_tone.take() else {
                return;
            };
            let _ = pending.reply.try_send(ObjectiveToneOutcome::Off);
            return;
        }
        if self.silenced() {
            let Some(pending) = self.pending_objective_tone.take() else {
                return;
            };
            let _ = pending.reply.try_send(ObjectiveToneOutcome::Muted);
            return;
        }
        if now_ms > expires_at_ms {
            let Some(pending) = self.pending_objective_tone.take() else {
                return;
            };
            let _ = pending.reply.try_send(ObjectiveToneOutcome::Suppressed);
            return;
        }
        if self.foreign_audio_active(now_ms) {
            if let Some(pending) = self.pending_objective_tone.as_mut() {
                pending.deferred = true;
            }
            return;
        }
        let Some(pending) = self.pending_objective_tone.take() else {
            return;
        };
        let next = self.last_issued_id.saturating_add(1);
        let decision = self.owner.request(
            now_ms,
            Request {
                instance_id: format!("ev_g{}_s{}_0", AUDITION_GENERATION - 1, next),
                event_type: None,
                session_epoch: self.session_epoch,
                class: AudioClass::Voice,
                ordinary_rank: 0,
                episode: None,
                package_revision: None,
                pcm: pending.pcm,
                visual_tail_ms: 0,
            },
        );
        let outcome = match decision {
            Some(decision) if decision.outcome == Outcome::Admitted => {
                if let Some(id) = decision.playback_id {
                    self.last_issued_id = self.last_issued_id.max(id.0);
                }
                if pending.deferred {
                    ObjectiveToneOutcome::DeferredPlayed
                } else {
                    ObjectiveToneOutcome::Played
                }
            }
            _ => ObjectiveToneOutcome::Suppressed,
        };
        let _ = pending.reply.try_send(outcome);
    }

    fn handle_tick(&mut self, message: TickMsg, now_ms: u64) {
        if !message.events.is_empty() {
            self.stop_audition(now_ms, true);
        }
        if message.session_epoch > self.session_epoch {
            self.session_epoch = message.session_epoch;
            self.selector.reset_for_session(message.session_epoch);
            self.reported_invalid_variants.clear();
            self.owner.set_session(now_ms, message.session_epoch);
            self.drain_notices();
        }

        let mut critical = Vec::new();
        let mut ordinary = Vec::new();

        for (position, event) in message.events.iter().cloned().enumerate() {
            let key = instance_id(message.generation, message.sequence, position);
            if crate::intake::EVENT_UNAVAILABLE.contains(&event.id)
                || crate::media::inventory::EVENTS_PENDING_LIVE_CAPTURE.contains(&event.id)
            {
                self.record_pre_owner(
                    &message,
                    event,
                    &key,
                    Outcome::DetectorUnavailable,
                    None,
                    now_ms,
                );
            } else if !event.id.voiced() {
                self.record_pre_owner(&message, event, &key, Outcome::NotVoiced, None, now_ms);
            } else if event.id.is_critical() {
                critical.push((event, key));
            } else {
                ordinary.push((event, key));
            }
        }

        for (event, key) in critical {
            self.handle_voiced_event(&message, event, key, now_ms);
        }

        let table = Arc::clone(&self.table);
        let mut mapped_ordinary = Vec::with_capacity(ordinary.len());
        for (event, key) in ordinary {
            let ready = match table.lookup_binding(event.id, event.tier) {
                crate::audio::resolve::BindingLookup::Ready { .. } => true,
                crate::audio::resolve::BindingLookup::Variants { binding, .. } => binding
                    .eligible_indices(message.own_hero.as_deref())
                    .iter()
                    .any(|index| {
                        binding
                            .variants
                            .get(*index)
                            .is_some_and(|variant| variant.media.is_ok())
                    }),
                crate::audio::resolve::BindingLookup::Unmapped => false,
                crate::audio::resolve::BindingLookup::Invalid => false,
            };
            if ready {
                mapped_ordinary.push((event, key));
            } else {
                let outcome = match table.lookup_binding(event.id, event.tier) {
                    crate::audio::resolve::BindingLookup::Unmapped => Outcome::Unmapped,
                    crate::audio::resolve::BindingLookup::Variants { binding, .. }
                        if binding
                            .eligible_indices(message.own_hero.as_deref())
                            .is_empty() =>
                    {
                        Outcome::Unmapped
                    }
                    _ => Outcome::InvalidMedia,
                };
                self.record_pre_owner(&message, event.clone(), &key, outcome, None, now_ms);
                self.report_invalid_variants(event, message.own_hero.as_deref());
            }
        }

        let arbitration_inputs: Vec<Event> = mapped_ordinary
            .iter()
            .map(|(event, _)| event.clone())
            .collect();
        let arbitration = arbitrate(&arbitration_inputs);
        let mut used = vec![false; mapped_ordinary.len()];
        let winner_position = arbitration
            .winner
            .and_then(|winner| Self::find_event_position(&mapped_ordinary, &used, winner));
        if let Some(position) = winner_position {
            if let Some(is_used) = used.get_mut(position) {
                *is_used = true;
            }
        }

        for dropped in arbitration.dropped {
            if let Some(position) =
                Self::find_event_position(&mapped_ordinary, &used, dropped.event)
            {
                if let Some(is_used) = used.get_mut(position) {
                    *is_used = true;
                }
                if let Some((event, key)) = mapped_ordinary.get(position) {
                    self.record_pre_owner(
                        &message,
                        event.clone(),
                        key,
                        Outcome::LowerRankSameTick,
                        None,
                        now_ms,
                    );
                }
            }
        }

        if let Some(position) = winner_position {
            if let Some((event, key)) = mapped_ordinary.get(position) {
                self.handle_voiced_event(&message, event.clone(), key.clone(), now_ms);
            }
        }
    }

    fn find_event_position(
        events: &[(Event, String)],
        used: &[bool],
        event: Event,
    ) -> Option<usize> {
        events
            .iter()
            .enumerate()
            .find_map(|(position, (candidate, _))| {
                let already_used = match used.get(position) {
                    Some(value) => *value,
                    None => true,
                };
                if !already_used && *candidate == event {
                    Some(position)
                } else {
                    None
                }
            })
    }

    fn handle_voiced_event(&mut self, message: &TickMsg, event: Event, key: String, now_ms: u64) {
        self.request_voiced_event(message, event.clone(), key, now_ms);
        if message.session_epoch == self.session_epoch {
            self.report_invalid_variants(event, message.own_hero.as_deref());
        }
    }

    fn report_invalid_variants(&mut self, event: Event, own_hero: Option<&str>) {
        let table = Arc::clone(&self.table);
        let BindingLookup::Variants {
            bound_tier,
            binding,
        } = table.lookup_binding(event.id, event.tier)
        else {
            return;
        };
        for index in binding.eligible_indices(own_hero) {
            let Some(variant) = binding.variants.get(index) else {
                continue;
            };
            let Err(reason) = &variant.media else {
                continue;
            };
            if *reason == PREWARM_CAP_REASON {
                continue;
            }
            let key = (event.id, bound_tier, index);
            if self.reported_invalid_variants.contains(&key) {
                continue;
            }
            if self.try_output(EngineOut::ClipVariantInvalid {
                event_id: event.id,
                tier: bound_tier,
                variant_id: variant.variant_id.clone(),
                clip_id: variant.clip_id.clone(),
                reason,
            }) {
                self.reported_invalid_variants.insert(key);
            }
        }
    }

    fn request_voiced_event(&mut self, message: &TickMsg, event: Event, key: String, now_ms: u64) {
        let event_type = event.id.as_str();
        let class = class_of(event.id);
        let fade_preemption_candidate = if class != AudioClass::Voice {
            self.owner.active(now_ms).and_then(|active_id| {
                self.live
                    .iter()
                    .find(|live| live.id == active_id)
                    .filter(|live| {
                        if live.decision.class != AudioClass::Ordinary {
                            return false;
                        }
                        match class {
                            AudioClass::Critical | AudioClass::Correction | AudioClass::Notice => {
                                true
                            }
                            AudioClass::Ordinary => {
                                event.id.rank().unwrap_or_default() > live.ordinary_rank
                            }
                            AudioClass::Voice | AudioClass::Interface => false,
                        }
                    })
                    .and_then(|live| {
                        live.decision.event_type.as_ref().map(|from_event| {
                            (active_id, from_event.clone(), event_type.to_owned())
                        })
                    })
            })
        } else {
            None
        };
        let selected = match self.selector.select_for_hero(
            &self.table,
            event.id,
            event.tier,
            message.session_epoch,
            message.own_hero.as_deref(),
        ) {
            Ok(selected) => selected,
            Err(failure) => {
                self.record_pre_owner(message, event, &key, failure.into(), None, now_ms);
                return;
            }
        };

        if self.is_degraded() {
            self.record_pre_owner(
                message,
                event,
                &key,
                Outcome::ChannelBusy,
                Some(variant_log(&selected)),
                now_ms,
            );
            return;
        }

        let request = Request {
            instance_id: key.clone(),
            event_type: Some(event_type.to_owned()),
            session_epoch: message.session_epoch,
            class,
            ordinary_rank: event.id.rank().unwrap_or_default(),
            episode: if class == AudioClass::Critical {
                Some(key.clone())
            } else {
                None
            },
            package_revision: Some(self.table.fence),
            pcm: selected.media.pcm.clone(),
            visual_tail_ms: selected.media.visual_tail_ms,
        };

        let t2 = Instant::now();
        let t2_us = Self::offset_us(message.arrival, t2);
        let decision = self.request_playback(now_ms, request);
        let t3 = Instant::now();
        let t3p_us = Self::offset_us(message.arrival, t3);

        if let Some(mut decision) = decision {
            let notices = self.owner.drain_notices();
            let fade_preemption = fade_preemption_candidate.filter(|(active_id, _, _)| {
                notices.iter().any(|notice| {
                    matches!(
                        notice,
                        Notice::Cancelled {
                            id,
                            reason: CancelReason::Preempted,
                            ..
                        } if id == active_id
                    )
                })
            });
            self.publish_notices_batch(notices, false);
            let admitted = decision.outcome == Outcome::Admitted;
            let id = decision.playback_id;
            let decision_instance_id = decision.instance_id.clone();
            let source_install_id = selected
                .source
                .as_ref()
                .map(|source| source.install_id.as_ref())
                .or_else(|| self.table.install_id.as_deref());
            decision.package_revision = source_install_id.and_then(Self::install_id_number);
            if let Some((_, from_event, to_event)) = fade_preemption {
                let _ = self.try_output(EngineOut::ClipPreempted {
                    from_event,
                    to_event,
                    fade_ms: PREEMPT_FADE_MS,
                });
            }
            self.handle_decision(
                decision,
                Some(&selected),
                event.tier,
                message.game_clock_seconds,
            );
            if admitted && self.latency {
                let _ = self.try_output(EngineOut::Latency {
                    instance_id: decision_instance_id,
                    event_type: Some(event_type.to_owned()),
                    t0_ms: self.clock.ms_at(message.arrival),
                    t1_us: Self::offset_us(message.arrival, message.detected),
                    t2_us,
                    t3p_us,
                });
            }
            if let Some(id) = id {
                self.last_issued_id = self.last_issued_id.max(id.0);
            }
        } else {
            // A replacement emits the previous request's decision immediately.
            // Drain it before associating this request's clip with the queue slot.
            self.drain_notices();
            self.remember_pending_clip(
                &key,
                event.tier,
                selected.clone(),
                message.game_clock_seconds,
            );
            if class == AudioClass::Ordinary {
                let _ = self.try_output(EngineOut::ClipQueued {
                    event_id: event_type.to_owned(),
                    tier: event.tier,
                    variant: variant_log(&selected),
                });
            }
        }
    }

    fn resolve_audition_clip(
        &self,
        event: Event,
        variant_id: Option<&str>,
    ) -> Result<SelectedClip, SelectionFailure> {
        match variant_id {
            Some(variant_id) => {
                VariantSelector::by_id(&self.table, event.id, event.tier, variant_id)
            }
            None => VariantSelector::first_ready(&self.table, event.id, event.tier),
        }
    }

    fn request_playback(&mut self, now_ms: u64, request: Request) -> Option<Decision> {
        self.last_issued_id = self.last_issued_id.saturating_add(1);
        self.owner.request(now_ms, request)
    }

    fn admit_audition(
        &mut self,
        audition: &AuditionRequest,
        now_ms: u64,
        real_event_seen: bool,
    ) -> Result<(), AuditionRefusal> {
        if self.shared.audition_match_active() {
            return Err(AuditionRefusal::MatchActive);
        }
        if real_event_seen
            || self.is_degraded()
            || self.foreign_audio_active(now_ms)
            || self.owner.visual(now_ms).is_some()
        {
            return Err(AuditionRefusal::Busy);
        }
        let mut clip = if let Some(selected) = audition.selected.as_ref() {
            if audition.overlay {
                return Err(AuditionRefusal::ActivePack);
            }
            if self
                .table
                .equipped
                .iter()
                .any(|id| id.as_ref() == audition.install_id)
                && selected
                    .source
                    .as_ref()
                    .is_none_or(|source| source.install_id.as_ref() != audition.install_id)
            {
                return Err(AuditionRefusal::VariantUnavailable);
            }
            if selected.event_id != audition.event.id
                || selected.bound_tier != audition.event.tier
                || selected.variant_id != audition.variant_id.as_deref().unwrap_or("")
            {
                return Err(AuditionRefusal::VariantUnavailable);
            }
            selected.clone()
        } else {
            if !self
                .table
                .equipped
                .iter()
                .any(|id| id.as_ref() == audition.install_id)
            {
                return Err(AuditionRefusal::MediaStateUnknown);
            }
            self.resolve_audition_clip(audition.event.clone(), audition.variant_id.as_deref())
                .map_err(|failure| match failure {
                    SelectionFailure::Unmapped => AuditionRefusal::Unmapped,
                    SelectionFailure::InvalidMedia => AuditionRefusal::MediaStateUnknown,
                    SelectionFailure::VariantUnavailable => AuditionRefusal::VariantUnavailable,
                })?
        };
        if !audition.overlay {
            clip.media.visual_url = None;
            clip.media.visual_tail_ms = 0;
        }
        let source_revision = Self::install_id_number(&audition.install_id)
            .ok_or(AuditionRefusal::MediaStateUnknown)?;
        let request = Request {
            instance_id: instance_id(AUDITION_GENERATION, audition.sequence, 0),
            event_type: Some("audition".to_owned()),
            session_epoch: AUDITION_EPOCH,
            class: AudioClass::Ordinary,
            ordinary_rank: 0,
            episode: None,
            // The owner uses the active table fence to admit and cancel audio.
            package_revision: Some(self.table.fence),
            pcm: clip.media.pcm.clone(),
            visual_tail_ms: clip.media.visual_tail_ms,
        };
        if Instant::now() >= audition.expires_at {
            return Err(AuditionRefusal::Busy);
        }
        if self.shared.audition_match_active() {
            return Err(AuditionRefusal::MatchActive);
        }
        // A tick can arrive while the sink is polled after the lane drains.
        let pending_tick = self
            .critical
            .try_recv()
            .or_else(|_| self.ordinary.try_recv());
        if let Ok(message) = pending_tick {
            self.handle_tick(message, now_ms);
            return Err(AuditionRefusal::Busy);
        }
        self.owner.set_session(now_ms, AUDITION_EPOCH);
        self.audition_session = true;
        let decision = self.request_playback(now_ms, request);
        self.drain_notices();
        match decision {
            Some(mut decision) if decision.outcome == Outcome::Admitted => {
                // Report the host epoch and the pack that supplied the clip.
                decision.session_epoch = audition.session_epoch;
                decision.package_revision = Some(source_revision);
                self.handle_decision(decision, Some(&clip), audition.event.tier, None);
                Ok(())
            }
            decision => {
                self.stop_audition(now_ms, false);
                if decision.is_some_and(|decision| decision.outcome == Outcome::Muted) {
                    Err(AuditionRefusal::Muted)
                } else {
                    Err(AuditionRefusal::Busy)
                }
            }
        }
    }

    fn install_id_number(install_id: &str) -> Option<u64> {
        let digits = install_id.strip_prefix("ins_")?;
        if digits.len() != 10 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok().filter(|value| *value > 0)
    }

    fn stop_audition(&mut self, now_ms: u64, preempted: bool) {
        if self.audition_session {
            self.audition_session = false;
            self.owner.set_session(now_ms, self.session_epoch);
            self.publish_notices(preempted);
        }
    }

    fn record_pre_owner(
        &mut self,
        message: &TickMsg,
        event: Event,
        key: &str,
        outcome: Outcome,
        variant: Option<ClipVariantLog>,
        now_ms: u64,
    ) {
        let revision = if self.table.fence == 0 {
            None
        } else {
            Some(self.table.fence)
        };
        let details = outcome_details(event.tier, variant.as_ref(), message.game_clock_seconds);
        if let Some(value) = pre_owner_record(
            key,
            Some(event.id.as_str()),
            message.session_epoch,
            class_of(event.id),
            outcome,
            revision,
            now_ms,
            &details,
        ) {
            let _ = self.try_output(EngineOut::Outcome(value));
        } else {
            Self::increment_u64(&self.shared.out_dropped);
        }
        self.emit_clip_dropped(event.id.as_str(), event.tier, outcome, variant);
    }

    fn handle_decision(
        &mut self,
        decision: Decision,
        clip: Option<&SelectedClip>,
        tier: Option<u8>,
        game_clock_seconds: Option<u64>,
    ) {
        let clip_log = clip.map(variant_log);
        let details = outcome_details(tier, clip_log.as_ref(), game_clock_seconds);
        if decision.outcome == Outcome::Admitted {
            if decision.event_type.as_deref() != Some("audition") {
                if let Some(clip) = clip {
                    self.selector.record_played(clip);
                }
            }
            if let Some(id) = decision.playback_id {
                let audio_ends_at_ms = clip.and_then(|clip| {
                    decision
                        .decided_at_ms
                        .checked_add(u64::from(clip.media.audio_ms))
                });
                self.remember_live(
                    id,
                    decision.clone(),
                    clip.map_or(0, |clip| clip.event_id.rank().unwrap_or_default()),
                    audio_ends_at_ms,
                    clip.map(|clip| clip.media.pcm.len() as u64),
                    details.clone(),
                );
                self.last_issued_id = self.last_issued_id.max(id.0);
            }
        }

        let playback_end = (decision.outcome == Outcome::Preempted).then_some(PlaybackEnd::Cut);
        match record(&decision, &details, playback_end) {
            Some(value) => {
                let _ = self.try_output(EngineOut::Outcome(value));
            }
            None => Self::increment_u64(&self.shared.out_dropped),
        }
        if decision.outcome != Outcome::Admitted && decision.class != AudioClass::Voice {
            if let Some(event_id) = decision.event_type.as_deref() {
                self.emit_clip_dropped(event_id, tier, decision.outcome, clip.map(variant_log));
            }
        }
        if decision.outcome == Outcome::Admitted {
            if let Some(clip) = clip {
                if decision.event_type.as_deref() != Some("audition") {
                    if let Some(event_id) = decision.event_type.as_deref() {
                        let _ = self.try_output(EngineOut::ClipPlayed {
                            event_id: event_id.to_owned(),
                            variant: variant_log(clip),
                        });
                    }
                }
                if let Some(value) = playback_started(&decision, &clip.media) {
                    let _ = self.try_output(EngineOut::Playback(value));
                } else {
                    Self::increment_u64(&self.shared.out_dropped);
                }
            }
        }
    }

    fn emit_clip_dropped(
        &mut self,
        event_id: &str,
        tier: Option<u8>,
        outcome: Outcome,
        variant: Option<ClipVariantLog>,
    ) {
        if event_id == "audition" {
            return;
        }
        let _ = self.try_output(EngineOut::ClipDropped {
            event_id: event_id.to_owned(),
            tier,
            outcome,
            variant,
        });
    }

    fn remember_pending_clip(
        &mut self,
        instance_id: &str,
        tier: Option<u8>,
        selected: SelectedClip,
        game_clock_seconds: Option<u64>,
    ) {
        if let Some(position) = self
            .pending_clips
            .iter()
            .position(|pending| pending.instance_id == instance_id)
        {
            self.pending_clips.remove(position);
        }
        self.pending_clips.push(PendingClip {
            instance_id: instance_id.to_owned(),
            tier,
            selected,
            game_clock_seconds,
        });
    }

    fn take_pending_clip(&mut self, instance_id: &str) -> Option<PendingClip> {
        let position = self
            .pending_clips
            .iter()
            .position(|pending| pending.instance_id == instance_id)?;
        Some(self.pending_clips.remove(position))
    }

    fn remember_live(
        &mut self,
        id: PlaybackId,
        decision: Decision,
        ordinary_rank: u32,
        audio_ends_at_ms: Option<u64>,
        expected_frames: Option<u64>,
        details: OutcomeDetails,
    ) {
        self.remove_live(id);
        if self.live.len() < 2 {
            self.live.push(LivePlayback {
                id,
                decision,
                ordinary_rank,
                audio_ends_at_ms,
                expected_frames,
                details,
            });
        }
    }

    fn remove_live(&mut self, id: PlaybackId) -> Option<LivePlayback> {
        let mut removed = None;
        self.live.retain(|live| {
            if removed.is_none() && live.id == id {
                removed = Some(LivePlayback {
                    id: live.id,
                    decision: live.decision.clone(),
                    ordinary_rank: live.ordinary_rank,
                    audio_ends_at_ms: live.audio_ends_at_ms,
                    expected_frames: live.expected_frames,
                    details: live.details.clone(),
                });
                false
            } else {
                true
            }
        });
        removed
    }

    fn drain_notices(&mut self) {
        self.publish_notices(false);
    }

    fn drain_panic_decisions(&mut self) {
        for notice in self.owner.drain_notices() {
            if let Notice::Decided(decision) = notice {
                let pending = self.take_pending_clip(&decision.instance_id);
                self.handle_decision(
                    decision,
                    pending.as_ref().map(|pending| &pending.selected),
                    pending.as_ref().and_then(|pending| pending.tier),
                    pending
                        .as_ref()
                        .and_then(|pending| pending.game_clock_seconds),
                );
            }
        }
    }

    fn publish_notices(&mut self, preempting_audition: bool) {
        let notices = self.owner.drain_notices();
        self.publish_notices_batch(notices, preempting_audition);
    }

    fn publish_notices_batch(&mut self, notices: Vec<Notice>, preempting_audition: bool) {
        for notice in notices {
            match notice {
                Notice::Decided(decision) => {
                    let pending = self.take_pending_clip(&decision.instance_id);
                    self.handle_decision(
                        decision,
                        pending.as_ref().map(|pending| &pending.selected),
                        pending.as_ref().and_then(|pending| pending.tier),
                        pending
                            .as_ref()
                            .and_then(|pending| pending.game_clock_seconds),
                    );
                }
                Notice::Finished { id, .. } if self.is_interface_playing(id) => {
                    // A C6 sound ends without a record, a playback event or a visual: nothing
                    // to publish (EVENT-AUDIO-SPEC section 4).
                    let _ = self.take_interface_playing(id);
                }
                Notice::Cancelled { id, reason, .. } if self.is_interface_playing(id) => {
                    if let Some((_, cue)) = self.take_interface_playing(id) {
                        // The cut of a C6 sound is only a closed reason name in a log line.
                        let reason = match reason {
                            CancelReason::Preempted => Some(Outcome::Preempted),
                            // An announcer preview cuts a C6 like any ordinary clip would.
                            CancelReason::SessionFence if preempting_audition => {
                                Some(Outcome::Preempted)
                            }
                            CancelReason::Muted => Some(Outcome::Muted),
                            _ => None,
                        };
                        if let Some(reason) = reason {
                            // Held to the end of the step: see `interface_cut_log`.
                            self.flush_interface_cut_log();
                            self.interface_cut_log = Some((cue, reason));
                        }
                    }
                }
                Notice::Finished { id, at_ms } => {
                    if self.voice.playing == Some(id) {
                        self.voice.playing = None;
                    }
                    let live = self.remove_live(id);
                    if let Some(live) = live.as_ref() {
                        let _ = self.try_output(EngineOut::PlaybackEnd {
                            playback_id: id,
                            instance_id: live.decision.instance_id.clone(),
                            end: PlaybackEnd::Finished,
                        });
                    }
                    let _ = self.try_output(EngineOut::Playback(playback_ended(
                        id,
                        EndReason::Finished,
                        at_ms,
                    )));
                    if let Some(live) = live.as_ref() {
                        self.emit_clip_finished(live, "finished");
                    }
                }
                Notice::Cancelled { id, reason, at_ms } => {
                    if self.voice.playing == Some(id) {
                        self.voice.playing = None;
                        self.voice.queue.clear();
                        if reason == CancelReason::Preempted && !self.voice.self_cut {
                            let level = match self.owner.active_class(at_ms) {
                                Some(AudioClass::Critical | AudioClass::Correction) => 2,
                                _ => 1,
                            };
                            self.shared.voice_preempt.fetch_max(level, Ordering::SeqCst);
                        }
                    }
                    let live = self.remove_live(id);
                    let reason = if preempting_audition
                        && reason == CancelReason::SessionFence
                        && live
                            .as_ref()
                            .and_then(|live| live.decision.event_type.as_deref())
                            == Some("audition")
                    {
                        CancelReason::Preempted
                    } else {
                        reason
                    };
                    let audio_still_running = live.as_ref().is_none_or(|live| {
                        live.audio_ends_at_ms
                            .is_none_or(|end_at_ms| at_ms < end_at_ms)
                    });
                    let playback_end = if !audio_still_running {
                        PlaybackEnd::Finished
                    } else if reason == CancelReason::DeviceLost {
                        PlaybackEnd::Failed
                    } else {
                        PlaybackEnd::Cut
                    };
                    if let Some(live) = live.as_ref() {
                        let _ = self.try_output(EngineOut::PlaybackEnd {
                            playback_id: id,
                            instance_id: live.decision.instance_id.clone(),
                            end: playback_end,
                        });
                    }
                    let _ = self.try_output(EngineOut::Playback(playback_ended(
                        id,
                        EndReason::Cancelled(reason),
                        at_ms,
                    )));
                    let finished_reason = match reason {
                        CancelReason::Preempted => "interrupted",
                        CancelReason::SessionFence => "cancelled_session",
                        CancelReason::RevisionFence => "cancelled_revision",
                        CancelReason::Muted => "cancelled_muted",
                        CancelReason::DeviceLost => "cancelled_device_lost",
                    };
                    if reason == CancelReason::Preempted {
                        if let Some(live) = live.as_ref() {
                            let before_audio_end = live
                                .audio_ends_at_ms
                                .is_none_or(|audio_ends_at_ms| at_ms < audio_ends_at_ms);
                            if before_audio_end {
                                if let Some(value) =
                                    preempted_record(&live.decision, at_ms, &live.details)
                                {
                                    let _ = self.try_output(EngineOut::Outcome(value));
                                } else {
                                    Self::increment_u64(&self.shared.out_dropped);
                                }
                            }
                        }
                    }
                    if let Some(live) = live.as_ref() {
                        self.emit_clip_finished(live, finished_reason);
                    }
                }
            }
        }
    }

    fn is_interface_playing(&self, id: PlaybackId) -> bool {
        self.interface_playing
            .is_some_and(|(playing, _)| playing == id)
    }

    fn take_interface_playing(
        &mut self,
        id: PlaybackId,
    ) -> Option<(PlaybackId, super::interface::InterfaceCue)> {
        if self
            .interface_playing
            .is_some_and(|(playing, _)| playing == id)
        {
            self.interface_playing.take()
        } else {
            None
        }
    }

    fn emit_clip_finished(&mut self, live: &LivePlayback, reason: &str) {
        let Some(event_id) = live.decision.event_type.as_deref() else {
            return;
        };
        let _ = self.try_output(EngineOut::ClipFinished {
            event_id: event_id.to_owned(),
            reason: reason.to_owned(),
            expected_frames: live.expected_frames,
            native_snapshot: super::diagnostics::native_playback_snapshot_json(live.id.0),
            render_thread_priority: super::diagnostics::render_thread_priority(),
        });
    }

    fn install_sink(&mut self, sink: Box<dyn Sink + Send>, now_ms: u64) {
        if let Some(previous) = self.owner.sink_mut().install(sink) {
            let _ = self.try_output(EngineOut::ReleaseSink(previous));
        }
        self.owner.set_device_available(now_ms, true);
        self.drain_notices();
        self.need_sink_requested = false;
        self.replacement_pending = false;
    }

    fn install_pending_if_idle(&mut self, now_ms: u64) {
        if self.is_degraded() || self.owner.active(now_ms).is_some() {
            return;
        }
        if let Some(sink) = self.pending_sink.take() {
            self.install_sink(sink, now_ms);
        }
    }

    fn request_sink_if_needed(&mut self) {
        if !self.need_sink_requested {
            self.request_sink(false);
        }
    }

    fn request_sink(&mut self, force: bool) {
        if force || !self.need_sink_requested {
            self.need_sink_requested = self.try_output(EngineOut::NeedSink);
        }
    }

    fn finish_shutdown(&mut self, now_ms: u64) {
        if let Some(pending) = self.pending_objective_tone.take() {
            let _ = pending.reply.try_send(ObjectiveToneOutcome::Off);
        }
        self.owner.stop(now_ms);
        self.drain_notices();
        let replacement = AudioOwner::with_first_playback_id(
            SlotSink::empty(),
            self.config,
            self.last_issued_id.saturating_add(1).max(1),
        );
        let mut old_owner = std::mem::replace(&mut self.owner, replacement);
        let current_sink = old_owner.sink_mut().take();
        drop(old_owner);
        if let Some(sink) = current_sink {
            let _ = self.try_output(EngineOut::ReleaseSink(sink));
        }
        if let Some(sink) = self.pending_sink.take() {
            let _ = self.try_output(EngineOut::ReleaseSink(sink));
        }
        self.owner.set_device_available(now_ms, false);
        self.live.clear();
    }

    fn rebuild_after_panic(&mut self, now_ms: u64) {
        if let Some(pending) = self.pending_objective_tone.take() {
            let _ = pending.reply.try_send(ObjectiveToneOutcome::Off);
        }
        self.owner.stop(now_ms);
        self.drain_panic_decisions();
        self.audition_session = false;
        let _ =
            self.shared
                .rebuilds
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                    Some(current.saturating_add(1))
                });

        while self
            .rebuild_instants
            .front()
            .is_some_and(|instant| now_ms.saturating_sub(*instant) > REBUILD_WINDOW_MS)
        {
            let _ = self.rebuild_instants.pop_front();
        }
        self.rebuild_instants.push_back(now_ms);
        if self.rebuild_instants.len() > MAX_REBUILDS_IN_WINDOW {
            self.shared.degraded.store(true, Ordering::Relaxed);
        }

        let live = std::mem::take(&mut self.live);
        self.interface_playing = None;
        self.interface_cut_log = None;
        let next_id = match self.last_issued_id.checked_add(1) {
            Some(value) => value,
            None => {
                self.shared.degraded.store(true, Ordering::Relaxed);
                u64::MAX
            }
        };

        let replacement =
            AudioOwner::with_first_playback_id(SlotSink::empty(), self.config, next_id);
        let mut old_owner = std::mem::replace(&mut self.owner, replacement);
        let old_sink = old_owner.sink_mut().take();
        drop(old_owner);
        if let Some(sink) = old_sink {
            let _ = self.try_output(EngineOut::ReleaseSink(sink));
        }
        if let Some(sink) = self.pending_sink.take() {
            let _ = self.try_output(EngineOut::ReleaseSink(sink));
        }

        self.owner.set_muted(now_ms, self.silenced());
        self.owner.set_session(now_ms, self.session_epoch);
        self.owner.set_revision(now_ms, self.table.fence);
        self.owner.set_device_available(now_ms, false);
        let _ = self.owner.drain_notices();
        self.need_sink_requested = false;
        self.replacement_pending = false;
        self.request_sink(true);
        for playback in live {
            let _ = self.try_output(EngineOut::Playback(playback_ended(
                playback.id,
                EndReason::Cancelled(CancelReason::DeviceLost),
                now_ms,
            )));
        }
    }

    fn publish_shared(&self, now_ms: u64) {
        self.shared.heartbeat_ms.store(now_ms, Ordering::Relaxed);
        self.shared.muted.store(self.muted, Ordering::Relaxed);
        self.shared
            .device_available
            .store(self.owner.device_available(), Ordering::Relaxed);
        // A C6 interface sound uses no media package, so it does not hold the lease.
        let lease_active = self.foreign_audio_active(now_ms) || self.owner.visual(now_ms).is_some();
        self.shared
            .lease_active
            .store(lease_active, Ordering::Relaxed);
        self.shared.fence.store(self.table.fence, Ordering::Relaxed);
    }

    fn wait_duration(&self, now_ms: u64) -> Duration {
        if !self.shutdown
            && (self.owner.active(now_ms).is_some() || self.owner.visual(now_ms).is_some())
        {
            Duration::from_millis(10)
        } else {
            Duration::from_millis(250)
        }
    }

    fn is_degraded(&self) -> bool {
        self.shared.degraded.load(Ordering::Relaxed)
    }

    fn offset_us(origin: Instant, instant: Instant) -> u64 {
        match instant.checked_duration_since(origin) {
            Some(duration) => {
                let micros = duration.as_micros();
                if micros > u128::from(u64::MAX) {
                    u64::MAX
                } else {
                    // The checked bound makes the narrowing conversion lossless.
                    micros as u64
                }
            }
            None => 0,
        }
    }

    fn try_output(&mut self, output: EngineOut) -> bool {
        match self.out.try_send(output) {
            Ok(()) => true,
            Err(TrySendError::Full(output)) => {
                Self::increment_u64(&self.shared.out_dropped);
                Self::release_resource_off_thread(output);
                false
            }
            Err(TrySendError::Disconnected(output)) => {
                Self::increment_u64(&self.shared.out_dropped);
                Self::release_resource_off_thread(output);
                false
            }
        }
    }

    fn release_resource_off_thread(output: EngineOut) {
        if matches!(
            &output,
            EngineOut::ReleaseSink(_) | EngineOut::ReleaseTable(_)
        ) {
            let retained = std::mem::ManuallyDrop::new(output);
            let _ = thread::Builder::new()
                .name(String::from("audio-resource-release"))
                .spawn(move || drop(std::mem::ManuallyDrop::into_inner(retained)));
        }
    }

    fn increment_u64(counter: &AtomicU64) {
        let _ = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            Some(current.saturating_add(1))
        });
    }

    /// Spawn the engine thread (name `audio-engine`): inside the thread it creates the lanes
    /// with its own `Thread` handle, sends the `EngineTx` back, then loops
    /// `step(clock.now_ms())` + `park_timeout(returned wait)` until `Control::Shutdown`.
    /// The sink is `None` at spawn: the supervisor answers `EngineOut::NeedSink` with
    /// `Control::SinkReady`.
    pub fn spawn(
        clock: MonoClock,
        shared: Arc<EngineShared>,
        out: SyncSender<EngineOut>,
        latency: bool,
    ) -> io::Result<(EngineTx, JoinHandle<()>)> {
        let (tx_sender, tx_receiver) = mpsc::sync_channel(1);
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let worker = thread::Builder::new()
            .name(String::from("audio-engine"))
            .spawn(move || {
                let (tx, rx) = super::lanes::lanes(thread::current(), shared.clone());
                let mut engine = Engine::new(clock, shared, rx, None, out, latency);
                if tx_sender.try_send(tx).is_err() {
                    return;
                }

                loop {
                    if worker_cancelled.load(Ordering::Relaxed) {
                        break;
                    }
                    if engine.shutdown {
                        break;
                    } else {
                        let wait = engine.step(clock.now_ms());
                        if !engine.shutdown {
                            thread::park_timeout(wait);
                        }
                    }
                }
            })?;

        match tx_receiver.recv_timeout(Duration::from_millis(500)) {
            Ok(tx) => Ok((tx, worker)),
            Err(error) => {
                let kind = match error {
                    mpsc::RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
                    mpsc::RecvTimeoutError::Disconnected => io::ErrorKind::BrokenPipe,
                };
                cancelled.store(true, Ordering::Relaxed);
                worker.thread().unpark();
                let _ = worker.join();
                Err(io::Error::new(kind, error))
            }
        }
    }
}
