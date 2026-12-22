import type { OrbState } from "./orbModel.ts";

export type RingVoiceState = "listening" | "working" | "speaking" | "failed" | "cold";

/** What the host sends: the closed voice state name and nothing else (UI-045). `null` clears the ring. */
export interface RingWireSignal {
  state: RingVoiceState;
}

/** A wire signal with the turn number this window counts itself, so a critical-alert lock can hide one whole turn. */
export interface RingSignal extends RingWireSignal {
  turn: number;
}

export const RING_WIDTH_PX = 3;

/** How long the one-shot "failed" mark stays before the renderer clears it (the host sends no clearing signal after a failure). */
export const FAILED_HOLD_MS = 1200;

/**
 * Backstop for a host that stops reporting: with no new signal for this long the state is unknown, so no ring is shown.
 * It is well above the longest turn (15 s hold, then decode, answer and speech), so it never cuts a live turn short.
 */
export const STALE_SIGNAL_MS = 60_000;

/** How long the current mark may stay without a newer signal. */
export function ringHoldMs(state: RingVoiceState): number {
  return state === "failed" ? FAILED_HOLD_MS : STALE_SIGNAL_MS;
}

export interface RingView {
  kind: "solid" | "arc" | "flash" | "thin_arc";
  motion: "none" | "rotate" | "flash_once";
  dim: boolean;
  width_px: number;
}

export interface RingMemory {
  suppressed_turn: number;
}

export const INITIAL_RING_MEMORY: RingMemory = { suppressed_turn: -1 };

const RING_VOICE_STATES: readonly RingVoiceState[] = ["listening", "working", "speaking", "failed", "cold"];

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? value as Record<string, unknown> : null;
}

function voiceState(value: unknown): value is RingVoiceState {
  return typeof value === "string" && RING_VOICE_STATES.includes(value as RingVoiceState);
}

function turnNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

function memoryCopy(suppressed_turn: number): RingMemory {
  return { suppressed_turn };
}

function makeView(kind: RingView["kind"], motion: RingView["motion"], dim = false): RingView {
  return { kind, motion, dim, width_px: RING_WIDTH_PX };
}

function viewFor(state: RingVoiceState, reducedMotion: boolean): RingView {
  switch (state) {
    case "listening": return makeView("solid", "none");
    case "working": return makeView("arc", reducedMotion ? "none" : "rotate");
    case "speaking": return makeView("arc", "none");
    case "failed": return makeView("flash", reducedMotion ? "none" : "flash_once");
    case "cold": return makeView("thin_arc", "none", true);
  }
}

export function parseRingSignal(payload: unknown): RingWireSignal | null {
  try {
    const value = record(payload);
    if (!value || !Object.prototype.hasOwnProperty.call(value, "state")) return null;
    const state = value.state;
    return voiceState(state) ? { state } : null;
  } catch {
    return null;
  }
}

/**
 * Numbers the turns. The host clears the ring between two turns, so the first signal after a clear opens a new turn.
 * Call it for every host event, in order, before React can batch them away.
 */
export function createRingTurns(): (wire: RingWireSignal | null) => RingSignal | null {
  let turn = 0;
  let open = false;
  return (wire) => {
    if (wire === null) {
      open = false;
      return null;
    }
    if (!open) {
      turn += 1;
      open = true;
    }
    return { state: wire.state, turn };
  };
}

export function ringStep(
  signal: RingSignal | null,
  orb: OrbState,
  reducedMotion: boolean,
  memory: RingMemory,
): { view: RingView | null; memory: RingMemory } {
  let suppressedTurn = memory.suppressed_turn;

  if (orb.locked === true) {
    if (signal !== null && turnNumber(signal.turn)) {
      suppressedTurn = Math.max(suppressedTurn, signal.turn);
    }
    return { view: null, memory: memoryCopy(suppressedTurn) };
  }

  if (signal === null || !voiceState(signal.state) || !turnNumber(signal.turn)) {
    return { view: null, memory: memoryCopy(suppressedTurn) };
  }
  if (orb.visible !== true || signal.turn <= suppressedTurn) {
    return { view: null, memory: memoryCopy(suppressedTurn) };
  }
  return { view: viewFor(signal.state, reducedMotion), memory: memoryCopy(suppressedTurn) };
}
