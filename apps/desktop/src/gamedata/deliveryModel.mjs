// Pure model of the game-data delivery view the native host reports (UPDATE-006, UPDATE-007).
// No I/O and no React here. The host owns every request; the renderer only reads this view,
// asks for a retry and sets the Settings switch.

const SETS = new Set(["installer", "cache", "partial", "none"]);
const PHASES = new Set(["idle", "waiting_match", "loading", "done", "failed"]);
const CODE = /^[a-z][a-z0-9_]{0,39}$/;

/** Codes that mean a file or a manifest was refused by a check: nothing of it is used. */
export const DELIVERY_REJECTED_CODES = new Set([
  "manifest_too_large", "manifest_not_json", "manifest_body_form", "signature_form", "unknown_key", "bad_signature",
  "manifest_contract", "file_entry", "duplicate_file", "total_too_large", "other_build", "lower_sequence",
  "sequence_reused", "file_size", "file_hash", "file_not_json", "file_other_build", "not_png", "cache_changed",
]);

function count(value) {
  return Number.isSafeInteger(value) && value >= 0 ? value : null;
}

/**
 * Reads the host's view. Anything that is not exactly the documented shape is null, so a page never
 * shows a state the host did not report.
 */
export function parseDeliveryView(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const build = count(raw.build);
  const fetchedFiles = count(raw.fetched_files);
  const fetchedBytes = count(raw.fetched_bytes);
  const failedFiles = count(raw.failed_files);
  const fetchedAt = raw.fetched_at === null ? null : count(raw.fetched_at);
  const code = raw.code === null ? null : typeof raw.code === "string" && CODE.test(raw.code) ? raw.code : undefined;
  if (build === null || fetchedFiles === null || fetchedBytes === null || failedFiles === null) return null;
  if ((raw.fetched_at !== null && fetchedAt === null) || code === undefined) return null;
  if (typeof raw.enabled !== "boolean" || typeof raw.disclosure_seen !== "boolean") return null;
  if (!SETS.has(raw.set) || !PHASES.has(raw.phase)) return null;
  return {
    build,
    enabled: raw.enabled,
    disclosureSeen: raw.disclosure_seen,
    set: raw.set,
    phase: raw.phase,
    code,
    fetchedFiles,
    fetchedBytes,
    failedFiles,
    fetchedAt,
  };
}

/** Whether a round is running or waiting for the match to end. */
export function deliveryRunning(view) {
  return view !== null && (view.phase === "loading" || view.phase === "waiting_match");
}

/**
 * The one state the page shows. `kind` is one of: unknown (no view from the host), installer,
 * downloaded, downloading, waiting, failed, rejected, not_published, off, unavailable (this build
 * cannot download), none. `retry` is true only where the user may ask for another round.
 */
export function deliveryState(view) {
  if (view === null) return { kind: "unknown", code: null, retry: false, fetchedAt: null };
  if (view.set === "installer") return { kind: "installer", code: null, retry: false, fetchedAt: null };
  if (view.set === "cache") return { kind: "downloaded", code: null, retry: false, fetchedAt: view.fetchedAt };
  const state = (kind, code = null, retry = false) => ({ kind, code, retry, fetchedAt: null });
  if (view.phase === "loading") return state("downloading");
  if (view.phase === "waiting_match") return state("waiting");
  if (!view.enabled || view.code === "switched_off") return state("off");
  if (view.code === "no_data_key") return state("unavailable", "no_data_key");
  if (view.code === "manifest_missing") return state("not_published", "manifest_missing");
  if (view.code !== null) {
    return DELIVERY_REJECTED_CODES.has(view.code) ? state("rejected", view.code, true) : state("failed", view.code, true);
  }
  return state("none");
}

/**
 * What the one status row says, and the action beside it. `message` is null when the delivery has
 * nothing to say (the page then keeps its own "no text set" row if the set is missing); `action` is
 * `retry` where the user may ask for another round and `settings` where the switch is off. A text
 * set already in use needs no "off" sentence, because names are not unit ids then.
 */
export function deliveryRow(state, textAvailable) {
  switch (state.kind) {
    case "downloading":
    case "waiting":
    case "not_published":
      return { message: state.kind, action: null };
    case "failed":
    case "rejected":
      return { message: state.kind, action: "retry" };
    case "off":
      return textAvailable ? { message: null, action: null } : { message: "off", action: "settings" };
    default:
      return { message: null, action: null };
  }
}

/** The first-view disclosure is due while delivery is on, can happen in this build, and was not acknowledged. */
export function disclosureDue(view) {
  if (view === null || !view.enabled || view.disclosureSeen) return false;
  const { kind } = deliveryState(view);
  return kind !== "installer" && kind !== "unavailable" && kind !== "unknown";
}

/**
 * A token for the files the page can read. It stays the same while nothing a read could return has
 * changed, and changes when the set, its fetch time or the end of a round that kept files changes
 * it. The page reads its text and portraits again only when the token differs from the one it read
 * at. While a round runs the token does not move, so the page does not read once per poll.
 */
export function deliveryStamp(view) {
  if (view === null) return "none";
  if (deliveryRunning(view)) return `${view.set}|running`;
  return `${view.set}|${view.fetchedAt ?? "-"}|${view.fetchedFiles}|${view.fetchedBytes}|${view.failedFiles}`;
}

/** `YYYY-MM-DD` of a fetch time in the user's time zone, or null when there is none. */
export function deliveryDate(unixSeconds) {
  if (!Number.isSafeInteger(unixSeconds) || unixSeconds <= 0) return null;
  const date = new Date(unixSeconds * 1000);
  if (Number.isNaN(date.getTime())) return null;
  const pad = (value) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}
