// Voice agent HUD (always-on dock): pure renderer model. No Tauri imports; the host bridge is passed in.
// Data comes from two closed host replies: `voice_status` (parsed by voiceModel.ts) and `voice_live`
// (below). Neither carries speech or text. The only text on screen is the demo-gated `voice_last_turn`,
// which this module passes through the existing parser and never invents.
import type { Locale } from "./copy";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { parseLastTurn, parseVoiceStatus, VOICE_COPY, type Invoke, type LastTurn, type VoiceHostState, type VoiceStatus } from "./voiceModel.ts";

export const DEFAULT_PTT_KEY = "Ctrl+Alt+V";

/** Turn cap and stage budgets (DEC-MODELS). The answer provider returns one whole reply, so the
 * answer budget is the 6 s total; the 3 s first-token limit is the sidecar's own and is not observable here. */
export const BUDGET_MS = { stt: 5_000, answer: 6_000, ttsFirstAudio: 3_000, turnCap: 15_000 } as const;
export const MAX_LIVE_EVENTS = 32;
export const EVENT_LOG_ROWS = 12;
/** Poll periods. A press must show within ~250 ms, so anything that can be pressed polls at the fast rate. */
export const LIVE_POLL_FAST_MS = 250;
export const LIVE_POLL_SLOW_MS = 1_000;
/** How long the expanded panel stays after a turn ends, so the viewer can read the result. */
export const RESULT_LINGER_MS = 15_000;

export type LiveEventName =
  | "press" | "mic_open" | "release" | "stt_start" | "stt_done" | "answer_start" | "answer_done"
  | "tts_first_audio" | "speak_end" | "short_input" | "preempt" | "cancel" | "failed"
  | "consent_off" | "stt_loading" | "stt_ready" | "tts_loading" | "tts_ready";

const LIVE_EVENTS: readonly LiveEventName[] = [
  "press", "mic_open", "release", "stt_start", "stt_done", "answer_start", "answer_done",
  "tts_first_audio", "speak_end", "short_input", "preempt", "cancel", "failed",
  "consent_off", "stt_loading", "stt_ready", "tts_loading", "tts_ready",
];

export interface LiveEntry { turn: number; event: LiveEventName; t_ms: number; ago_ms: number }
export interface BudgetFlags { stt_over: boolean; answer_over: boolean; tts_over: boolean; turn_over: boolean }
export type GameData = "fresh" | "stale" | "unknown";
export type FailureStage = "capture" | "stt" | "answer" | "tts";

export interface VoiceLive {
  state: VoiceHostState;
  elapsed_ms_in_state: number;
  /** 0..100, meaningful only while listening. */
  live_mic_level: number;
  turn: number;
  events: LiveEntry[];
  budget: BudgetFlags;
  game_data: GameData;
  failure_stage: FailureStage | null;
  failure_kind: string | null;
}

const LIVE_KEYS = [
  "state", "elapsed_ms_in_state", "live_mic_level", "turn", "events", "budget", "game_data", "failure_stage", "failure_kind",
];
const ENTRY_KEYS = ["turn", "event", "t_ms", "ago_ms"];
const BUDGET_KEYS = ["stt_over", "answer_over", "tts_over", "turn_over"];
const STATES = ["stopped", "unavailable", "idle", "preparing", "listening", "transcribing", "answering", "speaking"];
const STAGES = ["capture", "stt", "answer", "tts"];
const KINDS = ["preparing", "missing_model", "device_missing", "permission_denied", "timeout", "unavailable"];

function exact(value: unknown, keys: readonly string[]): Record<string, unknown> | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const row = value as Record<string, unknown>;
  const actual = Object.keys(row);
  return actual.length === keys.length && keys.every((key) => Object.hasOwn(row, key)) ? row : null;
}

function count(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

/** Clamp any number to the 0..100 meter range; NaN and non-numbers read as 0. */
export function clampLevel(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return 0;
  return Math.min(100, Math.max(0, Math.round(value)));
}

function parseEntry(value: unknown): LiveEntry | null {
  const row = exact(value, ENTRY_KEYS);
  if (!row) return null;
  if (!count(row.turn) || !count(row.t_ms) || !count(row.ago_ms)) return null;
  if (typeof row.event !== "string" || !LIVE_EVENTS.includes(row.event as LiveEventName)) return null;
  return row as unknown as LiveEntry;
}

/** Parse the whole `voice_live` reply. Any missing, extra, unknown or out-of-range field gives null. */
export function parseVoiceLive(value: unknown): VoiceLive | null {
  const row = exact(value, LIVE_KEYS);
  if (!row) return null;
  if (typeof row.state !== "string" || !STATES.includes(row.state)) return null;
  if (!count(row.elapsed_ms_in_state) || !count(row.turn)) return null;
  if (!count(row.live_mic_level) || row.live_mic_level > 100) return null;
  if (!Array.isArray(row.events) || row.events.length > MAX_LIVE_EVENTS) return null;
  const events: LiveEntry[] = [];
  for (const item of row.events) {
    const entry = parseEntry(item);
    if (!entry) return null;
    events.push(entry);
  }
  const budget = exact(row.budget, BUDGET_KEYS);
  if (!budget || !BUDGET_KEYS.every((key) => typeof budget[key] === "boolean")) return null;
  if (row.game_data !== "fresh" && row.game_data !== "stale" && row.game_data !== "unknown") return null;
  if (row.failure_stage !== null && !(typeof row.failure_stage === "string" && STAGES.includes(row.failure_stage))) return null;
  if (row.failure_kind !== null && !(typeof row.failure_kind === "string" && KINDS.includes(row.failure_kind))) return null;
  return { ...(row as unknown as VoiceLive), events, budget: budget as unknown as BudgetFlags };
}

// ---------------------------------------------------------------------------------------------
// Pipeline derivation

export type StepId = "press" | "listen" | "stt" | "answer" | "speak";
export type StepState = "waiting" | "active" | "done" | "failed" | "cancelled";
export const STEP_IDS: readonly StepId[] = ["press", "listen", "stt", "answer", "speak"];

export interface PipelineStep {
  id: StepId;
  state: StepState;
  /** Elapsed milliseconds: final when done, running while active, null while waiting. */
  ms: number | null;
  /** The stage went past its budget (only stt, answer and speak have one). */
  over: boolean;
}

export type TurnEnd = "completed" | "failed" | "short_input" | "preempted" | "cancelled";

export interface TurnView {
  turn: number;
  active: boolean;
  steps: PipelineStep[];
  end: TurnEnd | null;
  /** Microphone is closed: released, or the turn ended. */
  micClosed: boolean;
  totalMs: number | null;
  totalOver: boolean;
  failureStage: FailureStage | null;
  failureKind: string | null;
}

const BUSY: readonly VoiceHostState[] = ["preparing", "listening", "transcribing", "answering", "speaking"];
const TERMINAL: readonly LiveEventName[] = ["speak_end", "short_input", "preempt", "cancel", "failed"];

export function isBusy(state: VoiceHostState): boolean {
  return BUSY.includes(state);
}

const STEP_START: Record<StepId, LiveEventName> = {
  press: "press", listen: "mic_open", stt: "stt_start", answer: "answer_start", speak: "answer_done",
};
const STEP_END: Record<StepId, LiveEventName> = {
  press: "mic_open", listen: "release", stt: "stt_done", answer: "answer_done", speak: "speak_end",
};

function endFor(event: LiveEventName): TurnEnd {
  switch (event) {
    case "speak_end": return "completed";
    case "failed": return "failed";
    case "short_input": return "short_input";
    case "preempt": return "preempted";
    default: return "cancelled";
  }
}

/** The step the host's failure stage belongs to. A capture failure is the press step until the mic opened. */
function failedStepFor(stage: FailureStage, micOpened: boolean): StepId {
  if (stage === "capture") return micOpened ? "listen" : "press";
  return stage === "stt" ? "stt" : stage === "answer" ? "answer" : "speak";
}

/**
 * Derive the five pipeline steps of the latest turn from the event ring. Pure: the same reply gives
 * the same view. null when no turn has started yet (or the ring was cleared).
 */
export function deriveTurn(live: VoiceLive): TurnView | null {
  const events = live.events.filter((entry) => entry.turn === live.turn && live.turn > 0);
  if (events.length === 0) return null;
  const at = new Map<LiveEventName, number>();
  for (const entry of events) if (!at.has(entry.event)) at.set(entry.event, entry.t_ms);
  const last = events[events.length - 1];
  const now = last ? last.t_ms + last.ago_ms : 0;
  const terminalName = events.find((entry) => TERMINAL.includes(entry.event))?.event ?? null;
  const terminalAt = terminalName ? at.get(terminalName) ?? null : null;
  const active = terminalName === null && isBusy(live.state);
  const micOpened = at.has("mic_open");
  const failedStep = terminalName === "failed" && live.failure_stage ? failedStepFor(live.failure_stage, micOpened) : null;
  const flags: Partial<Record<StepId, boolean>> = {
    stt: live.budget.stt_over, answer: live.budget.answer_over, speak: live.budget.tts_over,
  };
  const steps = STEP_IDS.map((id): PipelineStep => {
    const over = flags[id] === true;
    const start = at.get(STEP_START[id]);
    const end = at.get(STEP_END[id]);
    // The speak step is measured to the first audio when there is one (the TTS budget), then runs on until the speech ends.
    const speakFirst = id === "speak" ? at.get("tts_first_audio") : undefined;
    if (failedStep === id) {
      const from = start ?? 0;
      return { id, state: "failed", ms: Math.max(0, (terminalAt ?? now) - from), over };
    }
    if (start === undefined) return { id, state: "waiting", ms: null, over: false };
    if (end !== undefined) {
      const measured = speakFirst !== undefined ? speakFirst : end;
      return { id, state: "done", ms: Math.max(0, measured - start), over };
    }
    if (terminalName !== null) {
      const state: StepState = terminalName === "failed" ? "failed" : "cancelled";
      return { id, state, ms: Math.max(0, (terminalAt ?? now) - start), over };
    }
    const running = speakFirst !== undefined ? speakFirst : now;
    return { id, state: "active", ms: Math.max(0, running - start), over };
  });
  const pressAt = at.get("press");
  const totalMs = pressAt === undefined ? null : Math.max(0, (terminalAt ?? now) - pressAt);
  return {
    turn: live.turn,
    active,
    steps,
    end: terminalName ? endFor(terminalName) : null,
    micClosed: at.has("release") || terminalName !== null,
    totalMs,
    totalOver: live.budget.turn_over || (totalMs !== null && totalMs > BUDGET_MS.turnCap),
    failureStage: terminalName === "failed" ? live.failure_stage : null,
    failureKind: terminalName === "failed" ? live.failure_kind : null,
  };
}

export interface BudgetRow { id: "stt" | "answer" | "ttsFirstAudio" | "turn"; ms: number | null; limit: number; status: "ok" | "over" | "pending" }

/** Per-stage and whole-turn budgets as ok / over; pending until the stage has a time. */
export function budgetRows(turn: TurnView): BudgetRow[] {
  const step = (id: StepId) => turn.steps.find((s) => s.id === id);
  const row = (id: BudgetRow["id"], ms: number | null, limit: number, flag: boolean): BudgetRow => ({
    id, ms, limit, status: ms === null ? "pending" : flag || ms > limit ? "over" : "ok",
  });
  const stt = step("stt");
  const answer = step("answer");
  const speak = step("speak");
  const measured = (s: PipelineStep | undefined) => (s && s.state !== "waiting" ? s.ms : null);
  return [
    row("stt", measured(stt), BUDGET_MS.stt, stt?.over === true),
    row("answer", measured(answer), BUDGET_MS.answer, answer?.over === true),
    row("ttsFirstAudio", measured(speak), BUDGET_MS.ttsFirstAudio, speak?.over === true),
    row("turn", turn.totalMs, BUDGET_MS.turnCap, turn.totalOver),
  ];
}

// ---------------------------------------------------------------------------------------------
// Dock chip, mode, polling

export type DockTone = "unknown" | "consent_off" | "ptt_off" | "unavailable" | "stopped" | "loading" | "ready" | "busy" | "failed";
export interface DockChip { tone: DockTone; text: string; hint: string | null; needsSettings: boolean }

export const VOICE_HUD_COPY = {
  th: {
    region: "สถานะเสียงสั่งงาน",
    title: "เสียง",
    keyHint: "ปุ่ม",
    collapse: "ย่อ",
    close: "ปิดการ์ดนี้",
    expand: "ขยาย",
    openSettings: "เปิดตั้งค่า > ปุ่มลัด",
    chipUnknown: "ไม่ทราบสถานะเสียง",
    chipConsentOff: "ปิดอยู่ · ยังไม่ได้อนุญาตไมโครโฟน",
    chipConsentOffHint: "เปิดสวิตช์ \"อนุญาตให้ Kohbor ใช้ไมโครโฟน\" ที่ตั้งค่า > ปุ่มลัด",
    chipPttOff: "ปุ่มกดค้างเพื่อพูดปิดอยู่",
    chipPttOffHint: "เปิดสวิตช์ \"เปิดปุ่มกดค้างเพื่อพูด\" ที่ตั้งค่า > ปุ่มลัด",
    chipUnavailable: "เสียงยังใช้งานไม่ได้",
    chipStopped: "ระบบเสียงหยุดอยู่",
    chipLoading: "กำลังโหลดโมเดลเสียง",
    chipLoadingHint: "ครั้งแรกอาจใช้เวลา 10-20 วินาที รอให้ขึ้นว่าพร้อมก่อนกดปุ่ม",
    chipReady: "พร้อม",
    chipReadyHint: (key: string) => `กด ${key} ค้างไว้เพื่อพูด`,
    chipFailed: "ครั้งล่าสุดไม่สำเร็จ",
    steps: {
      press: "กดปุ่ม / เปิดไมค์",
      listen: "กำลังฟัง",
      stt: "ถอดเสียง",
      answer: "คิดคำตอบ",
      speak: "พูดตอบ",
    } as Record<StepId, string>,
    stepStates: {
      waiting: "รอ", active: "กำลังทำ", done: "เสร็จ", failed: "ล้มเหลว", cancelled: "หยุด",
    } as Record<StepState, string>,
    micOpen: "ไมค์เปิดอยู่",
    micClosed: "ไมค์ปิดแล้ว",
    micLevel: "ระดับเสียงไมค์",
    listenSeconds: (seconds: string) => `${seconds} วินาที`,
    ends: {
      completed: "จบรอบ: สำเร็จ",
      failed: "จบรอบ: ไม่สำเร็จ",
      short_input: "จบรอบ: กดสั้นเกินไป จึงไม่ได้ส่งเสียงไปถอด",
      preempted: "จบรอบ: ถูกตัดโดยการกดใหม่หรือเสียงแจ้งเตือนที่สำคัญกว่า",
      cancelled: "จบรอบ: ยกเลิก",
    } as Record<TurnEnd, string>,
    failureWhere: "ล้มเหลวที่",
    totalLabel: "รวมทั้งรอบ",
    budgetTitle: "งบเวลา",
    budgetNames: { stt: "ถอดเสียง", answer: "คิดคำตอบ", ttsFirstAudio: "เสียงแรกพร้อม", turn: "ทั้งรอบ" } as Record<BudgetRow["id"], string>,
    budgetOk: "ปกติ",
    budgetOver: "เกินงบ",
    budgetPending: "-",
    resultTitle: "ผลรอบล่าสุด (เฉพาะโหมดเดโม)",
    outsideDemo: "นอกโหมดเดโมแสดงเฉพาะเวลาแต่ละขั้นและผลลัพธ์ ไม่แสดงข้อความ",
    peak: (peak: number) => `ระดับเสียงสูงสุด ${peak}%`,
    micSeconds: (seconds: string) => `ไมค์ได้รับเสียง ${seconds} วินาที`,
    logTitle: "บันทึกเหตุการณ์ (เก็บในหน่วยความจำเท่านั้น)",
    logEmpty: "ยังไม่มีเหตุการณ์",
    justNow: "เมื่อครู่",
    secondsAgo: (s: number) => `${s} วิ ที่แล้ว`,
    minutesAgo: (m: number) => `${m} นาที ที่แล้ว`,
    events: {
      press: "กดปุ่ม", mic_open: "ไมค์เปิด", release: "ปล่อยปุ่ม (ไมค์ปิด)", stt_start: "เริ่มถอดเสียง", stt_done: "ถอดเสียงเสร็จ",
      answer_start: "เริ่มคิดคำตอบ", answer_done: "คำตอบพร้อม", tts_first_audio: "เสียงแรกพร้อม", speak_end: "พูดจบ",
      short_input: "กดสั้นเกินไป", preempt: "ถูกตัด", cancel: "ยกเลิก", failed: "ล้มเหลว",
      consent_off: "กดแล้วแต่ยังไม่ได้อนุญาตไมค์", stt_loading: "โมเดลถอดเสียงกำลังโหลด", stt_ready: "โมเดลถอดเสียงพร้อม",
      tts_loading: "โมเดลเสียงพูดกำลังโหลด", tts_ready: "โมเดลเสียงพูดพร้อม",
    } as Record<LiveEventName, string>,
    providersTitle: "ส่วนประกอบ",
    providers: { stt: "ถอดเสียง", tts: "เสียงพูด", answer: "โมเดลตอบ", game: "ข้อมูลเกม" },
    model: { cold: "ยังไม่โหลด", loading: "กำลังโหลด", ready: "พร้อม" } as Record<"cold" | "loading" | "ready", string>,
    answerState: { ready: "พร้อม", unavailable: "ติดต่อไม่ได้" } as Record<"ready" | "unavailable", string>,
    gameData: { fresh: "สด", stale: "เก่าเกิน 5 วิ", unknown: "ไม่ทราบ" } as Record<GameData, string>,
    gameDataWhy: "ถ้าข้อมูลเกมเก่าหรือไม่ทราบ คำตอบจะบอกว่าไม่ทราบ",
  },
  en: {
    region: "Voice agent status",
    title: "Voice",
    keyHint: "Key",
    collapse: "Collapse",
    close: "Close this card",
    expand: "Expand",
    openSettings: "Open Settings > Hotkeys",
    chipUnknown: "Voice status unknown",
    chipConsentOff: "Off · microphone not allowed yet",
    chipConsentOffHint: "Turn on \"Allow Kohbor to use the microphone\" in Settings > Hotkeys",
    chipPttOff: "Push-to-talk key is off",
    chipPttOffHint: "Turn on \"Turn on push-to-talk key\" in Settings > Hotkeys",
    chipUnavailable: "Voice unavailable",
    chipStopped: "Voice stopped",
    chipLoading: "Loading voice models",
    chipLoadingHint: "The first time can take 10-20 seconds. Wait for Ready before pressing the key.",
    chipReady: "Ready",
    chipReadyHint: (key: string) => `Hold ${key} to talk`,
    chipFailed: "Last attempt did not work",
    steps: {
      press: "Press / mic open",
      listen: "Listening",
      stt: "Transcribe",
      answer: "Think of an answer",
      speak: "Speak",
    } as Record<StepId, string>,
    stepStates: {
      waiting: "waiting", active: "active", done: "done", failed: "failed", cancelled: "stopped",
    } as Record<StepState, string>,
    micOpen: "Mic open",
    micClosed: "Mic closed",
    micLevel: "Mic level",
    listenSeconds: (seconds: string) => `${seconds} s`,
    ends: {
      completed: "Turn ended: done",
      failed: "Turn ended: failed",
      short_input: "Turn ended: pressed too briefly, nothing was sent to transcription",
      preempted: "Turn ended: cut by a new press or a more important alert",
      cancelled: "Turn ended: cancelled",
    } as Record<TurnEnd, string>,
    failureWhere: "Failed at",
    totalLabel: "Whole turn",
    budgetTitle: "Time budgets",
    budgetNames: { stt: "Transcribe", answer: "Answer", ttsFirstAudio: "First audio", turn: "Whole turn" } as Record<BudgetRow["id"], string>,
    budgetOk: "ok",
    budgetOver: "over",
    budgetPending: "-",
    resultTitle: "Last turn result (demo mode only)",
    outsideDemo: "Outside demo mode only stage timings and the outcome are shown, never text.",
    peak: (peak: number) => `peak level ${peak}%`,
    micSeconds: (seconds: string) => `The mic delivered ${seconds} s of audio`,
    logTitle: "Event log (memory only)",
    logEmpty: "No events yet",
    justNow: "just now",
    secondsAgo: (s: number) => `${s} s ago`,
    minutesAgo: (m: number) => `${m} min ago`,
    events: {
      press: "press", mic_open: "mic open", release: "release (mic closed)", stt_start: "transcribe start", stt_done: "transcribe done",
      answer_start: "answer start", answer_done: "answer ready", tts_first_audio: "first audio", speak_end: "speech end",
      short_input: "too short", preempt: "preempted", cancel: "cancelled", failed: "failed",
      consent_off: "pressed, microphone not allowed", stt_loading: "STT model loading", stt_ready: "STT model ready",
      tts_loading: "TTS model loading", tts_ready: "TTS model ready",
    } as Record<LiveEventName, string>,
    providersTitle: "Providers",
    providers: { stt: "STT", tts: "TTS", answer: "Answer model", game: "Game data" },
    model: { cold: "not loaded", loading: "loading", ready: "ready" } as Record<"cold" | "loading" | "ready", string>,
    answerState: { ready: "ready", unavailable: "unreachable" } as Record<"ready" | "unavailable", string>,
    gameData: { fresh: "fresh", stale: "older than 5 s", unknown: "unknown" } as Record<GameData, string>,
    gameDataWhy: "When game data is stale or unknown, the answer says it does not know.",
  },
} as const satisfies Record<Locale, Record<string, unknown>>;

/**
 * The one chip shown when no turn is running. "Consent off" and "key off" come before everything else
 * so a viewer sees why holding the key does nothing and where to switch it on.
 */
export function dockChip(status: VoiceStatus | null, locale: Locale, key: string = DEFAULT_PTT_KEY): DockChip {
  const c = VOICE_HUD_COPY[locale];
  const v = VOICE_COPY[locale];
  if (!status) return { tone: "unknown", text: c.chipUnknown, hint: null, needsSettings: false };
  if (!status.mic_consent) return { tone: "consent_off", text: c.chipConsentOff, hint: c.chipConsentOffHint, needsSettings: true };
  if (!status.ptt_registered) return { tone: "ptt_off", text: c.chipPttOff, hint: c.chipPttOffHint, needsSettings: true };
  if (status.state === "unavailable" || status.providers === "unavailable") {
    const detail = status.last_outcome === "failed" ? v.chipUnavailableFailedDetail : v.chipUnavailableDetail;
    return { tone: "unavailable", text: c.chipUnavailable, hint: detail, needsSettings: false };
  }
  if (status.state === "stopped") return { tone: "stopped", text: c.chipStopped, hint: null, needsSettings: false };
  if (status.state !== "idle") return { tone: "busy", text: v.chipBusy[status.state], hint: v.busyHints[status.state], needsSettings: false };
  if (status.last_outcome === "failed") {
    return { tone: "failed", text: c.chipFailed, hint: status.failure_kind ? v.failureKinds[status.failure_kind] : null, needsSettings: false };
  }
  if (status.stt_model === "loading" || status.tts_model === "loading") {
    return { tone: "loading", text: c.chipLoading, hint: c.chipLoadingHint, needsSettings: false };
  }
  return { tone: "ready", text: c.chipReady, hint: c.chipReadyHint(key), needsSettings: false };
}

/** Whether the reads are worth making and how often; null means do not poll (window hidden). */
export function pollIntervalMs(input: { visible: boolean; status: VoiceStatus | null; live: VoiceLive | null }): number | null {
  if (!input.visible) return null;
  const busy = input.live ? isBusy(input.live.state) : input.status ? isBusy(input.status.state) : false;
  const armed = input.status ? input.status.mic_consent || input.status.ptt_registered : false;
  return busy || armed ? LIVE_POLL_FAST_MS : LIVE_POLL_SLOW_MS;
}

export interface DockModeInput {
  busy: boolean;
  /** Milliseconds since the latest turn ended; null while none has ended or one is running. */
  sinceEndMs: number | null;
  /** The viewer pinned the panel open. */
  pinned: boolean;
  /** The viewer collapsed the panel during this turn. */
  dismissed: boolean;
}

/** Open while a turn runs and for a while after it, unless the viewer collapsed it; or while pinned. */
export function dockExpanded(input: DockModeInput): boolean {
  if (input.pinned) return true;
  if (input.dismissed) return false;
  return input.busy || (input.sinceEndMs !== null && input.sinceEndMs < RESULT_LINGER_MS);
}

/**
 * Whether the status still counts as the one the dock was closed on. "unknown" and "busy" are passing
 * states, and models warm up ("loading") on every start before they are "ready" again.
 */
export function sameAsClosed(closed: DockTone, tone: DockTone): boolean {
  const settled = (value: DockTone) => (value === "loading" ? "ready" : value);
  return tone === "unknown" || tone === "busy" || settled(tone) === settled(closed);
}

/**
 * Whether a dock the player closed stays away. It returns when the voice status differs from the one it
 * was closed on, and for a turn: while it runs and while its result is still up.
 */
export function dockHidden(input: { closed: DockTone | null; tone: DockTone; busy: boolean; expanded: boolean }): boolean {
  if (input.closed === null || input.busy || input.expanded) return false;
  return sameAsClosed(input.closed, input.tone);
}

// ---------------------------------------------------------------------------------------------
// Formatting

export function formatMs(value: number | null): string {
  return value === null ? "-" : `${Math.round(value).toLocaleString("en-US")} ms`;
}

export function formatSeconds(ms: number): string {
  return (Math.max(0, ms) / 1000).toFixed(1);
}

export function formatAgo(agoMs: number, locale: Locale): string {
  const c = VOICE_HUD_COPY[locale];
  if (agoMs < 1_000) return c.justNow;
  if (agoMs < 60_000) return c.secondsAgo(Math.floor(agoMs / 1_000));
  return c.minutesAgo(Math.floor(agoMs / 60_000));
}

export interface LogRow { key: string; ago: string; inTurn: string | null; label: string; tone: "normal" | "warn" | "bad" }

/** The newest `limit` closed events, newest first, as text rows. Names come from the closed enum only. */
export function eventLogRows(events: readonly LiveEntry[], locale: Locale, limit: number = EVENT_LOG_ROWS): LogRow[] {
  const c = VOICE_HUD_COPY[locale];
  return events.slice(-limit).reverse().map((entry, index) => ({
    key: `${entry.turn}-${entry.event}-${entry.t_ms}-${index}`,
    ago: formatAgo(entry.ago_ms, locale),
    inTurn: entry.turn > 0 ? `+${entry.t_ms} ms` : null,
    label: c.events[entry.event],
    tone: entry.event === "failed" ? "bad" : entry.event === "consent_off" || entry.event === "preempt" || entry.event === "cancel" || entry.event === "short_input" ? "warn" : "normal",
  }));
}

export interface FailureLine { stage: string; reason: string }

/** Plain words for a failed turn: the stage and a reason, reusing the settings copy. */
export function failureLine(turn: TurnView, locale: Locale): FailureLine | null {
  if (turn.end !== "failed") return null;
  const v = VOICE_COPY[locale];
  return {
    stage: turn.failureStage ? v.failureStages[turn.failureStage] : "",
    reason: turn.failureKind && turn.failureKind in v.failureKinds ? v.failureKinds[turn.failureKind as keyof typeof v.failureKinds] : "",
  };
}

export interface ResultView {
  /** Demo-only text lines; empty outside demo mode. */
  heard: string | null;
  answer: string | null;
  micLine: string | null;
}

/**
 * What to show after a turn. Text exists only when the host returned the demo-gated last turn; with
 * null (outside demo) this yields no text at all, only what the ring already told us.
 */
export function resultView(last: LastTurn | null, locale: Locale): ResultView {
  if (!last) return { heard: null, answer: null, micLine: null };
  const c = VOICE_HUD_COPY[locale];
  const heard = last.transcript === null ? null : last.transcript === "" ? VOICE_COPY[locale].lastTurnEmpty : `"${last.transcript}"`;
  const mic = last.mic_ms === null ? null
    : `${c.micSeconds(formatSeconds(last.mic_ms))}${last.peak_pct === null ? "" : ` · ${c.peak(last.peak_pct)}`}`;
  return { heard, answer: last.answer, micLine: mic };
}

// ---------------------------------------------------------------------------------------------
// Controller

export function createVoiceHudController(invoke: Invoke) {
  return {
    async loadStatus(): Promise<VoiceStatus | null> {
      return invoke("voice_status").then(parseVoiceStatus, () => null);
    },
    async loadLive(): Promise<VoiceLive | null> {
      return invoke("voice_live").then(parseVoiceLive, () => null);
    },
    /** Demo-gated by the host: null outside demo mode, so the HUD never shows text there. */
    async loadLastTurn(): Promise<LastTurn | null> {
      return invoke("voice_last_turn").then(parseLastTurn, () => null);
    },
  };
}
