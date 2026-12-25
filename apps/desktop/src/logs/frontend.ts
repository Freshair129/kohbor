// @ts-ignore Explicit extensions support Node's TypeScript loader.
import type { LogInvoke } from "./tail.ts";
// @ts-ignore Explicit extensions support Node's TypeScript loader.
import { logHostInvoke } from "./host.ts";

export interface FrontendErrorPayload { level: "error"; module: "renderer"; msg: string; fields: { source?: string; code?: string } }
type ErrorKind = "error" | "unhandledrejection";
export type UiScalar = string | number | boolean;

export const DIALOG_ESCAPE_STEP_FIELDS = ["step", "surface_open", "focus_restored", "focus_visible"] as const;
export const CONTROL_ROUTE_CHANGED_FIELDS = ["route", "visible"] as const;
export const SECOND_MONITOR_SETTING_CHANGED_FIELDS = ["side", "persisted", "source"] as const;
export const SECOND_MONITOR_LAYOUT_CHANGED_FIELDS = ["mode", "side", "map_edge", "width_px", "height_px", "visible_panels", "omitted_panels", "min_text_px", "no_overlap", "no_clip", "reason"] as const;
export const SECOND_MONITOR_ROSTER_STATE_CHANGED_FIELDS = ["own_slots", "enemy_slots", "known_own_count", "known_enemies", "unknown_count", "you_badge_count"] as const;
export const MAP_OBJECTIVE_LABEL_STATE_CHANGED_FIELDS = ["objective", "label_state", "within_60s", "source_state"] as const;
export const MAP_FIELD_STATE_CHANGED_FIELDS = ["field", "display_state", "source_state"] as const;
export const DRAFT_BOARD_STATE_CHANGED_FIELDS = ["presentation", "rows", "slots_per_row", "win_visible"] as const;
export const AGENT_ORB_STATE_CHANGED_FIELDS = ["label_id", "motion", "input_controls", "listening", "level_available"] as const;
export const ORB_KEYBOARD_CONTROL_CHANGED_FIELDS = ["control", "input", "result"] as const;
export const ORB_SLOT_EDITOR_STATE_CHANGED_FIELDS = ["state", "reason", "slot_count", "slot_order", "missing_count"] as const;
export const OBJECTIVE_LEAD_TIME_REJECTED_FIELDS = ["setting", "reason", "prefs_unchanged"] as const;
export const LAYOUT_CLAMP_SAVED_FIELDS = ["widget", "reason", "x_percent", "y_percent", "scale"] as const;
export const COMMAND_FAILED_FIELDS = ["surface", "action"] as const;

export const UI_EVENT_FIELDS = {
  dialog_escape_step: DIALOG_ESCAPE_STEP_FIELDS,
  control_route_changed: CONTROL_ROUTE_CHANGED_FIELDS,
  second_monitor_setting_changed: SECOND_MONITOR_SETTING_CHANGED_FIELDS,
  second_monitor_layout_changed: SECOND_MONITOR_LAYOUT_CHANGED_FIELDS,
  second_monitor_roster_state_changed: SECOND_MONITOR_ROSTER_STATE_CHANGED_FIELDS,
  map_objective_label_state_changed: MAP_OBJECTIVE_LABEL_STATE_CHANGED_FIELDS,
  map_field_state_changed: MAP_FIELD_STATE_CHANGED_FIELDS,
  draft_board_state_changed: DRAFT_BOARD_STATE_CHANGED_FIELDS,
  agent_orb_state_changed: AGENT_ORB_STATE_CHANGED_FIELDS,
  orb_keyboard_control_changed: ORB_KEYBOARD_CONTROL_CHANGED_FIELDS,
  orb_slot_editor_state_changed: ORB_SLOT_EDITOR_STATE_CHANGED_FIELDS,
  objective_lead_time_rejected: OBJECTIVE_LEAD_TIME_REJECTED_FIELDS,
  layout_clamp_saved: LAYOUT_CLAMP_SAVED_FIELDS,
  command_failed: COMMAND_FAILED_FIELDS,
} as const;
export type UiEventName = keyof typeof UI_EVENT_FIELDS;
export type UiEventFields<K extends UiEventName> = Record<(typeof UI_EVENT_FIELDS)[K][number], UiScalar>;

/** Host-safe, stable names used for both the renderer message and its ui_event field. */
export const UI_EVENT_LOG_NAMES = {
  dialog_escape_step: "dialog.escape",
  control_route_changed: "control.route",
  second_monitor_setting_changed: "second_monitor.setting",
  second_monitor_layout_changed: "second_monitor.layout",
  second_monitor_roster_state_changed: "second_monitor.roster",
  map_objective_label_state_changed: "map.objective",
  map_field_state_changed: "map.field",
  draft_board_state_changed: "draft.board",
  agent_orb_state_changed: "agent.orb",
  orb_keyboard_control_changed: "orb.keyboard",
  orb_slot_editor_state_changed: "orb.slots",
  objective_lead_time_rejected: "objective.lead_time",
  layout_clamp_saved: "layout.clamp",
  command_failed: "command.failed",
} as const satisfies Record<UiEventName, string>;

export const UI_EVENT_KINDS = {
  dialog_escape_step: "action",
  control_route_changed: "state",
  second_monitor_setting_changed: "state",
  second_monitor_layout_changed: "state",
  second_monitor_roster_state_changed: "state",
  map_objective_label_state_changed: "state",
  map_field_state_changed: "state",
  draft_board_state_changed: "state",
  agent_orb_state_changed: "state",
  orb_keyboard_control_changed: "action",
  orb_slot_editor_state_changed: "state",
  objective_lead_time_rejected: "action",
  layout_clamp_saved: "action",
  command_failed: "action",
} as const satisfies Record<UiEventName, "state" | "action">;

function copyUiEventFields<K extends UiEventName>(fields: UiEventFields<K>): UiEventFields<K> {
  return { ...fields };
}

// Pure builders are shared by call sites and their family tests so tested payloads are the emitted payloads.
export const buildDialogEscapePayload = (fields: UiEventFields<"dialog_escape_step">) => copyUiEventFields(fields);
export const buildControlRoutePayload = (fields: UiEventFields<"control_route_changed">) => copyUiEventFields(fields);
export const buildSecondMonitorSettingPayload = (fields: UiEventFields<"second_monitor_setting_changed">) => copyUiEventFields(fields);
export const buildSecondMonitorLayoutPayload = (fields: UiEventFields<"second_monitor_layout_changed">) => copyUiEventFields(fields);
export const buildSecondMonitorRosterPayload = (fields: UiEventFields<"second_monitor_roster_state_changed">) => copyUiEventFields(fields);
export const buildMapObjectivePayload = (fields: UiEventFields<"map_objective_label_state_changed">) => copyUiEventFields(fields);
export const buildMapFieldPayload = (fields: UiEventFields<"map_field_state_changed">) => copyUiEventFields(fields);
export const buildDraftBoardPayload = (fields: UiEventFields<"draft_board_state_changed">) => copyUiEventFields(fields);
export const buildAgentOrbPayload = (fields: UiEventFields<"agent_orb_state_changed">) => copyUiEventFields(fields);
export const buildOrbKeyboardPayload = (fields: UiEventFields<"orb_keyboard_control_changed">) => copyUiEventFields(fields);
export const buildOrbSlotPayload = (fields: UiEventFields<"orb_slot_editor_state_changed">) => copyUiEventFields(fields);
export const buildObjectiveLeadTimePayload = (fields: UiEventFields<"objective_lead_time_rejected">) => copyUiEventFields(fields);
export const buildCommandFailedPayload = (fields: UiEventFields<"command_failed">) => copyUiEventFields(fields);
export type LayoutClampPayloadInput = Omit<UiEventFields<"layout_clamp_saved">, "x_percent" | "y_percent" | "scale">
  & { x_percent: number; y_percent: number; scale: number };
export const buildLayoutClampPayload = (fields: LayoutClampPayloadInput) => ({
  ...fields,
  x_percent: roundUiNumber(fields.x_percent),
  y_percent: roundUiNumber(fields.y_percent),
  scale: roundUiNumber(fields.scale),
});

export function secondMonitorLayoutChangeKey(fields: UiEventFields<"second_monitor_layout_changed">): string {
  return JSON.stringify([fields.mode, fields.visible_panels, fields.omitted_panels, fields.min_text_px,
    fields.no_overlap, fields.no_clip, fields.side, fields.reason]);
}

function roundUiNumber(value: number): number {
  return Number.isFinite(value) ? Math.round((value + Number.EPSILON) * 100) / 100 : value;
}

/** detail=0 is the DOM signal for keyboard activation on checkbox and button change/click events. */
export function isKeyboardActivation(event: { detail?: unknown } | null | undefined): boolean {
  return event?.detail === 0;
}

export function centeredLayoutReadiness(layout: unknown, consecutiveTooSmallFrames: number): "field" | "too_small" | null {
  let value = layout;
  if (layout !== null && typeof layout === "object") {
    const node = layout as { dataset?: { layout?: unknown }; parentElement?: { dataset?: { layout?: unknown } | undefined } | null };
    const parentLayout = node.parentElement?.dataset?.layout;
    value = parentLayout === "too_small" ? parentLayout : node.dataset?.layout;
  }
  if (value === "field") return "field";
  return value === "too_small" && consecutiveTooSmallFrames >= 30 ? "too_small" : null;
}

export function buildOrbSlotState(prefs: { slots: readonly { kind: string; exe?: string | null }[] } | null,
  appChoices: readonly string[] | null, hasError: boolean) {
  if (prefs === null || appChoices === null) return null;
  const missingCount = prefs.slots.filter(slot => slot.kind === "app" && !appChoices.includes(slot.exe ?? "")).length;
  return buildOrbSlotPayload({
    state: missingCount > 0 ? "missing" : hasError ? "error" : "ready",
    reason: missingCount > 0 ? "missing_app" : hasError ? "op_failed" : "none",
    slot_count: prefs.slots.length + 1,
    slot_order: ["game", ...prefs.slots.map(slot => slot.kind === "music" ? "music" : "app")].join("/"),
    missing_count: missingCount,
  });
}

export function shouldLogEscapeTransition(step: "inline_closed" | "dialog_closed" | null, stateChanged: boolean): boolean {
  return step !== null && stateChanged;
}

const SENSITIVE_FIELD_PARTS = ["token", "auth", "key", "secret", "password", "steamid", "account", "name"] as const;
const LONG_HOST_RUN = /[A-Za-z0-9_-]{16,}/;
const LONG_DIGIT_RUN = /[0-9]{9,}/;
const HOST_SAFE_TEXT = /^[A-Za-z0-9 ._:/-]+$/;

function hostSafeKey(key: string): boolean {
  const lower = key.toLowerCase();
  return key.length <= 40 && !LONG_HOST_RUN.test(key) && !LONG_DIGIT_RUN.test(key)
    && !SENSITIVE_FIELD_PARTS.some(part => lower.includes(part));
}

function hostSafeValue(value: unknown): value is UiScalar {
  if (typeof value === "boolean") return true;
  if (typeof value === "number") return Number.isFinite(value);
  return typeof value === "string" && value.length <= 40 && HOST_SAFE_TEXT.test(value)
    && !LONG_HOST_RUN.test(value) && !LONG_DIGIT_RUN.test(value);
}

/** Checks the full log_frontend argument shape against the host redaction and scalar rules. */
export function isUiLogHostSafe(payload: unknown): boolean {
  try {
    if (payload === null || typeof payload !== "object" || Array.isArray(payload)) return false;
    const visit = (value: unknown): boolean => {
      if (value === null || typeof value !== "object") return hostSafeValue(value);
      if (Array.isArray(value)) return false;
      return Object.entries(value).every(([key, child]) => hostSafeKey(key) && visit(child));
    };
    return visit(payload);
  } catch { return false; }
}

export const UI_LOG_BURST_LIMIT = 15;

function normalizedEventFields<K extends UiEventName>(event: K, input: unknown): UiEventFields<K> | null {
  const allowed = UI_EVENT_FIELDS[event] as readonly string[];
  if (!allowed || allowed.length + 1 > 16 || input === null || typeof input !== "object" || Array.isArray(input)) return null;
  const fields = input as Record<string, unknown>;
  const keys = Object.keys(fields);
  if (keys.length !== allowed.length || keys.length + 1 > 16 || allowed.some(key => !Object.prototype.hasOwnProperty.call(fields, key))) return null;
  if (keys.some(key => !hostSafeKey(key))) return null;
  const normalized: Record<string, UiScalar> = {};
  for (const key of allowed) {
    const value = fields[key];
    if (typeof value === "number") {
      if (!Number.isFinite(value)) return null;
      normalized[key] = roundUiNumber(value);
    } else if (hostSafeValue(value)) normalized[key] = value;
    else return null;
  }
  return normalized as UiEventFields<K>;
}

/** Bounded, typed, redaction-aware, fire-and-forget UI logging. */
export function createUiStateLogger(invoke: LogInvoke, now: () => number = () => performance.now()) {
  let attempts: number[] = [];
  const previousByEvent = new Map<UiEventName, string>();
  let dropped = 0;
  let droppedAt: number | null = null;
  let lastSummaryAt: number | null = null;
  let summaryTimer: ReturnType<typeof setTimeout> | null = null;

  const prune = (at: number) => { attempts = attempts.filter(time => at - time < 1000); };
  const fire = (msg: string, fields: Record<string, UiScalar>, at: number): boolean => {
    const payload = { level: "info", module: "ui", msg, fields };
    if (attempts.length >= UI_LOG_BURST_LIMIT || !isUiLogHostSafe(payload)) return false;
    attempts.push(at);
    try {
      const pending = invoke("log_frontend", payload);
      try { void Promise.resolve(pending).then(() => undefined, () => undefined); } catch { /* Ignore hostile thenables. */ }
    } catch { /* A missing host must never escape into a render or event path. */ }
    return true;
  };
  const cancelSummaryTimer = () => {
    if (summaryTimer !== null) clearTimeout(summaryTimer);
    summaryTimer = null;
  };
  const flushDropped = (at: number): boolean => {
    prune(at);
    if (dropped === 0 || attempts.length >= UI_LOG_BURST_LIMIT) return false;
    const count = dropped;
    const windowMs = droppedAt === null ? 0 : Math.max(0, Math.round(at - droppedAt));
    const sent = fire("ui.log_dropped", { dropped: count, window_ms: windowMs, ui_event: "ui.log_dropped" }, at);
    if (sent) { dropped = 0; droppedAt = null; lastSummaryAt = at; cancelSummaryTimer(); }
    return sent;
  };
  const scheduleSummary = () => {
    if (summaryTimer !== null || dropped === 0) return;
    try {
      const at = now();
      prune(at);
      const windowWait = attempts.length === 0 ? 0 : Math.max(0, 1000 - (at - attempts[0]!));
      const rateLimitWait = lastSummaryAt === null ? 0 : Math.max(0, 1000 - (at - lastSummaryAt));
      const wait = Math.max(windowWait, rateLimitWait);
      summaryTimer = setTimeout(() => {
        summaryTimer = null;
        try {
          const current = now();
          if (!flushDropped(current)) scheduleSummary();
        } catch { /* Diagnostics cannot escape from the timer path. */ }
      }, wait);
    } catch { /* Timers are best-effort in renderer shutdown paths. */ }
  };
  const noteDropped = (at: number) => {
    if (dropped === 0) droppedAt = at;
    dropped += 1;
    scheduleSummary();
  };

  return <K extends UiEventName>(uiEvent: K, input: UiEventFields<K>): void => {
    try {
      const fields = normalizedEventFields(uiEvent, input);
      if (!fields) return;
      const at = now();
      prune(at);
      const fieldValues = fields as Record<string, UiScalar>;
      const signature = JSON.stringify((UI_EVENT_FIELDS[uiEvent] as readonly string[]).map(key => [key, fieldValues[key]]));
      if (UI_EVENT_KINDS[uiEvent] === "state" && previousByEvent.get(uiEvent) === signature) return;
      const loggedName = UI_EVENT_LOG_NAMES[uiEvent];
      const eventFields = { ...fields, ui_event: loggedName } as Record<string, UiScalar>;
      if (!fire(loggedName, eventFields, at)) { noteDropped(at); return; }
      if (UI_EVENT_KINDS[uiEvent] === "state") previousByEvent.set(uiEvent, signature);
    } catch { /* Malformed values or logger failures are deliberately ignored. */ }
  };
}

const uiStateLogger = createUiStateLogger(logHostInvoke);
export function logUiState<K extends UiEventName>(uiEvent: K, fields: UiEventFields<K>): void {
  uiStateLogger(uiEvent, fields);
}

/** Arbitrary error text can contain a player or Steam name, so it is NEVER forwarded: only a fixed
 * message, a file basename and a short hash of the original text cross IPC (the hash lets the same
 * error be recognised without revealing it). Never serialize arbitrary rejection objects. */
function shortHash(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i += 1) { h ^= text.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
  return h.toString(16).padStart(8, "0");
}

export function shapeFrontendError(kind: ErrorKind, message: unknown, source?: unknown): FrontendErrorPayload {
  const fallback = kind === "error" ? "Renderer error" : "Unhandled promise rejection";
  const original = typeof message === "string" ? message.slice(0, 2000) : "";
  const filename = typeof source === "string" ? source.split(/[?#]/, 1)[0]?.split(/[/]/).at(-1)?.slice(0, 120) : null;
  const fields: { source?: string; code?: string } = {};
  if (filename) fields.source = filename;
  if (original) fields.code = shortHash(original);
  return { level: "error", module: "renderer", msg: fallback, fields };
}

export function createFrontendForwarder(invoke: LogInvoke, now: () => number = () => performance.now()) {
  let attempts: number[] = [];
  return async (kind: ErrorKind, message: unknown, source?: unknown): Promise<void> => {
    const at = now();
    attempts = attempts.filter(time => at - time < 1000);
    if (attempts.length >= 5) return;
    attempts.push(at);
    try { await invoke("log_frontend", { ...shapeFrontendError(kind, message, source) }); }
    catch { /* Logging must never cause another unhandled rejection, including older hosts. */ }
  };
}

const installed = new WeakSet<EventTarget>();
export function installFrontendLogging(target: EventTarget, invoke: LogInvoke): void {
  if (installed.has(target)) return;
  installed.add(target);
  const forward = createFrontendForwarder(invoke);
  target.addEventListener("error", event => {
    // Resource errors can carry a DOM target; deliberately ignore that target.
    const error = event as ErrorEvent;
    void forward("error", error.message, error.filename);
  });
  target.addEventListener("unhandledrejection", event => {
    const reason: unknown = (event as PromiseRejectionEvent).reason;
    void forward("unhandledrejection", reason instanceof Error ? reason.message : reason);
  });
}

/** Tells the host that the first screen is visible (docs/design/HANG-CRASH-EVIDENCE.md). Two frames:
 * the first callback runs before the paint, the second after it. */
export function reportFirstScreen(invoke: LogInvoke, frame: (callback: () => void) => void): void {
  frame(() => frame(() => {
    void invoke("log_frontend", { level: "info", module: "app", msg: "first_screen" }).catch(() => undefined);
  }));
}
