// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { IDLE_HEADLINES } from "./uiEvidenceModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import type { UiEvidenceRendererPatch, UiEvidenceRendererReport, UiEvidenceRendererSnapshot, UiEvidenceRendererTrigger } from "./uiEvidenceModel.ts";

export const UI_EVIDENCE_REPORTER_PULSE_MS = 1_000;
const HEARTBEAT_MS = 5_000;
const RATE_WINDOW_MS = 1_000;
const MAX_SENDS_PER_SECOND = 5;
const MAX_SAFE = Number.MAX_SAFE_INTEGER;
const MAX_DIMENSION = 16_384;

const PAGES = ["overview", "live", "packs", "insights", "gamedata", "store", "status", "logs", "settings", "account"] as const;
const FIELD_KINDS = ["idle", "field"] as const;
const LAYOUT_MODES = ["idle", "field", "pinned", "post_game", "too_small", "unmeasured", "not_live_page"] as const;
const ARRANGEMENTS = ["side", "columns", "rows"] as const;
const CARD_FORMS = ["full", "row", "tile", "portrait"] as const;
const CARD_SECTIONS = ["mana", "kda", "name", "econ", "items", "abilities", "stats"] as const;
const MONITOR_SETTINGS = ["off", "left", "right"] as const;
const PHASES = ["none", "draft", "pregame", "live", "post_game", "unsupported"] as const;
const LOCALES = ["th", "en"] as const;

const EMPTY_SNAPSHOT: UiEvidenceRendererSnapshot = {
  page: null,
  field_kind: null,
  idle_headline: null,
  layout_mode: null,
  arrangement: null,
  card_form: null,
  card_sections: null,
  too_small: null,
  second_monitor_setting: null,
  pinned_side: null,
  popover: null,
  measured_box: null,
  viewport: null,
  phase_seen: null,
  host_lost: null,
  locale: null,
};

function enumValue<const T extends readonly string[]>(value: unknown, values: T): T[number] | null {
  return typeof value === "string" && (values as readonly string[]).includes(value) ? value as T[number] : null;
}

function natural(value: unknown, max = MAX_SAFE): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 && value <= max;
}

function dimension(value: unknown): number | null {
  return natural(value, MAX_DIMENSION) && value > 0 ? value : null;
}

function box(value: unknown): { width: number; height: number } | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const candidate = value as Record<string, unknown>;
  const width = dimension(candidate.width);
  const height = dimension(candidate.height);
  return width === null || height === null ? null : { width, height };
}

function viewport(value: unknown): UiEvidenceRendererSnapshot["viewport"] {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const candidate = value as Record<string, unknown>;
  const inner_width = dimension(candidate.inner_width);
  const inner_height = dimension(candidate.inner_height);
  const ratio = candidate.device_pixel_ratio;
  if (inner_width === null || inner_height === null || typeof ratio !== "number"
    || !Number.isFinite(ratio) || ratio < 0.5 || ratio > 8) return null;
  return { inner_width, inner_height, device_pixel_ratio: ratio };
}

function popover(value: unknown): UiEvidenceRendererSnapshot["popover"] {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const candidate = value as Record<string, unknown>;
  if (typeof candidate.open !== "boolean") return null;
  const slot = candidate.slot === null ? null : natural(candidate.slot, 9) ? candidate.slot : undefined;
  if (slot === undefined || (!candidate.open && slot !== null)) return null;
  return { open: candidate.open, slot };
}

function sections(value: unknown): UiEvidenceRendererSnapshot["card_sections"] {
  if (value === null) return null;
  if (!Array.isArray(value) || value.length > CARD_SECTIONS.length) return null;
  const output: UiEvidenceRendererSnapshot["card_sections"] = [];
  for (const section of value) {
    const parsed = enumValue(section, CARD_SECTIONS);
    if (parsed === null || output.includes(parsed)) return null;
    output.push(parsed);
  }
  return output;
}

/** Pick only the closed renderer facts; arbitrary page, card, player and URL strings are discarded. */
export function buildReport(snapshot: UiEvidenceRendererPatch, reportSeq = 0): UiEvidenceRendererReport {
  return {
    report_seq: natural(reportSeq) ? reportSeq : 0,
    page: enumValue(snapshot.page, PAGES),
    field_kind: enumValue(snapshot.field_kind, FIELD_KINDS),
    idle_headline: enumValue(snapshot.idle_headline, IDLE_HEADLINES),
    layout_mode: enumValue(snapshot.layout_mode, LAYOUT_MODES),
    arrangement: enumValue(snapshot.arrangement, ARRANGEMENTS),
    card_form: enumValue(snapshot.card_form, CARD_FORMS),
    card_sections: sections(snapshot.card_sections),
    too_small: typeof snapshot.too_small === "boolean" ? snapshot.too_small : null,
    second_monitor_setting: enumValue(snapshot.second_monitor_setting, MONITOR_SETTINGS),
    pinned_side: enumValue(snapshot.pinned_side, ["left", "right"] as const),
    popover: popover(snapshot.popover),
    measured_box: box(snapshot.measured_box),
    viewport: viewport(snapshot.viewport),
    phase_seen: enumValue(snapshot.phase_seen, PHASES),
    host_lost: typeof snapshot.host_lost === "boolean" ? snapshot.host_lost : null,
    locale: enumValue(snapshot.locale, LOCALES),
  };
}

export interface UiEvidenceReporter {
  setEnabled(enabled: boolean): void;
  update(snapshot: UiEvidenceRendererPatch): void;
  tick(): void;
  stats(): { sent: number; dropped: number; errors: number };
}

export function createReporter(options: {
  send: (report: UiEvidenceRendererReport & { trigger?: UiEvidenceRendererTrigger }) => Promise<void> | void;
  now: () => number;
  raf: (callback: () => void) => unknown;
  initialSequence?: number;
}): UiEvidenceReporter {
  let enabled = false;
  let disposed = false;
  let hasSnapshot = false;
  let frameScheduled = false;
  let snapshot: UiEvidenceRendererSnapshot = { ...EMPTY_SNAPSHOT };
  let observed: UiEvidenceRendererSnapshot | null = null;
  let lastSentFingerprint: string | null = null;
  let lastSentAt = Number.NEGATIVE_INFINITY;
  let heartbeatPending = false;
  let sequence = natural(options.initialSequence) ? options.initialSequence : 0;
  let sent = 0;
  let dropped = 0;
  let errors = 0;
  const sendTimes: number[] = [];
  let triggers: UiEvidenceRendererTrigger[] = [];
  let pendingChecking: { from: (typeof IDLE_HEADLINES)[number]; dueAt: number } | null = null;

  const readNow = () => {
    try {
      const value = options.now();
      if (Number.isFinite(value)) return value;
    } catch {
      // The renderer's clock is advisory; keep reporter failures out of React effects.
    }
    errors += 1;
    return 0;
  };

  const schedule = () => {
    if (!enabled || !hasSnapshot || disposed || frameScheduled) return;
    frameScheduled = true;
    try {
      options.raf(() => {
        if (disposed) return;
        try {
          options.raf(() => {
            frameScheduled = false;
            if (!disposed) {
              try {
                flush();
              } catch {
                errors += 1;
              }
            }
          });
        } catch {
          frameScheduled = false;
          errors += 1;
        }
      });
    } catch {
      frameScheduled = false;
      errors += 1;
    }
  };

  const enqueueTrigger = (trigger: UiEvidenceRendererTrigger) => {
    triggers.push(trigger);
    schedule();
  };

  const flush = () => {
    if (!enabled || !hasSnapshot || disposed) return;
    const now = readNow();
    while (sendTimes.length > 0 && now - (sendTimes[0] ?? now) >= RATE_WINDOW_MS) sendTimes.shift();
    const base = buildReport(snapshot, 0);
    const fingerprint = JSON.stringify(base);
    const changed = fingerprint !== lastSentFingerprint;
    const pending = triggers;
    triggers = [];
    if (!changed && !heartbeatPending && pending.length === 0) return;

    const outgoing: (UiEvidenceRendererTrigger | undefined)[] = pending.length > 0
      ? pending
      : [undefined];
    for (let index = 0; index < outgoing.length; index += 1) {
      if (sendTimes.length >= MAX_SENDS_PER_SECOND) {
        dropped += outgoing.length - index;
        break;
      }
      sequence = sequence >= MAX_SAFE ? MAX_SAFE : sequence + 1;
      const report = { ...base, report_seq: sequence, ...(outgoing[index] ? { trigger: outgoing[index] } : {}) };
      sendTimes.push(now);
      sent += 1;
      try {
        const result = options.send(report);
        void Promise.resolve(result).catch(() => { errors += 1; });
      } catch {
        errors += 1;
      }
      if (index === 0) {
        lastSentFingerprint = fingerprint;
        lastSentAt = now;
        heartbeatPending = false;
      }
    }
  };

  return {
    setEnabled(next) {
      enabled = next;
      if (enabled) schedule();
      else {
        triggers = [];
        pendingChecking = null;
        heartbeatPending = false;
      }
    },
    update(patch) {
      const next = buildReport({ ...snapshot, ...patch });
      const previous = observed;
      snapshot = next;
      observed = next;
      hasSnapshot = true;
      if (previous !== null && enabled) {
        const fromHeadline = previous.idle_headline;
        const toHeadline = next.idle_headline;
        if (fromHeadline !== null && toHeadline !== null && fromHeadline !== toHeadline) {
          if (toHeadline === "checking") {
            pendingChecking = { from: fromHeadline, dueAt: readNow() + HEARTBEAT_MS };
          } else {
            const checking = pendingChecking;
            pendingChecking = null;
            if (checking !== null && readNow() >= checking.dueAt) {
              enqueueTrigger({ kind: "idle_headline_changed", from: checking.from, to: "checking" });
            }
            const from = checking?.from ?? fromHeadline;
            if (from !== toHeadline) enqueueTrigger({ kind: "idle_headline_changed", from, to: toHeadline });
          }
        }
        const fromLayout = triggerLayoutDetail(previous);
        const toLayout = triggerLayoutDetail(next);
        if (fromLayout !== null && toLayout !== null && fromLayout !== toLayout) {
          enqueueTrigger({ kind: "live_layout_changed", from: fromLayout, to: toLayout });
        }
        const wasOpen = previous.popover?.open === true;
        const isOpen = next.popover?.open === true;
        const slot = next.popover?.slot ?? null;
        if (!wasOpen && isOpen && slot !== null) enqueueTrigger({ kind: "popover_opened", slot });
      }
      schedule();
    },
    tick() {
      const now = readNow();
      if (pendingChecking !== null && now >= pendingChecking.dueAt) {
        const from = pendingChecking.from;
        pendingChecking = null;
        if (snapshot.idle_headline === "checking") {
          enqueueTrigger({ kind: "idle_headline_changed", from, to: "checking" });
        }
      }
      if (enabled && hasSnapshot && now - lastSentAt >= HEARTBEAT_MS) {
        heartbeatPending = true;
        schedule();
      }
    },
    stats() {
      return { sent, dropped, errors };
    },
  };
}

function layoutDetail(snapshot: UiEvidenceRendererSnapshot): string | null {
  if (snapshot.layout_mode === null) return null;
  const parts: string[] = [snapshot.layout_mode];
  if (snapshot.arrangement !== null) parts.push(snapshot.arrangement);
  if (snapshot.card_form !== null) parts.push(snapshot.card_form);
  if (snapshot.pinned_side !== null) parts.push(snapshot.pinned_side);
  return parts.join(":");
}

function triggerLayoutDetail(snapshot: UiEvidenceRendererSnapshot): string | null {
  if (snapshot.layout_mode === null
    || snapshot.layout_mode === "unmeasured"
    || snapshot.layout_mode === "not_live_page") return null;
  return layoutDetail(snapshot);
}

