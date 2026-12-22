import type { OrbState } from "./orbModel.ts";

export type RingVoiceState = "listening" | "working" | "speaking" | "failed" | "cold";

export interface RingSignal {
  state: RingVoiceState;
  turn: number;
  player_started: boolean;
}

export const RING_WIDTH_PX = 3;

/** How long the one-shot "failed" mark stays before the renderer clears it (the host sends no clearing signal after a failure). */
export const FAILED_HOLD_MS = 1200;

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

export function parseRingSignal(payload: unknown): RingSignal | null {
  try {
    const value = record(payload);
    if (!value) return null;
    if (!Object.prototype.hasOwnProperty.call(value, "state")
      || !Object.prototype.hasOwnProperty.call(value, "turn")
      || !Object.prototype.hasOwnProperty.call(value, "player_started")) return null;

    const state = value.state;
    const turn = value.turn;
    const player_started = value.player_started;
    if (!voiceState(state) || !turnNumber(turn) || typeof player_started !== "boolean") return null;

    return { state, turn, player_started };
  } catch {
    return null;
  }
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
  if (signal.state === "cold" && signal.player_started !== true) {
    return { view: null, memory: memoryCopy(suppressedTurn) };
  }

  return { view: viewFor(signal.state, reducedMotion), memory: memoryCopy(suppressedTurn) };
}
