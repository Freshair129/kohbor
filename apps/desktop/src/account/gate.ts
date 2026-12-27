import type { AccountSnapshot } from "./accountView";

// Required-sign-in gate, frontend model (slice S3). The decision is made natively (account_gate.rs);
// this file only maps the native `gate` object and chooses a screen. It is inert unless the native
// status carries a `gate` field, which exists only in a build with the `required-signin` flag.
// Authority: DEC-MON-ACCOUNT-REQUIRED-20261211; plan 2026-12-15-required-signin-build-plan.md.

export type GateState = "open" | "open_offline" | "sign_in_required" | "verify_required" | "session_revoked";

export type GateSnapshot = {
  state: GateState;
  /** Outputs may run (an open state, or a lock deferred by a live match). */
  open: boolean;
  /** A lock is waiting for the live match to end. */
  lockPending: boolean;
  /** Whole days left of offline validity, only while `open_offline`. */
  daysLeft: number | null;
  networkNeeded: boolean;
  /** The one native live-match definition (Draft, Pregame, Live, PostGame). */
  matchActive: boolean;
};

/** Why the last account check or sign-in did not finish. Everything but `offline` has its own text. */
export type GateFailure = "offline" | "network" | "service" | "browser" | "storage" | "other";

export type GateScreenId = "G1" | "G2" | "G3" | "G5" | "G6" | "G7";
export type GateLocale = "th" | "en";

/** How often the gate view re-reads the native status. Only used when a gate is present. */
export const GATE_POLL_MS = 15_000;
/** A quiet line (never a dialog) appears when offline validity is this close to the end. */
export const GATE_NEAR_END_DAYS = 3;
/** Provisional offline validity V shown in G5; the native constant is authoritative (D11). */
export const GATE_VALIDITY_DAYS = 30;

const GATE_STATES: readonly GateState[] = ["open", "open_offline", "sign_in_required", "verify_required", "session_revoked"];

/**
 * Map the native gate object. Absent means "no gate" (flag off). A present but unreadable object
 * fails closed: it is treated as a session that needs verification, never as open.
 */
export function gateFromNative(raw: unknown): GateSnapshot | undefined {
  if (raw === undefined || raw === null) return undefined;
  const value = (typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const state = GATE_STATES.find((candidate) => candidate === value.state);
  if (state === undefined) {
    return { state: "verify_required", open: false, lockPending: false, daysLeft: null, networkNeeded: true, matchActive: false };
  }
  return {
    state,
    open: value.open === true,
    lockPending: value.lockPending === true,
    daysLeft: typeof value.daysLeft === "number" && Number.isFinite(value.daysLeft) ? value.daysLeft : null,
    networkNeeded: value.networkNeeded === true,
    matchActive: value.matchActive === true,
  };
}

/** The reason to show, from the native word and what this PC says about its network. */
export function gateFailureFromNative(reason: unknown, online: boolean): GateFailure {
  if (reason === "service" || reason === "browser" || reason === "storage") return reason;
  if (!online) return "offline";
  return reason === "network" ? "network" : "other";
}

/** Which gate screen to show, or null when the shell should render. */
export function resolveGateScreen(
  gate: GateSnapshot | undefined,
  account: { state: AccountSnapshot["state"]; requestFailed: boolean },
): GateScreenId | null {
  if (gate === undefined || gate.open) return null;
  if (account.state === "browser_handoff" || account.state === "signing_in") return "G2";
  if (gate.matchActive) return "G7";
  switch (gate.state) {
    case "sign_in_required":
      return account.requestFailed || account.state === "service_unavailable" ? "G3" : "G1";
    case "verify_required": return "G5";
    case "session_revoked": return "G6";
    // An open state is handled above; fail closed if the native side ever sends one with open=false.
    case "open":
    case "open_offline": return "G5";
  }
}

/** Sign-out is refused natively during a match when the gate is on; the UI says why (G8). */
export function signOutBlockedByMatch(snapshot: Pick<AccountSnapshot, "state" | "gate">): boolean {
  return snapshot.gate !== undefined && snapshot.gate.matchActive
    && (snapshot.state === "signed_in_online" || snapshot.state === "signed_in_offline");
}

/** The readiness row keeps the shipped optional wording unless the gate is present. */
export function readinessAccountDetail(
  text: { accountDetail: string; accountDetailRequired: string },
  required: boolean,
): string {
  return required ? text.accountDetailRequired : text.accountDetail;
}

// UNREVIEWED: every Thai string below is the build plan's machine-drafted proposal (section 2) and
// has had no native-speaker, legal or owner review. English is a plain translation for the locale
// switch the app already has. Change wording here only; no screen embeds text.
export const GATE_COPY = {
  th: {
    "g1.title": "เข้าสู่ระบบก่อนเริ่มใช้งาน",
    "g1.body": "เกาะเบาะใช้บัญชีเกาะเบาะ เข้าสู่ระบบด้วย Google ในเบราว์เซอร์ของคุณ เราไม่เคยขอรหัสผ่านในแอปนี้",
    "g1.action": "Login with Kohbor",
    "g2.title": "รอการเข้าสู่ระบบในเบราว์เซอร์",
    "g2.body": "กรอกชื่อบัญชีและรหัสผ่านบนหน้าเว็บที่เปิดให้",
    "g2.cancel": "ยกเลิก",
    "g3.title": "ต้องต่อเน็ตเพื่อเข้าสู่ระบบครั้งแรก",
    "g3.body": "ต่ออินเทอร์เน็ตแล้วลองอีกครั้ง หลังจากนั้นเปิดแอปได้แม้ไม่มีเน็ต",
    "g3.action": "ลองเชื่อมต่ออีกครั้ง",
    "fail.title": "เข้าสู่ระบบไม่สำเร็จ",
    "fail.check": "ตรวจสอบบัญชีไม่สำเร็จ",
    "fail.network": "แอปติดต่อระบบบัญชีเกาะเบาะไม่ได้ ถ้าเปิดเว็บอื่นได้ ให้ลองเครือข่ายอื่น เช่น เน็ตมือถือ ถ้าเปิดไม่ได้ ให้ตรวจอินเทอร์เน็ตก่อน",
    "fail.service": "ระบบบัญชีเกาะเบาะมีปัญหาอยู่ อีกสักครู่ค่อยลองใหม่",
    "fail.browser": "การเข้าสู่ระบบในเบราว์เซอร์ยังไม่เสร็จ ลองอีกครั้ง",
    "fail.storage": "อ่านหรือบันทึกการเข้าสู่ระบบในเครื่องนี้ไม่ได้ ลองอีกครั้ง",
    "fail.other": "มีบางอย่างผิดพลาด ลองอีกครั้ง",
    "fail.data": "ข้อมูลในเครื่องของคุณยังอยู่ครบ",
    "g4b.line": "ต้องต่อเน็ตเพื่อตรวจสอบบัญชีภายใน {n} วัน",
    "g5.title": "ต้องต่อเน็ตเพื่อตรวจสอบบัญชี",
    "g5.body": "ไม่ได้ตรวจสอบบัญชีนานเกิน {v} วันแล้ว ต่อเน็ตสักครั้งแล้วใช้งานต่อได้ ข้อมูลในเครื่องของคุณยังอยู่ครบ",
    "g5.action": "ลองเชื่อมต่ออีกครั้ง",
    "g6.title": "เครื่องนี้ออกจากระบบแล้ว",
    "g6.body": "มีการออกจากระบบจากอุปกรณ์อื่น หรือการเข้าสู่ระบบหมดอายุ ข้อมูลบัญชีในเครื่องถูกลบแล้ว ประวัติการเล่นในเครื่องยังอยู่ เข้าสู่ระบบอีกครั้งเมื่อพร้อม",
    "g6.action": "Login with Kohbor",
    "g7.title": "รอจบแมตช์ก่อนเข้าสู่ระบบ",
    "g7.body": "เข้าสู่ระบบได้เมื่อแมตช์จบ",
    "g8.reason": "ออกจากระบบได้เมื่อแมตช์จบ",
    "g10.title": "เวอร์ชันนี้ต้องเข้าสู่ระบบก่อนใช้งาน",
    "g10.body.signed_in": "คุณเข้าสู่ระบบอยู่แล้ว ไม่ต้องทำอะไร",
    "g10.body.guest": "เวอร์ชันนี้ต้องเข้าสู่ระบบด้วยบัญชีเกาะเบาะก่อนใช้งาน ข้อมูลในเครื่องของคุณยังอยู่",
    "g10.dismiss": "รับทราบ",
    "form.close": "ปิด",
    "form.language": "ภาษา",
    "form.language_failed": "บันทึกภาษาไม่สำเร็จ ลองอีกครั้ง",
    "form.failed": "เข้าสู่ระบบไม่สำเร็จ ลองอีกครั้ง",
    "pending.line": "บัญชีต้องตรวจสอบหลังจบแมตช์นี้ ตอนนี้ใช้งานต่อได้ตามปกติ",
    "readiness.required": "ต้องเข้าสู่ระบบก่อนใช้งาน — ข้อมูลในเครื่องยังอยู่เมื่อออกจากระบบ",
  },
  en: {
    "g1.title": "Sign in before you start",
    "g1.body": "Kohbor uses a Kohbor account. Sign in with Google in your browser. We never ask for a password in this app.",
    "g1.action": "Login with Kohbor",
    "g2.title": "Waiting for your browser",
    "g2.body": "Enter your account name and password on the page we opened.",
    "g2.cancel": "Cancel",
    "g3.title": "You need a connection for the first sign-in",
    "g3.body": "Connect to the internet and try again. After that the app opens without a connection.",
    "g3.action": "Try to connect again",
    "fail.title": "Sign-in did not finish",
    "fail.check": "Your account could not be checked",
    "fail.network": "Kohbor cannot reach its account service. If other websites open, try another network, such as your phone's. If they do not, check your internet first.",
    "fail.service": "The Kohbor account service has a problem right now. Try again in a little while.",
    "fail.browser": "Sign-in was not finished in the browser. Try again.",
    "fail.storage": "Kohbor could not read or save your sign-in on this PC. Try again.",
    "fail.other": "Something went wrong. Try again.",
    "fail.data": "Your data on this PC is all still here.",
    "g4b.line": "Connect to the internet to check your account within {n} days",
    "g5.title": "Connect to check your account",
    "g5.body": "Your account has not been checked for more than {v} days. Connect once and carry on. Your data on this PC is all still here.",
    "g5.action": "Try to connect again",
    "g6.title": "This PC was signed out",
    "g6.body": "You were signed out from another device, or the sign-in expired. Account data on this PC was erased. Your play history on this PC is still here. Sign in again when you are ready.",
    "g6.action": "Login with Kohbor",
    "g7.title": "Sign in after the match",
    "g7.body": "You can sign in when the match ends.",
    "g8.reason": "You can sign out when the match ends",
    "g10.title": "This version needs sign-in before use",
    "g10.body.signed_in": "You are already signed in. Nothing to do.",
    "g10.body.guest": "This version needs your Kohbor account before use. Your data on this PC is still here.",
    "g10.dismiss": "Got it",
    "form.close": "Close",
    "form.language": "Language",
    "form.language_failed": "The language was not saved. Try again.",
    "form.failed": "Sign-in did not finish. Try again.",
    "pending.line": "Your account needs checking after this match. Everything keeps working for now.",
    "readiness.required": "Sign-in is required — your data on this PC stays when you sign out",
  },
} as const;

export type GateCopyKey = keyof typeof GATE_COPY.en;

export function gateCopy(locale: GateLocale, key: GateCopyKey, values: Record<string, string | number> = {}): string {
  const template: string = GATE_COPY[locale][key];
  return template.replace(/\{(\w+)\}/g, (_match, name: string) => String(values[name] ?? ""));
}

/** True when G3 or G5 names the reason itself. Their own text, "connect to the internet", is for `offline`. */
export function gateExplainsFailure(screen: GateScreenId, failure: GateFailure | undefined): failure is Exclude<GateFailure, "offline"> {
  return (screen === "G3" || screen === "G5") && failure !== undefined && failure !== "offline";
}

/** Title and body of the two screens that wait for the account service. */
export function gateWaitText(
  screen: "G3" | "G5", locale: GateLocale, failure: GateFailure | undefined, validityDays: number,
): { title: string; body: string } {
  const first = screen === "G3";
  if (!gateExplainsFailure(screen, failure)) {
    return {
      title: gateCopy(locale, first ? "g3.title" : "g5.title"),
      body: gateCopy(locale, first ? "g3.body" : "g5.body", { v: validityDays }),
    };
  }
  const reason = gateCopy(locale, `fail.${failure}`);
  return first ? { title: gateCopy(locale, "fail.title"), body: reason }
    : { title: gateCopy(locale, "fail.check"), body: `${reason} ${gateCopy(locale, "fail.data")}` };
}

export type GateNotice = { id: "G4b" | "pending"; text: string };

/** One quiet status line for the open shell, or null. Never a dialog, never a sound. */
export function gateNotice(gate: GateSnapshot | undefined, locale: GateLocale): GateNotice | null {
  if (gate === undefined) return null;
  if (gate.lockPending) return { id: "pending", text: gateCopy(locale, "pending.line") };
  if (gate.state === "open_offline" && gate.daysLeft !== null && gate.daysLeft <= GATE_NEAR_END_DAYS) {
    return { id: "G4b", text: gateCopy(locale, "g4b.line", { n: gate.daysLeft }) };
  }
  return null;
}
