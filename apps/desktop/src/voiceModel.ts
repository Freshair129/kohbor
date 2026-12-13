// Voice settings (VOICE-007 states, mic consent, push-to-talk switch): renderer contract, copy and
// controller. Pure module (no Tauri imports): the host bridge is passed in as `invoke`.
// Shapes: voice_status / ptt_hotkey_get / ptt_hotkey_set replies are closed enums, never text or speech.
import type { Locale } from "./copy";

export type VoiceHostState =
  | "stopped" | "unavailable" | "idle" | "preparing" | "listening" | "transcribing" | "answering" | "speaking";
export type VoiceFailureKind =
  | "preparing" | "missing_model" | "device_missing" | "permission_denied" | "timeout" | "unavailable";

export interface VoiceStatus {
  state: VoiceHostState;
  providers: "unavailable" | "configured";
  answer: "unavailable" | "ready";
  mic_consent: boolean;
  ptt_registered: boolean;
  last_outcome: null | "mic_consent_off" | "completed" | "cancelled" | "failed";
  failure_stage: null | "capture" | "stt" | "answer" | "tts";
  failure_kind: null | VoiceFailureKind;
  /** Speech-to-text model: nothing running, loading (warm-up after consent), or loaded. Closed, no text. */
  stt_model: "cold" | "loading" | "ready";
  /** Text-to-speech model: same closed values; warmed by one discarded word, never played. */
  tts_model: "cold" | "loading" | "ready";
}

export interface PttReply {
  enabled: boolean;
  binding: string;
  registered: boolean;
  error_code: string | null;
}

/**
 * The last-turn panel reply (`voice_last_turn`), a SEPARATE command from the closed status: it
 * carries the user's own speech as text, so the host returns it only in demo mode (null
 * otherwise). Open privacy decision for the owner; see `voice/last_turn.rs`.
 */
export interface LastTurn {
  mic_ms: number | null;
  peak_pct: number | null;
  short_input: boolean;
  transcript: string | null;
  answer: string | null;
  stt_ms: number | null;
  answer_ms: number | null;
  tts_first_audio_ms: number | null;
}

const LAST_TURN_KEYS = [
  "mic_ms", "peak_pct", "short_input", "transcript", "answer", "stt_ms", "answer_ms", "tts_first_audio_ms",
];

const STATES = ["stopped", "unavailable", "idle", "preparing", "listening", "transcribing", "answering", "speaking"];
const OUTCOMES = ["mic_consent_off", "completed", "cancelled", "failed"];
const STAGES = ["capture", "stt", "answer", "tts"];
const KINDS = ["preparing", "missing_model", "device_missing", "permission_denied", "timeout", "unavailable"];
const STATUS_KEYS = ["state", "providers", "answer", "mic_consent", "ptt_registered", "last_outcome", "failure_stage", "failure_kind", "stt_model", "tts_model"];
const PTT_KEYS = ["enabled", "binding", "registered", "error_code"];

export const PTT_KEY_CHOICES = ["Ctrl+Alt+V", "Ctrl+Space"] as const;

function exactRecord(value: unknown, keys: readonly string[]): Record<string, unknown> | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const row = value as Record<string, unknown>;
  const actual = Object.keys(row);
  return actual.length === keys.length && keys.every((key) => Object.hasOwn(row, key)) ? row : null;
}

function oneOf(value: unknown, allowed: readonly string[], nullable: boolean): boolean {
  return value === null ? nullable : typeof value === "string" && allowed.includes(value);
}

/** Parse the whole host reply. Any missing, extra or unknown field makes the status unknown (null). */
export function parseVoiceStatus(value: unknown): VoiceStatus | null {
  const row = exactRecord(value, STATUS_KEYS);
  if (!row) return null;
  if (!oneOf(row.state, STATES, false) || !oneOf(row.providers, ["unavailable", "configured"], false)
    || !oneOf(row.answer, ["unavailable", "ready"], false)) return null;
  if (typeof row.mic_consent !== "boolean" || typeof row.ptt_registered !== "boolean") return null;
  if (!oneOf(row.last_outcome, OUTCOMES, true) || !oneOf(row.failure_stage, STAGES, true)
    || !oneOf(row.failure_kind, KINDS, true) || !oneOf(row.stt_model, ["cold", "loading", "ready"], false)
    || !oneOf(row.tts_model, ["cold", "loading", "ready"], false)) return null;
  return row as unknown as VoiceStatus;
}

export function parsePttReply(value: unknown): PttReply | null {
  const row = exactRecord(value, PTT_KEYS);
  if (!row) return null;
  if (typeof row.enabled !== "boolean" || typeof row.registered !== "boolean") return null;
  if (typeof row.binding !== "string" || row.binding.length === 0) return null;
  if (row.error_code !== null && typeof row.error_code !== "string") return null;
  return row as unknown as PttReply;
}

/** Keep the selector closed while preserving a binding the host already has stored. */
export function pttKeyOptions(current: string | null): string[] {
  const isChoice = current !== null && PTT_KEY_CHOICES.some((choice) => choice === current);
  return current !== null && !isChoice ? [current, ...PTT_KEY_CHOICES] : [...PTT_KEY_CHOICES];
}

function numberOrNull(value: unknown): boolean {
  return value === null || (typeof value === "number" && Number.isFinite(value) && value >= 0);
}

function stringOrNull(value: unknown): boolean {
  return value === null || typeof value === "string";
}

/** Parse the last-turn reply. null input (outside demo mode) or any drift gives null: no panel. */
export function parseLastTurn(value: unknown): LastTurn | null {
  const row = exactRecord(value, LAST_TURN_KEYS);
  if (!row) return null;
  if (typeof row.short_input !== "boolean") return null;
  if (![row.mic_ms, row.peak_pct, row.stt_ms, row.answer_ms, row.tts_first_audio_ms].every(numberOrNull)) return null;
  if (!stringOrNull(row.transcript) || !stringOrNull(row.answer)) return null;
  return row as unknown as LastTurn;
}

export const VOICE_COPY = {
  th: {
    title: "เสียงพูดคุยกับ Kohbor",
    intro: "ถามผู้ช่วยด้วยเสียงโดยกดปุ่มค้างไว้ ค่าเริ่มต้นประมวลผลในเครื่องนี้ และปิดอยู่จนกว่าคุณจะเปิดเอง",
    statusLabel: "สถานะ",
    chipUnavailable: "ยังใช้งานไม่ได้",
    chipUnavailableDetail: "รุ่นนี้ยังไม่ได้ติดตั้งส่วนรับฟังและตอบด้วยเสียง จึงยังไม่เปิดใช้",
    chipStopped: "หยุดอยู่",
    chipUnknown: "ไม่ทราบสถานะ",
    chipReady: "พร้อมใช้งาน",
    chipBusy: {
      preparing: "กำลังเตรียม", listening: "กำลังฟัง", transcribing: "กำลังถอดเสียง",
      answering: "กำลังคิดคำตอบ", speaking: "กำลังพูด",
    },
    chipFailed: "ครั้งล่าสุดไม่สำเร็จ",
    chipReadyFirst: "พร้อม · จะโหลดโมเดลตอนกดครั้งแรก",
    chipModelLoading: "กำลังโหลดโมเดล...",
    chipModelLoadingDetail: "ครั้งแรกอาจใช้เวลา 10-20 วินาที รอให้ขึ้นว่าพร้อมก่อนกดปุ่ม",
    chipModelReady: "พร้อม",
    chipUnavailableFailedDetail: "ส่วนรับฟังและตอบด้วยเสียงยังไม่พร้อม (ไม่ได้ติดตั้ง หรือเริ่มทำงานไม่สำเร็จ)",
    busyHints: {
      preparing: "กำลังเปิดไมโครโฟนและโหลดโมเดล ครั้งแรกอาจใช้เวลา 10-20 วินาที ถือปุ่มค้างไว้",
      listening: "พูดได้เลย ปล่อยปุ่มเมื่อพูดจบ",
      transcribing: "กำลังแปลงเสียงเป็นข้อความ",
      answering: "กำลังให้ผู้ช่วยคิดคำตอบ",
      speaking: "กำลังพูดคำตอบ",
    },
    outcomeLabel: "ครั้งล่าสุด",
    outcomes: {
      mic_consent_off: "กดปุ่มแล้ว แต่ยังไม่ได้อนุญาตให้ใช้ไมโครโฟน",
      completed: "สำเร็จ",
      cancelled: "ยกเลิก (กดสั้นเกินไป หรือมีเสียงอื่นแทรก)",
      failed: "ไม่สำเร็จ",
    },
    failureStages: {
      capture: "ขั้นเปิดไมโครโฟน",
      stt: "ขั้นถอดเสียง",
      answer: "ขั้นคิดคำตอบ",
      tts: "ขั้นพูดตอบ",
    },
    lastTurnTitle: "รอบล่าสุด (เฉพาะโหมดเดโม ดูได้ในเครื่องนี้เท่านั้น)",
    lastTurnMic: (seconds: string, peak: number) =>
      peak === 0 ? `ไมค์ได้รับเสียง ${seconds} วินาที แต่เงียบสนิท` : `ไมค์ได้รับเสียง ${seconds} วินาที (ระดับสูงสุด ${peak}%)`,
    lastTurnNoMic: "ยังไม่ได้รับเสียงจากไมค์",
    lastTurnShort: "กดสั้นเกินไป จึงไม่ได้ส่งเสียงไปถอด",
    lastTurnHeard: "ได้ยินว่า",
    lastTurnEmpty: "ไม่ได้ยินเป็นคำพูด (เสียงสั้นหรือเบาเกินไป)",
    lastTurnAnswer: "คำตอบ",
    lastTurnPending: "ยังไม่มี",
    lastTurnTimes: "เวลา",
    lastTurnStt: "ถอดเสียง",
    lastTurnAnswerMs: "คิดคำตอบ",
    lastTurnTts: "เสียงแรกพร้อม",
    failureKinds: {
      preparing: "ระบบเสียงยังเตรียมไม่เสร็จ ลองใหม่อีกครั้ง",
      missing_model: "ยังไม่มีโมเดลเสียงที่ต้องใช้",
      device_missing: "ไม่พบไมโครโฟน",
      permission_denied: "Windows ไม่อนุญาตให้ใช้ไมโครโฟน ตรวจสอบได้ที่การตั้งค่าความเป็นส่วนตัวของ Windows",
      timeout: "ใช้เวลานานเกินไป จึงหยุดไว้",
      unavailable: "ส่วนเสียงยังใช้งานไม่ได้",
    },
    consentToggle: "อนุญาตให้ Kohbor ใช้ไมโครโฟน",
    consentOn: "อนุญาตแล้ว",
    consentOff: "ยังไม่อนุญาต",
    withdrawHint: "ถอนความยินยอมได้ทุกเมื่อ ด้วยสวิตช์นี้",
    pttToggle: "เปิดปุ่มกดค้างเพื่อพูด",
    pttHelp: "ลงทะเบียนปุ่มกับ Windows เฉพาะเมื่อเปิดสวิตช์นี้",
    pttKeyLabel: "ปุ่มกดค้างเพื่อพูด",
    pttKeyHelp: "Windows ลงทะเบียนปุ่มนี้เฉพาะตอนเปิดสวิตช์ โปรแกรมอื่น เช่น โปรแกรมสลับภาษา อาจใช้ Ctrl+Space อยู่แล้ว สถานะด้านล่างบอกว่า Windows ยอมรับปุ่มนี้หรือไม่",
    pttCurrent: "ปุ่มปัจจุบัน",
    pttActive: "ลงทะเบียนแล้ว",
    pttInactive: "ยังไม่ได้ลงทะเบียน",
    pttOff: "ปิดอยู่",
    loadFailed: "โหลดการตั้งค่าเสียงไม่สำเร็จ",
    saveFailed: "บันทึกไม่สำเร็จ จึงคงค่าเดิมไว้",
    disclosureTitle: "ก่อนเปิดไมโครโฟน",
    disclosurePoints: [
      "ไมโครโฟนเปิดเฉพาะตอนที่คุณกดปุ่มพูดค้างไว้ ปล่อยปุ่มแล้วหยุดทันที",
      "เสียงไม่ถูกบันทึกเป็นไฟล์ และไม่ถูกเก็บไว้หลังประมวลผลเสร็จ",
      "ค่าเริ่มต้นประมวลผลในเครื่องนี้ ไม่ส่งเสียงออกไปทางอินเทอร์เน็ต",
      "ถอนความยินยอมได้ทุกเมื่อ และไมโครโฟนจะปิดทันที",
    ],
    accept: "ฉันเข้าใจและยินยอม",
    decline: "ไม่เปิด",
    close: "ปิด",
    needsDisclosure: "ต้องอ่านและยอมรับรายละเอียดก่อนจึงจะเปิดไมโครโฟนได้",
    errorGeneric: "ทำรายการไม่สำเร็จ ลองอีกครั้ง",
    errors: {
      CONSENT_REQUIRED: "ต้องยอมรับรายละเอียดการใช้ไมโครโฟนก่อน",
      CANCELLED: "แอปกำลังปิด จึงไม่ได้บันทึก",
      CAPABILITY_UNAVAILABLE: "ส่วนนี้ใช้ได้เฉพาะในแอปเดสก์ท็อป",
      PTT_HOTKEY_TURN_ACTIVE: "กำลังมีรอบพูดคุยอยู่ รอให้จบก่อนแล้วลองใหม่",
      PTT_HOTKEY_PREFS_WRITE_FAILED: "บันทึกการตั้งค่าไม่สำเร็จ",
      PTT_HOTKEY_THREAD_START_FAILED: "เริ่มตัวรับปุ่มไม่สำเร็จ",
      PTT_HOTKEY_REGISTER_FAILED: "โปรแกรมอื่นใช้ปุ่มนี้อยู่ หรือ Windows ไม่อนุญาต",
      PTT_HOTKEY_RESERVED: "ปุ่มนี้ถูกใช้โดย Kohbor หรือ Windows อยู่แล้ว",
      PTT_HOTKEY_RESERVED_BY_OTHER: "ฮอตคีย์อีกปุ่มของ Kohbor (แสดงหน้าต่าง) ใช้ปุ่มนี้อยู่แล้ว",
      PTT_HOTKEY_NEEDS_MODIFIER: "ต้องมี Ctrl, Alt หรือ Win",
    },
  },
  en: {
    title: "Talk to Kohbor",
    intro: "Ask the assistant by holding a key. By default it is processed on this PC, and it stays off until you turn it on.",
    statusLabel: "Status",
    chipUnavailable: "Unavailable",
    chipUnavailableDetail: "This build has no speech listening or answering component installed, so voice is not active.",
    chipStopped: "Stopped",
    chipUnknown: "Status unknown",
    chipReady: "Ready",
    chipBusy: {
      preparing: "Preparing", listening: "Listening", transcribing: "Transcribing",
      answering: "Working on an answer", speaking: "Speaking",
    },
    chipFailed: "Last attempt did not work",
    chipReadyFirst: "Ready · the model loads on the first press",
    chipModelLoading: "Loading the model...",
    chipModelLoadingDetail: "The first time can take 10-20 seconds. Wait for Ready before pressing the key.",
    chipModelReady: "Ready",
    chipUnavailableFailedDetail: "The listening and answering parts are not ready (not installed, or they failed to start).",
    busyHints: {
      preparing: "Opening the microphone and loading the model. The first time can take 10-20 seconds. Keep holding the key.",
      listening: "Speak now. Release the key when you are done.",
      transcribing: "Turning speech into text.",
      answering: "The assistant is working on an answer.",
      speaking: "Speaking the answer.",
    },
    outcomeLabel: "Last time",
    outcomes: {
      mic_consent_off: "You pressed the key, but the microphone is not allowed yet",
      completed: "Done",
      cancelled: "Cancelled (pressed too briefly, or something interrupted)",
      failed: "Did not work",
    },
    failureStages: {
      capture: "while opening the microphone",
      stt: "while transcribing",
      answer: "while working on the answer",
      tts: "while speaking",
    },
    lastTurnTitle: "Last turn (demo mode only, visible on this PC only)",
    lastTurnMic: (seconds: string, peak: number) =>
      peak === 0 ? `The mic delivered ${seconds} s of audio, but it was completely silent` : `The mic delivered ${seconds} s of audio (peak level ${peak}%)`,
    lastTurnNoMic: "No audio from the mic yet",
    lastTurnShort: "The press was too short, so no audio was sent to transcription",
    lastTurnHeard: "Heard",
    lastTurnEmpty: "No speech was recognised (the audio was too short or too quiet)",
    lastTurnAnswer: "Answer",
    lastTurnPending: "none yet",
    lastTurnTimes: "Timing",
    lastTurnStt: "transcribe",
    lastTurnAnswerMs: "answer",
    lastTurnTts: "first audio",
    failureKinds: {
      preparing: "Voice is still preparing. Try again in a moment.",
      missing_model: "A required voice model is not installed.",
      device_missing: "No microphone was found.",
      permission_denied: "Windows did not allow microphone access. You can check Windows privacy settings.",
      timeout: "It took too long, so it was stopped.",
      unavailable: "The voice component is not available.",
    },
    consentToggle: "Allow Kohbor to use the microphone",
    consentOn: "Allowed",
    consentOff: "Not allowed",
    withdrawHint: "You can withdraw consent at any time with this switch.",
    pttToggle: "Turn on push-to-talk key",
    pttHelp: "The key is registered with Windows only while this switch is on.",
    pttKeyLabel: "Push-to-talk key",
    pttKeyHelp: "Windows registers this key only while the switch is on. Another program, such as an input-method switcher, may already hold Ctrl+Space; the status below shows whether Windows accepted it.",
    pttCurrent: "Current key",
    pttActive: "Registered",
    pttInactive: "Not registered",
    pttOff: "Off",
    loadFailed: "Could not load the voice settings.",
    saveFailed: "That could not be saved; the previous setting is kept.",
    disclosureTitle: "Before turning on the microphone",
    disclosurePoints: [
      "The microphone is open only while you hold the push-to-talk key. It stops when you release it.",
      "Audio is not saved as a file and is not kept after it has been processed.",
      "By default it is processed on this PC and is not sent over the internet.",
      "You can withdraw consent at any time, and the microphone closes right away.",
    ],
    accept: "I understand and agree",
    decline: "Do not turn on",
    close: "Close",
    needsDisclosure: "Read and accept the details first to turn on the microphone.",
    errorGeneric: "That did not work. Please try again.",
    errors: {
      CONSENT_REQUIRED: "Accept the microphone details first.",
      CANCELLED: "The app is closing, so nothing was saved.",
      CAPABILITY_UNAVAILABLE: "This is available only in the desktop app.",
      PTT_HOTKEY_TURN_ACTIVE: "A voice turn is in progress. Wait for it to finish and try again.",
      PTT_HOTKEY_PREFS_WRITE_FAILED: "The setting could not be saved.",
      PTT_HOTKEY_THREAD_START_FAILED: "The key listener could not be started.",
      PTT_HOTKEY_REGISTER_FAILED: "Another program holds this key, or Windows refused it.",
      PTT_HOTKEY_RESERVED: "Kohbor or Windows already uses this key.",
      PTT_HOTKEY_RESERVED_BY_OTHER: "The other Kohbor hotkey (show window) already uses this key.",
      PTT_HOTKEY_NEEDS_MODIFIER: "Ctrl, Alt or Win is required.",
    },
  },
} as const satisfies Record<Locale, Record<string, unknown>>;

export type OutcomeLine = { text: string; failed: boolean };

/** Last outcome in plain words, with the failing stage and reason. null before any press. */
export function outcomeLine(status: VoiceStatus | null, locale: Locale): OutcomeLine | null {
  if (!status || status.last_outcome === null) return null;
  const c = VOICE_COPY[locale];
  const base = `${c.outcomeLabel}: ${c.outcomes[status.last_outcome]}`;
  if (status.last_outcome !== "failed") return { text: base, failed: false };
  const stage = status.failure_stage ? ` (${c.failureStages[status.failure_stage]})` : "";
  const kind = status.failure_kind ? ` ${c.failureKinds[status.failure_kind]}` : "";
  return { text: `${base}${stage}${kind}`, failed: true };
}

export interface LastTurnView {
  mic: string;
  heard: string;
  answer: string;
  times: string | null;
}

function ms(value: number | null): string | null {
  return value === null ? null : `${Math.round(value).toLocaleString("en-US")} ms`;
}

/** Lines for the last-turn panel. Empty transcript gets its own sentence instead of silence. */
export function lastTurnView(turn: LastTurn, locale: Locale): LastTurnView {
  const c = VOICE_COPY[locale];
  const mic = turn.short_input
    ? c.lastTurnShort
    : turn.mic_ms === null ? c.lastTurnNoMic : c.lastTurnMic((turn.mic_ms / 1000).toFixed(1), turn.peak_pct ?? 0);
  const heardText = turn.transcript === null ? c.lastTurnPending : turn.transcript === "" ? c.lastTurnEmpty : `"${turn.transcript}"`;
  const parts = [
    ms(turn.stt_ms) && `${c.lastTurnStt} ${ms(turn.stt_ms)}`,
    ms(turn.answer_ms) && `${c.lastTurnAnswerMs} ${ms(turn.answer_ms)}`,
    ms(turn.tts_first_audio_ms) && `${c.lastTurnTts} ${ms(turn.tts_first_audio_ms)}`,
  ].filter((part): part is string => typeof part === "string");
  return {
    mic,
    heard: `${c.lastTurnHeard}: ${heardText}`,
    answer: `${c.lastTurnAnswer}: ${turn.answer === null ? c.lastTurnPending : turn.answer}`,
    times: parts.length > 0 ? `${c.lastTurnTimes}: ${parts.join(" · ")}` : null,
  };
}

export type ChipTone = "unavailable" | "unknown" | "stopped" | "ready" | "busy" | "failed";
export interface VoiceChip { tone: ChipTone; text: string; detail: string | null }

/** Map the host status to one chip. "ready" only when the host reports idle with configured providers. */
export function voiceChip(status: VoiceStatus | null, locale: Locale): VoiceChip {
  const c = VOICE_COPY[locale];
  if (!status) return { tone: "unknown", text: c.chipUnknown, detail: null };
  if (status.state === "unavailable" || status.providers === "unavailable") {
    // A press that failed with the parts unavailable: the parts did not start (or are not
    // installed); say that instead of the "not installed" line for a build that never tried.
    const detail = status.last_outcome === "failed" ? c.chipUnavailableFailedDetail : c.chipUnavailableDetail;
    return { tone: "unavailable", text: c.chipUnavailable, detail };
  }
  if (status.state === "stopped") return { tone: "stopped", text: c.chipStopped, detail: null };
  if (status.state !== "idle") return { tone: "busy", text: c.chipBusy[status.state], detail: c.busyHints[status.state] };
  if (status.last_outcome === "failed") {
    const detail = status.failure_kind ? c.failureKinds[status.failure_kind] : null;
    return { tone: "failed", text: c.chipFailed, detail };
  }
  // Warm-up after consent: loading until BOTH models are loaded (silent STT requests, one discarded
  // TTS word, no mic, no audio output); ready only when the speech and the voice model both are.
  if (status.stt_model === "loading" || status.tts_model === "loading") return { tone: "busy", text: c.chipModelLoading, detail: c.chipModelLoadingDetail };
  if (status.stt_model === "ready" && status.tts_model === "ready" && status.last_outcome === null) return { tone: "ready", text: c.chipModelReady, detail: null };
  // Configured, nothing run yet: the sidecars and the model start on the first press.
  if (status.last_outcome === null) return { tone: "ready", text: c.chipReadyFirst, detail: null };
  return { tone: "ready", text: c.chipReady, detail: null };
}

/** Explain a host error. Only known codes (and a numeric suffix) are shown; anything else is a generic line. */
export function describeVoiceError(reason: unknown, locale: Locale): string {
  const c = VOICE_COPY[locale];
  const code = typeof reason === "string" ? reason : reason instanceof Error ? reason.message : "";
  const match = /^([A-Z][A-Z_]{1,63})(?::(\d{1,10}))?$/.exec(code);
  if (!match) return c.errorGeneric;
  const text = (c.errors as Record<string, string>)[match[1] ?? ""];
  return text ? (match[2] ? `${text} (${code})` : text) : c.errorGeneric;
}

export type Invoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

export type ConsentResult =
  | { kind: "ok"; enabled: boolean }
  | { kind: "needs_disclosure" }
  | { kind: "error"; reason: unknown };

export type PttResult = { kind: "ok"; reply: PttReply } | { kind: "error"; reason: unknown };

export function createVoiceController(invoke: Invoke) {
  return {
    async load(): Promise<{ status: VoiceStatus | null; ptt: PttReply | null }> {
      const [status, ptt] = await Promise.all([
        invoke("voice_status").then(parseVoiceStatus, () => null),
        invoke("ptt_hotkey_get").then(parsePttReply, () => null),
      ]);
      return { status, ptt };
    },
    /** Poll target: the status alone (cheap, closed). null when unreadable. */
    async loadStatus(): Promise<VoiceStatus | null> {
      return invoke("voice_status").then(parseVoiceStatus, () => null);
    },
    /** The last-turn panel data. null outside demo mode, before any press, or on any error. */
    async loadLastTurn(): Promise<LastTurn | null> {
      return invoke("voice_last_turn").then(parseLastTurn, () => null);
    },
    /** Enabling needs the user to have accepted the disclosure; without it the host is not called. */
    async setConsent(enabled: boolean, accepted: boolean): Promise<ConsentResult> {
      if (enabled && !accepted) return { kind: "needs_disclosure" };
      try {
        const stored = await invoke("voice_set_mic_consent", { enabled, consentAccepted: enabled && accepted });
        if (typeof stored !== "boolean") return { kind: "error", reason: "INVALID_REPLY" };
        return { kind: "ok", enabled: stored };
      } catch (reason) {
        return { kind: "error", reason };
      }
    },
    async setPtt(enabled: boolean, binding: string): Promise<PttResult> {
      try {
        const reply = parsePttReply(await invoke("ptt_hotkey_set", { enabled, binding }));
        return reply ? { kind: "ok", reply } : { kind: "error", reason: "INVALID_REPLY" };
      } catch (reason) {
        return { kind: "error", reason };
      }
    },
  };
}
