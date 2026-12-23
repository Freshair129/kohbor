// Pure model of the P-HEALTH view the native host reports (MEASURE-001 to MEASURE-003). No I/O, no React.
// The host owns consent, the send gate, the queue and the sent-log; the renderer reads this view and sends
// three commands: grant, revoke (keep) and revoke (delete). Anything that is not exactly the documented
// shape is null, so a page never shows a switch the host did not report.

const COPY_KEYS = [
  "title", "draftNotice", "why", "fields", "never", "stored", "recipient", "retention",
  "when", "revoke", "declining", "sentLogLink", "providerIp",
];

function nonEmptyString(value) {
  return typeof value === "string" && value.length > 0;
}

function parseRetention(raw) {
  if (raw === null) return null;
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  if (!nonEmptyString(raw.plan) || !nonEmptyString(raw.checkedOn)) return undefined;
  if (!Number.isSafeInteger(raw.platformLogDays) || raw.platformLogDays < 1) return undefined;
  if (typeof raw.dashboardInspected !== "boolean") return undefined;
  return {
    plan: raw.plan,
    platformLogDays: raw.platformLogDays,
    checkedOn: raw.checkedOn,
    dashboardInspected: raw.dashboardInspected,
  };
}

function parseCopy(raw) {
  if (raw === null) return null;
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const copy = {};
  for (const key of COPY_KEYS) {
    if (!nonEmptyString(raw[key])) return undefined;
    copy[key] = raw[key];
  }
  return copy;
}

function parseSentLog(raw) {
  if (!Array.isArray(raw)) return undefined;
  const rows = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") return undefined;
    if (!nonEmptyString(item.time) || !nonEmptyString(item.kind) || !nonEmptyString(item.body)) return undefined;
    rows.push({ time: item.time, kind: item.kind, body: item.body });
  }
  return rows;
}

export function parseHealthView(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const flags = ["switchVisible", "on", "deletePending", "deleteFailed"];
  if (flags.some((key) => typeof raw[key] !== "boolean")) return null;
  if (!Number.isSafeInteger(raw.queued) || raw.queued < 0) return null;
  if (!Number.isSafeInteger(raw.consentVersion) || raw.consentVersion < 1) return null;
  if (!nonEmptyString(raw.recipientHost)) return null;
  const retention = parseRetention(raw.retention);
  const copy = parseCopy(raw.copy);
  const sentLog = parseSentLog(raw.sentLog);
  if (retention === undefined || copy === undefined || sentLog === undefined) return null;
  // The switch needs the retention record and the consent text; without them nothing is shown or granted.
  if (raw.switchVisible && (retention === null || copy === null)) return null;
  if (!raw.switchVisible && raw.on) return null;
  return {
    switchVisible: raw.switchVisible,
    on: raw.on,
    deletePending: raw.deletePending,
    deleteFailed: raw.deleteFailed,
    queued: raw.queued,
    consentVersion: raw.consentVersion,
    recipientHost: raw.recipientHost,
    retention,
    copy,
    sentLog,
  };
}

/**
 * The one state the page shows: hidden (no view, or no retention record), off, on, or delete_pending
 * (a delete request has not reached the server; consent cannot be given until it has).
 */
export function healthState(view) {
  if (view === null || !view.switchVisible) return "hidden";
  if (view.deletePending) return "delete_pending";
  return view.on ? "on" : "off";
}

/** Whether the grant button may be offered: never while hidden, never while a delete is pending. */
export function canGrant(view) {
  return healthState(view) === "off";
}

/** The newest sent-log entries first, at most `limit`. The body is shown exactly as it was sent. */
export function sentLogRows(view, limit = 10) {
  if (view === null) return [];
  return view.sentLog.slice(-limit).reverse();
}

/**
 * Whether to put the switch in front of the player once after sign-in (MEASURE-001): only while it is off and
 * grantable, never while `blocked` (a match, another first-run dialog, no host status), and once per consent
 * version, so a raised version asks again.
 */
export function shouldOfferHealth(view, { signedIn, blocked, offeredVersion }) {
  return signedIn && !blocked && canGrant(view) && offeredVersion < view.consentVersion;
}
