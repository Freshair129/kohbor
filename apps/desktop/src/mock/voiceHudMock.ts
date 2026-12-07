// Dev-only mock data for the voice HUD (`?mock=1&mockVoice=<scenario>`). Synthetic closed values that follow the shape of
// voice_status / voice_live / voice_last_turn; no real speech, audio or match data. Used to look at the HUD without the host.
const FLAGS = { stt_over: false, answer_over: false, tts_over: false, turn_over: false };
const BASE_STATUS = {
  state: "idle", providers: "configured", answer: "ready", mic_consent: true, ptt_registered: true,
  last_outcome: null as string | null, failure_stage: null as string | null, failure_kind: null as string | null,
  stt_model: "ready", tts_model: "ready",
};

type Spec = [event: string, t: number];

function liveReply(specs: Spec[], now: number, state: string, extra: Record<string, unknown> = {}, level = 0) {
  return {
    state, elapsed_ms_in_state: 0, live_mic_level: level, turn: 7, game_data: "fresh", failure_stage: null, failure_kind: null, budget: FLAGS,
    events: [
      { turn: 0, event: "stt_ready", t_ms: 0, ago_ms: now + 9_000 },
      { turn: 0, event: "tts_ready", t_ms: 0, ago_ms: now + 8_500 },
      ...specs.map(([event, t]) => ({ turn: 7, event, t_ms: t, ago_ms: Math.max(0, now - t) })),
    ],
    ...extra,
  };
}

const PRESS: Spec[] = [["press", 0], ["mic_open", 140]];
const THROUGH_RELEASE: Spec[] = [...PRESS, ["release", 2_300], ["stt_start", 2_300]];
const THROUGH_STT: Spec[] = [...THROUGH_RELEASE, ["stt_done", 3_050], ["answer_start", 3_050]];
const THROUGH_ANSWER: Spec[] = [...THROUGH_STT, ["answer_done", 4_650], ["tts_first_audio", 5_050]];
const DONE: Spec[] = [...THROUGH_ANSWER, ["speak_end", 7_400]];

const DEMO_TURN = {
  mic_ms: 2_160, peak_pct: 46, short_input: false, transcript: "(demo) synthetic question text", answer: "(demo) synthetic answer text",
  stt_ms: 750, answer_ms: 1_600, tts_first_audio_ms: 400,
};

export const VOICE_MOCK_SCENARIOS = [
  "idle", "consent_off", "ptt_off", "loading", "unavailable", "listening", "transcribing", "answering", "speaking", "done", "demo", "failed", "over", "preempt",
] as const;

function scenarioReply(name: string, wobble: number) {
  const level = Math.round(38 + 34 * Math.sin(wobble / 180) + 12 * Math.sin(wobble / 47));
  switch (name) {
    case "consent_off": return { status: { ...BASE_STATUS, mic_consent: false, last_outcome: "mic_consent_off" }, live: liveReply([], 0, "idle", { turn: 0, events: [{ turn: 0, event: "consent_off", t_ms: 0, ago_ms: 4_000 }] }) };
    case "ptt_off": return { status: { ...BASE_STATUS, ptt_registered: false }, live: liveReply([], 0, "idle", { turn: 0, events: [] }) };
    case "loading": return { status: { ...BASE_STATUS, stt_model: "loading", tts_model: "cold" }, live: liveReply([], 0, "idle", { turn: 0, events: [{ turn: 0, event: "stt_loading", t_ms: 0, ago_ms: 2_000 }] }) };
    case "unavailable": return { status: { ...BASE_STATUS, state: "unavailable", providers: "unavailable", answer: "unavailable", stt_model: "cold", tts_model: "cold" }, live: liveReply([], 0, "idle", { turn: 0, events: [], game_data: "unknown" }) };
    case "listening": return { status: { ...BASE_STATUS, state: "listening" }, live: liveReply(PRESS, 140 + 2_600 + (wobble % 4_000), "listening", { elapsed_ms_in_state: 2_600 }, Math.max(0, Math.min(100, level))) };
    case "transcribing": return { status: { ...BASE_STATUS, state: "transcribing" }, live: liveReply(THROUGH_RELEASE, 3_000, "transcribing") };
    case "answering": return { status: { ...BASE_STATUS, state: "answering" }, live: liveReply(THROUGH_STT, 4_100, "answering") };
    case "speaking": return { status: { ...BASE_STATUS, state: "speaking" }, live: liveReply(THROUGH_ANSWER, 5_600, "speaking") };
    case "done": return { status: { ...BASE_STATUS, last_outcome: "completed" }, live: liveReply(DONE, 7_500, "idle") };
    case "demo": return { status: { ...BASE_STATUS, last_outcome: "completed" }, live: liveReply(DONE, 7_500, "idle"), last: DEMO_TURN };
    case "over": return {
      status: { ...BASE_STATUS, last_outcome: "completed" },
      live: liveReply([...THROUGH_RELEASE, ["stt_done", 8_000], ["answer_start", 8_000], ["answer_done", 15_000], ["tts_first_audio", 15_600], ["speak_end", 17_000]], 17_100, "idle",
        { budget: { stt_over: true, answer_over: true, tts_over: false, turn_over: true } }),
    };
    case "failed": return {
      status: { ...BASE_STATUS, last_outcome: "failed", failure_stage: "stt", failure_kind: "timeout" },
      live: liveReply([...THROUGH_RELEASE, ["failed", 7_400]], 7_500, "idle", { failure_stage: "stt", failure_kind: "timeout", budget: { ...FLAGS, stt_over: true } }),
    };
    case "preempt": return { status: { ...BASE_STATUS, last_outcome: "cancelled" }, live: liveReply([...THROUGH_ANSWER.slice(0, 9), ["preempt", 5_900]], 6_000, "idle") };
    default: return { status: BASE_STATUS, live: liveReply(DONE, 18_000, "idle") };
  }
}

const startedAt = Date.now();

/** undefined: not a voice command (the harness handles it). */
export function voiceHudMockInvoke(command: string, scenario: string | null): unknown {
  if (command !== "voice_status" && command !== "voice_live" && command !== "voice_last_turn" && command !== "ptt_hotkey_get") return undefined;
  const reply = scenarioReply(scenario ?? "idle", Date.now() - startedAt);
  if (command === "voice_status") return reply.status;
  if (command === "voice_live") return reply.live;
  if (command === "ptt_hotkey_get") return { enabled: reply.status.ptt_registered, binding: "Ctrl+Alt+V", registered: reply.status.ptt_registered, error_code: null };
  return "last" in reply ? reply.last : null;
}
