// Manual advice (ADVICE-001): renderer contract, copy and controller. Pure module (no Tauri imports):
// the host bridge is passed in as `invoke`. The host reply is a closed shape; advice text exists only in
// a "ready" reply and is never logged, stored or echoed into an error line.
import type { Locale } from "./copy";

/** Same value as MAX_ADVICE_REQUEST_CHARS in voice/manual_advice.rs (a test keeps them equal). OWNER DECISION pending. */
export const ADVICE_MAX_CHARS = 400;

export const UNAVAILABLE_REASONS = ["unavailable", "not_configured", "preparing", "missing_model", "timeout"] as const;
export const CANCEL_REASONS = ["critical_preempt", "superseded", "user_cancel"] as const;
export type UnavailableReason = (typeof UNAVAILABLE_REASONS)[number];
export type CancelReason = (typeof CANCEL_REASONS)[number];

export type AdviceReply =
  | { status: "ready"; language: string; text: string }
  | { status: "unavailable"; reason: UnavailableReason }
  | { status: "cancelled"; reason: CancelReason }
  | { status: "empty" }
  | { status: "too_long" };

function exactKeys(row: Record<string, unknown>, keys: readonly string[]): boolean {
  const actual = Object.keys(row);
  return actual.length === keys.length && keys.every((key) => Object.hasOwn(row, key));
}

/** Parse the whole host reply. Any missing, extra or unknown field makes the reply unknown (null). */
export function parseAdviceReply(value: unknown): AdviceReply | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const row = value as Record<string, unknown>;
  switch (row.status) {
    case "ready":
      return exactKeys(row, ["status", "language", "text"]) && typeof row.language === "string"
        && typeof row.text === "string" && row.text.length > 0 ? (row as unknown as AdviceReply) : null;
    case "unavailable":
      return exactKeys(row, ["status", "reason"]) && (UNAVAILABLE_REASONS as readonly unknown[]).includes(row.reason)
        ? (row as unknown as AdviceReply) : null;
    case "cancelled":
      return exactKeys(row, ["status", "reason"]) && (CANCEL_REASONS as readonly unknown[]).includes(row.reason)
        ? (row as unknown as AdviceReply) : null;
    case "empty":
    case "too_long":
      return exactKeys(row, ["status"]) ? (row as unknown as AdviceReply) : null;
    default:
      return null;
  }
}

export const ADVICE_COPY = {
  th: {
    title: "ขอคำแนะนำ",
    intro: "ขอคำแนะนำเป็นข้อความเมื่อคุณต้องการเท่านั้น ประมวลผลในเครื่องนี้ ไม่ส่งออกอินเทอร์เน็ต และจะไม่บังคับให้มีเสียงเตือนหลักเสียก่อน",
    inputLabel: "คำถาม (ไม่ใส่ก็ได้)",
    placeholder: "เช่น ตอนนี้ควรทำอะไรต่อ",
    askButton: "ขอคำแนะนำ",
    cancelButton: "ยกเลิก",
    working: "กำลังคิดคำแนะนำ…",
    answerLabel: "คำแนะนำ",
    tooLong: "คำถามยาวเกินไป ย่อให้สั้นลงแล้วลองใหม่",
    empty: "ไม่มีคำถาม",
    error: "ขอคำแนะนำไม่สำเร็จ ลองอีกครั้ง",
    unavailable: {
      unavailable: "ตอนนี้ยังใช้ผู้ช่วยในเครื่องไม่ได้ จึงไม่มีคำแนะนำ (ไม่มีการส่งไปที่อื่น)",
      not_configured: "รุ่นนี้ยังไม่ได้ติดตั้งผู้ช่วยในเครื่อง จึงไม่มีคำแนะนำ",
      preparing: "ผู้ช่วยในเครื่องกำลังเตรียมตัว ลองอีกครั้งในอีกสักครู่",
      missing_model: "ยังไม่มีโมเดลที่ต้องใช้ จึงไม่มีคำแนะนำ",
      timeout: "ใช้เวลานานเกินไป จึงหยุดไว้",
    },
    cancelled: {
      critical_preempt: "หยุดคำแนะนำไว้ เพราะมีเสียงเตือนสำคัญเข้ามา",
      superseded: "ถูกแทนที่ด้วยคำขอที่ใหม่กว่า",
      user_cancel: "ยกเลิกแล้ว",
    },
  },
  en: {
    title: "Ask for advice",
    intro: "Ask for written advice only when you want it. It runs on this PC, is not sent over the internet, and never holds back a critical alert.",
    inputLabel: "Question (optional)",
    placeholder: "For example: what should I do next",
    askButton: "Ask for advice",
    cancelButton: "Cancel",
    working: "Working on advice…",
    answerLabel: "Advice",
    tooLong: "That question is too long. Shorten it and try again.",
    empty: "There is no question.",
    error: "Could not ask for advice. Please try again.",
    unavailable: {
      unavailable: "The local assistant is not available right now, so there is no advice (nothing was sent elsewhere).",
      not_configured: "This build has no local assistant installed, so there is no advice.",
      preparing: "The local assistant is getting ready. Try again in a moment.",
      missing_model: "A required model is not installed, so there is no advice.",
      timeout: "It took too long, so it was stopped.",
    },
    cancelled: {
      critical_preempt: "Advice was stopped because a critical alert came in.",
      superseded: "Replaced by a newer request.",
      user_cancel: "Cancelled.",
    },
  },
} as const satisfies Record<Locale, Record<string, unknown>>;

export type AdviceState =
  | null
  | { kind: "reply"; reply: AdviceReply }
  | { kind: "error"; reason: unknown }
  | { kind: "invalid" };

export type AdviceTone = "idle" | "ready" | "unavailable" | "cancelled" | "refused" | "error";
export interface AdviceView { tone: AdviceTone; text: string; answer: string | null }

/** One view for any state. Advice text is `answer` and only for a ready reply; error reasons are never shown. */
export function adviceView(state: AdviceState, locale: Locale): AdviceView {
  const c = ADVICE_COPY[locale];
  if (state === null) return { tone: "idle", text: "", answer: null };
  if (state.kind === "error" || state.kind === "invalid") return { tone: "error", text: c.error, answer: null };
  const reply = state.reply;
  switch (reply.status) {
    case "ready": return { tone: "ready", text: c.answerLabel, answer: reply.text };
    case "unavailable": return { tone: "unavailable", text: c.unavailable[reply.reason], answer: null };
    case "cancelled": return { tone: "cancelled", text: c.cancelled[reply.reason], answer: null };
    case "too_long": return { tone: "refused", text: c.tooLong, answer: null };
    case "empty": return { tone: "refused", text: c.empty, answer: null };
  }
}

export type Invoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

export function createAdviceController(invoke: Invoke, onFailure?: (action: "cancel") => void) {
  return {
    /** A blank question is sent as null (the host asks its fixed default question). Over the bound: not sent. */
    async request(question: string): Promise<Exclude<AdviceState, null>> {
      const trimmed = question.trim();
      if ([...trimmed].length > ADVICE_MAX_CHARS) return { kind: "reply", reply: { status: "too_long" } };
      try {
        const reply = parseAdviceReply(await invoke("advice_request", { question: trimmed.length > 0 ? trimmed : null }));
        return reply ? { kind: "reply", reply } : { kind: "invalid" };
      } catch (reason) {
        return { kind: "error", reason };
      }
    },
    async cancel(): Promise<void> {
      try {
        await invoke("advice_cancel");
      } catch {
        onFailure?.("cancel");
        // Cancel is best effort; the pending request settles by itself.
      }
    },
  };
}
