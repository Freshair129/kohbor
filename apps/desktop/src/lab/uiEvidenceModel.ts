export const UI_EVIDENCE_TRIGGER_FIELDS = [
  "phaseChanged",
  "draftScreenChanged",
  "idleHeadlineChanged",
  "liveLayoutChanged",
  "windowSettled",
  "popoverOpened",
  "topologyChanged",
  "stateDisagreement",
  "rendererSilent",
  "manual",
  "interval",
] as const;

export type UiEvidenceTriggerField = (typeof UI_EVIDENCE_TRIGGER_FIELDS)[number];
export type UiEvidenceTriggerSelections = Record<UiEvidenceTriggerField, boolean>;

export const IDLE_HEADLINES = [
  "checking",
  "host_lost",
  "steam_missing",
  "gsi_missing",
  "dota_closed",
  "dota_unknown",
  "launching",
  "gsi_restart",
  "gsi_stale",
  "gsi_problem",
  "game_loading",
  "ready",
] as const;

export type IdleHeadlineKind = (typeof IDLE_HEADLINES)[number];
export type RendererPage = "overview" | "live" | "packs" | "insights" | "gamedata" | "store" | "status" | "logs" | "settings" | "account";
export type FieldKind = "idle" | "field";
export type LayoutMode = "idle" | "field" | "pinned" | "post_game" | "too_small" | "unmeasured" | "not_live_page";
export type Arrangement = "side" | "columns" | "rows";
export type CardForm = "full" | "row" | "tile" | "portrait";
export type CardSection = "mana" | "kda" | "name" | "econ" | "items" | "abilities" | "stats";
export type SecondMonitorSetting = "off" | "left" | "right";
export type SeenPhase = "none" | "draft" | "pregame" | "live" | "post_game" | "unsupported";
export type EvidenceLocale = "th" | "en";

export interface UiEvidenceRendererSnapshot {
  page: RendererPage | null;
  field_kind: FieldKind | null;
  idle_headline: IdleHeadlineKind | null;
  layout_mode: LayoutMode | null;
  arrangement: Arrangement | null;
  card_form: CardForm | null;
  card_sections: CardSection[] | null;
  too_small: boolean | null;
  second_monitor_setting: SecondMonitorSetting | null;
  pinned_side: "left" | "right" | null;
  popover: { open: boolean; slot: number | null } | null;
  measured_box: { width: number; height: number } | null;
  viewport: { inner_width: number; inner_height: number; device_pixel_ratio: number } | null;
  phase_seen: SeenPhase | null;
  host_lost: boolean | null;
  locale: EvidenceLocale | null;
}

export type UiEvidenceRendererPatch = Partial<UiEvidenceRendererSnapshot>;

export type UiEvidenceRendererTrigger =
  | { kind: "idle_headline_changed"; from: IdleHeadlineKind; to: IdleHeadlineKind }
  | { kind: "live_layout_changed"; from: string; to: string }
  | { kind: "popover_opened"; slot: number };

export interface UiEvidenceRendererReport extends UiEvidenceRendererSnapshot {
  report_seq: number;
}

export const UI_EVIDENCE_REPORT_REJECTION_REASONS = [
  "invalid_report",
  "sequence_non_monotonic",
  "rate_limited",
  "wrong_window",
  "service_not_running",
] as const;

export type UiEvidenceReportRejectionReason = (typeof UI_EVIDENCE_REPORT_REJECTION_REASONS)[number];

export const UI_EVIDENCE_SKIP_REASONS = [
  "disabled",
  "duplicate",
  "kind_cap",
  "spacing",
  "rate",
  "busy",
  "auto_sets",
  "manual_sets",
  "run_bytes",
  "total_cap",
  "flap_suppressed",
  "no_capture",
] as const;

export type UiEvidenceSkipReason = (typeof UI_EVIDENCE_SKIP_REASONS)[number];

export const UI_EVIDENCE_TOPOLOGY_CLASSES = [
  "two_monitor_split",
  "single_monitor_shared",
  "multi_monitor_same",
  "kohbor_only",
  "dota_only",
  "neither",
  "unknown",
] as const;

export type UiEvidenceTopologyClass = (typeof UI_EVIDENCE_TOPOLOGY_CLASSES)[number];

export interface UiEvidenceRunSnapshot {
  enabled: boolean;
  source: "saved_setting" | "environment";
  environmentNotice: string | null;
  runId: string | null;
  setsSaved: number;
  bytesThisRun: number;
  totalBytes: number;
  totalCapBytes: number;
  skipCounts: Partial<Record<UiEvidenceSkipReason, number>>;
  lastError: string | null;
  observerError: string | null;
  internalErrorCount: number;
  lastSetTime: string | null;
  currentTopologyClass: UiEvidenceTopologyClass | null;
  runBudgetReached: boolean;
  capReached: boolean;
  viewerStale: boolean;
}

export interface UiEvidenceStatus {
  config: {
    enabled: boolean;
    triggers: UiEvidenceTriggerSelections;
    intervalSeconds: number;
  };
  effective: {
    enabled: boolean;
    source: "saved" | "environment";
    environmentNotice: string | null;
  };
  configProblem: string | null;
  rendererReportsRejected: number;
  rendererReportRejectionReason: UiEvidenceReportRejectionReason | null;
  service: {
    snapshot: UiEvidenceRunSnapshot;
    evidenceRootName: string;
    viewerReady: boolean;
  } | null;
}

export type UiEvidenceSetPayloadResult =
  | { ok: true; enabled: boolean; triggers: UiEvidenceTriggerSelections & { intervalSeconds: number } }
  | { ok: false; error: "interval_below_minimum" | "invalid_interval" };

const MIN_INTERVAL_SECONDS = 30;
const MAX_SAFE = Number.MAX_SAFE_INTEGER;
const RUN_ID = /^[0-9]{8}T[0-9]{6}Z-uie-(?:[0-9a-f]{9}|nosha)(?:-dirty)?-[0-9a-hjkmnp-tv-z]{5}$/;

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function exactKeys(value: Record<string, unknown>, expected: readonly string[]): boolean {
  return Object.keys(value).length === expected.length && expected.every((key) => Object.hasOwn(value, key));
}

function natural(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

function code(value: unknown): value is string {
  return value === null || (typeof value === "string" && /^[A-Za-z][A-Za-z0-9_]{0,79}$/.test(value));
}

function enumValue<const T extends readonly string[]>(value: unknown, choices: T): value is T[number] {
  return typeof value === "string" && (choices as readonly string[]).includes(value);
}

function parseTriggerSelections(value: unknown): UiEvidenceTriggerSelections | null {
  if (!object(value) || !exactKeys(value, UI_EVIDENCE_TRIGGER_FIELDS)) return null;
  const selections = {} as UiEvidenceTriggerSelections;
  for (const field of UI_EVIDENCE_TRIGGER_FIELDS) {
    if (typeof value[field] !== "boolean") return null;
    selections[field] = value[field];
  }
  return selections;
}

function parseSkipCounts(value: unknown): Partial<Record<UiEvidenceSkipReason, number>> | null {
  if (!object(value)) return null;
  const counts: Partial<Record<UiEvidenceSkipReason, number>> = {};
  for (const [reason, count] of Object.entries(value)) {
    if (!enumValue(reason, UI_EVIDENCE_SKIP_REASONS) || !natural(count)) return null;
    counts[reason] = count;
  }
  return counts;
}

function parseRunSnapshot(value: unknown): UiEvidenceRunSnapshot | null {
  if (!object(value) || !exactKeys(value, [
    "enabled", "source", "environmentNotice", "runId", "setsSaved", "bytesThisRun", "totalBytes", "totalCapBytes",
    "skipCounts", "lastError", "observerError", "internalErrorCount", "lastSetTime", "currentTopologyClass", "runBudgetReached", "capReached", "viewerStale",
  ])) return null;
  if (typeof value.enabled !== "boolean"
    || (value.source !== "saved_setting" && value.source !== "environment")
    || (value.environmentNotice !== null && typeof value.environmentNotice !== "string")
    || (value.runId !== null && (typeof value.runId !== "string" || !RUN_ID.test(value.runId)))
    || !natural(value.setsSaved)
    || !natural(value.bytesThisRun)
    || !natural(value.totalBytes)
    || !natural(value.totalCapBytes)
    || !code(value.lastError)
    || !code(value.observerError)
    || !natural(value.internalErrorCount)
    || (value.lastSetTime !== null && typeof value.lastSetTime !== "string")
    || (value.currentTopologyClass !== null && !enumValue(value.currentTopologyClass, UI_EVIDENCE_TOPOLOGY_CLASSES))
    || typeof value.runBudgetReached !== "boolean"
    || typeof value.capReached !== "boolean"
    || typeof value.viewerStale !== "boolean") return null;
  const skipCounts = parseSkipCounts(value.skipCounts);
  if (skipCounts === null) return null;
  return {
    enabled: value.enabled,
    source: value.source,
    environmentNotice: value.environmentNotice,
    runId: value.runId,
    setsSaved: value.setsSaved,
    bytesThisRun: value.bytesThisRun,
    totalBytes: value.totalBytes,
    totalCapBytes: value.totalCapBytes,
    skipCounts,
    lastError: value.lastError,
    observerError: value.observerError,
    internalErrorCount: value.internalErrorCount,
    lastSetTime: value.lastSetTime,
    currentTopologyClass: value.currentTopologyClass,
    runBudgetReached: value.runBudgetReached,
    capReached: value.capReached,
    viewerStale: value.viewerStale,
  };
}

export function parseUiEvidenceStatus(value: unknown): UiEvidenceStatus | null {
  if (!object(value) || !exactKeys(value, [
    "config", "effective", "configProblem", "rendererReportsRejected", "rendererReportRejectionReason", "service",
  ])) return null;
  const config = value.config;
  const effective = value.effective;
  if (!object(config) || !exactKeys(config, ["enabled", "triggers", "intervalSeconds"])
    || typeof config.enabled !== "boolean"
    || !natural(config.intervalSeconds)
    || config.intervalSeconds < MIN_INTERVAL_SECONDS) return null;
  const triggers = parseTriggerSelections(config.triggers);
  if (triggers === null) return null;
  if (!object(effective) || !exactKeys(effective, ["enabled", "source", "environmentNotice"])
    || typeof effective.enabled !== "boolean"
    || (effective.source !== "saved" && effective.source !== "environment")
    || (effective.environmentNotice !== null && typeof effective.environmentNotice !== "string")
    || !code(value.configProblem)
    || !natural(value.rendererReportsRejected)
    || (value.rendererReportRejectionReason !== null && !enumValue(value.rendererReportRejectionReason, UI_EVIDENCE_REPORT_REJECTION_REASONS))) return null;

  let service: UiEvidenceStatus["service"] = null;
  if (value.service !== null) {
    if (!object(value.service) || !exactKeys(value.service, ["snapshot", "evidenceRootName", "viewerReady"])
      || typeof value.service.evidenceRootName !== "string"
      || typeof value.service.viewerReady !== "boolean") return null;
    const snapshot = parseRunSnapshot(value.service.snapshot);
    if (snapshot === null) return null;
    service = { snapshot, evidenceRootName: value.service.evidenceRootName, viewerReady: value.service.viewerReady };
  }
  return {
    config: { enabled: config.enabled, triggers, intervalSeconds: config.intervalSeconds },
    effective: { enabled: effective.enabled, source: effective.source, environmentNotice: effective.environmentNotice },
    configProblem: value.configProblem,
    rendererReportsRejected: value.rendererReportsRejected,
    rendererReportRejectionReason: value.rendererReportRejectionReason,
    service,
  };
}

export function buildUiEvidenceSetPayload(input: {
  enabled: boolean;
  triggers: UiEvidenceTriggerSelections;
  intervalSeconds: number;
}): UiEvidenceSetPayloadResult {
  if (!Number.isSafeInteger(input.intervalSeconds) || input.intervalSeconds < 0 || input.intervalSeconds > MAX_SAFE) {
    return { ok: false, error: "invalid_interval" };
  }
  if (input.intervalSeconds < MIN_INTERVAL_SECONDS) return { ok: false, error: "interval_below_minimum" };
  return {
    ok: true,
    enabled: input.enabled,
    triggers: { ...input.triggers, intervalSeconds: input.intervalSeconds },
  };
}

export function formatUiEvidenceBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "kB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1_000 && unit < units.length - 1) {
    value /= 1_000;
    unit += 1;
  }
  return unit === 0 ? `${Math.floor(value)} ${units[unit]}` : `${value.toFixed(1)} ${units[unit]}`;
}

export function deleteUiEvidenceRunConfirmation(
  status: UiEvidenceStatus,
  fallback?: UiEvidenceRunSnapshot | null,
): string | null {
  const snapshot = status.service?.snapshot.runId ? status.service.snapshot : fallback;
  if (!snapshot?.runId) return null;
  return `ลบ run ${snapshot.runId} จำนวน ${snapshot.setsSaved} ชุด ขนาด ${formatUiEvidenceBytes(snapshot.bytesThisRun)} ใช่หรือไม่? การลบนี้ย้อนกลับไม่ได้`;
}

export function uiEvidencePanelView(status: UiEvidenceStatus, fallback?: UiEvidenceRunSnapshot | null) {
  const snapshot = status.service?.snapshot ?? fallback ?? null;
  return {
    hasSnapshot: snapshot !== null,
    enabled: status.config.enabled,
    triggers: status.config.triggers,
    intervalSeconds: status.config.intervalSeconds,
    effectiveEnabled: status.effective.enabled,
    configProblem: status.configProblem,
    environmentNotice: status.effective.environmentNotice,
    runId: snapshot?.runId ?? null,
    setsSaved: snapshot?.setsSaved ?? 0,
    bytesThisRun: snapshot?.bytesThisRun ?? 0,
    totalBytes: snapshot?.totalBytes ?? null,
    totalCapBytes: snapshot?.totalCapBytes ?? null,
    skipCounts: snapshot?.skipCounts ?? {},
    lastError: snapshot?.lastError ?? status.configProblem,
    topologyClass: snapshot?.currentTopologyClass ?? null,
    runBudgetReached: snapshot?.runBudgetReached ?? false,
    capReached: snapshot?.capReached ?? false,
    viewerReady: status.service?.viewerReady ?? false,
    rendererReportsRejected: status.rendererReportsRejected,
    rendererReportRejectionReason: status.rendererReportRejectionReason,
    startProblemCode: status.effective.enabled && status.service?.snapshot.enabled !== true
      ? status.configProblem ?? "UI_EVIDENCE_START_FAILED"
      : null,
  };
}
