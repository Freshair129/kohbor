// UI-008 peripheral threat salience for the session-monitor map frame. Pure model: no clock, no DOM.
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { liveCopy, type LiveLocale } from "./copy.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { VISION_EVENT_MS } from "./state.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import type { CapturePhase, RiskView } from "./types.ts";

/**
 * "critical" is the admitted risk alert (the warning the Danger Meter already shows as critical).
 * "notice" is the visual, experimental enemy-missing notice: it marks the frame but is not a critical warning.
 * Which admitted warnings are critical stays open under DEC-RISK-DETAIL; nothing here creates a warning.
 */
export type MapThreat = "none" | "notice" | "critical";

export interface MapFrameView {
  threat: MapThreat;
  /** Labelled banner text for the warning lifetime; null when no warning is active. */
  banner: string | null;
  /** Stale or missing capture: the map is dimmed and labelled, and no threat or live mark is kept. */
  stale: boolean;
  staleLabel: string | null;
}

export interface MapFrameInput {
  risk: RiskView | null;
  /** Capture phase as shown (user invalidation already folded in by the caller). */
  phase: CapturePhase | null;
  paused: boolean;
  hasFrame: boolean;
  frameAgeMs: number | null;
  locale: LiveLocale;
}

/**
 * The warning lifetime is the lifetime of the admitted vision event in the read model (VISION_EVENT_MS after it
 * arrives, or until the next event replaces it). A revision replaces the alert, so it clears the critical state
 * within the same admission. A map that is not live never keeps a threat state: unknown coverage is not a warning
 * and not an all-clear.
 */
export function deriveMapFrame(input: MapFrameInput): MapFrameView {
  const text = liveCopy(input.locale);
  const live = input.phase === "live" && !input.paused;
  // Only a mounted picture can be dimmed; with no frame the stage shows its own placeholder text.
  const stale = !live && input.hasFrame;
  const staleLabel = stale
    ? input.phase === "stale" && input.frameAgeMs !== null && Number.isFinite(input.frameAgeMs)
      ? text.stale(String(Math.round(input.frameAgeMs)))
      : text.phase.stale
    : null;
  if (!live) return { threat: "none", banner: null, stale, staleLabel };
  const event = input.risk?.lastVisionEvent ?? null;
  if (event === "risk_alert") return { threat: "critical", banner: text.visionEvent.risk_alert, stale: false, staleLabel: null };
  if (event === "enemy_missing") return { threat: "notice", banner: text.visionEvent.enemy_missing, stale: false, staleLabel: null };
  return { threat: "none", banner: null, stale: false, staleLabel: null };
}

/** How long a new-sighting mark stays on the frame. Reuses the vision-event lifetime. // DEC-VISUALS */
export const SIGHTING_MARK_MS = VISION_EVENT_MS;

export interface SightingMark {
  id: number;
  added: number;
  at: number;
}

export interface SightingState {
  /** Last anonymous count seen under live capture; null when unknown (never 0 by default). */
  lastVisible: number | null;
  mark: SightingMark | null;
  nextId: number;
}

export const createSightingState = (): SightingState => ({ lastVisible: null, mark: null, nextId: 1 });

/**
 * Marks a newly admitted sighting once: the anonymous count rose between two known counts under live capture.
 * Unknown to known is not a new sighting (the enemy may have been there all along). Capture loss forgets the
 * previous count and drops any mark, so a stale map never keeps a live mark. A mark is never repeated: a later
 * rise gets a new id, and an unchanged count never re-marks.
 */
export function reduceSighting(state: SightingState, visible: number | null, live: boolean, now: number): SightingState {
  const mark = state.mark && now - state.mark.at <= SIGHTING_MARK_MS ? state.mark : null;
  if (!live || visible === null) return { ...state, lastVisible: null, mark: null };
  if (state.lastVisible !== null && visible > state.lastVisible) {
    return { lastVisible: visible, mark: { id: state.nextId, added: visible - state.lastVisible, at: now }, nextId: state.nextId + 1 };
  }
  return { ...state, lastVisible: visible, mark };
}

/** The mark to draw at `now`, or null after its lifetime. */
export function visibleSightingMark(state: SightingState, now: number): SightingMark | null {
  return state.mark && now - state.mark.at <= SIGHTING_MARK_MS ? state.mark : null;
}
