import assert from "node:assert/strict";
import { test } from "node:test";
import type { OrbState } from "../src/orb/orbModel.ts";
import type { RingMemory, RingSignal, RingVoiceState, RingView } from "../src/orb/orbRing.ts";

const ring = await import("../src/orb/orbRing.ts");
const { INITIAL_RING_MEMORY, RING_WIDTH_PX, parseRingSignal, ringStep } = ring;

const layout = {
  disc: 52,
  dead: 8,
  cy: 324,
  out_cx: 34,
  hot: { x: 8, y: 290, w: 28, h: 68 },
  panel_x: 72,
  panel_w: 231,
  sp: 1,
  monitor_h: 1080,
};

function orb(overrides: Partial<OrbState> = {}): OrbState {
  return {
    visible: true,
    phase: "tucked",
    reason: null,
    dwell_ms: 1000,
    charge_ms: null,
    locked: false,
    panel: null,
    layout,
    frame: null,
    ...overrides,
  };
}

function signal(state: RingVoiceState, turn = 7, player_started = true): RingSignal {
  return { state, turn, player_started };
}

function step(
  voice: RingSignal | null,
  state = orb(),
  reducedMotion = false,
  memory: RingMemory = { ...INITIAL_RING_MEMORY },
) {
  return ringStep(voice, state, reducedMotion, memory);
}

function expectedView(kind: RingView["kind"], motion: RingView["motion"], dim = false): RingView {
  return { kind, motion, dim, width_px: RING_WIDTH_PX };
}

test("P1 accepts each valid voice state and returns its exact payload fields", () => {
  for (const state of ["listening", "working", "speaking", "failed", "cold"] as const) {
    const parsed = parseRingSignal({ state, turn: 4, player_started: true });
    assert.deepEqual(parsed, { state, turn: 4, player_started: true });
  }
});

test("P1 rejects an unknown state", () => {
  assert.equal(parseRingSignal({ state: "thinking", turn: 4, player_started: true }), null);
});

test("P1 rejects missing signal fields", () => {
  for (const payload of [
    { turn: 4, player_started: true },
    { state: "listening", player_started: true },
    { state: "listening", turn: 4 },
  ]) {
    assert.equal(parseRingSignal(payload), null);
  }
});

test("P1 rejects non-integer, negative, non-finite, and non-number turns", () => {
  for (const turn of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY, "4"]) {
    assert.equal(parseRingSignal({ state: "listening", turn, player_started: true }), null);
  }
});

test("P1 rejects a non-boolean player_started value", () => {
  for (const player_started of [0, 1, "true", null]) {
    assert.equal(parseRingSignal({ state: "listening", turn: 4, player_started }), null);
  }
});

test("P1 rejects non-object payloads", () => {
  for (const payload of [null, [], "listening", 4, true]) {
    assert.equal(parseRingSignal(payload), null);
  }
});

test("P1 drops extra payload fields", () => {
  const parsed = parseRingSignal({ state: "listening", turn: 4, player_started: true, text: "private", level: 0.8 });
  assert.deepEqual(parsed && Object.keys(parsed).sort(), ["player_started", "state", "turn"]);
});

test("R1 null signal and unknown state show no ring", () => {
  assert.equal(step(null).view, null);
  const unknown = { state: "future-state", turn: 7, player_started: true } as unknown as RingSignal;
  assert.equal(step(unknown).view, null);
});

test("R2 an invisible hidden orb hides every voice state", () => {
  for (const state of ["listening", "working", "speaking", "failed", "cold"] as const) {
    assert.equal(step(signal(state), orb({ visible: false, phase: "hidden" })).view, null);
  }
});

test("R2 a visible orb can show in tucked, out, and open phases", () => {
  for (const phase of ["tucked", "out", "open"] as const) {
    assert.deepEqual(step(signal("listening"), orb({ phase })).view, expectedView("solid", "none"));
  }
});

test("R3 a locked orb hides the signal and records its turn", () => {
  const result = step(signal("listening", 12), orb({ locked: true }), false, { suppressed_turn: 4 });
  assert.equal(result.view, null);
  assert.deepEqual(result.memory, { suppressed_turn: 12 });
});

test("R3 and R11 a lock with no signal leaves suppression memory unchanged", () => {
  const memory = { suppressed_turn: 9 };
  const result = step(null, orb({ locked: true }), false, memory);
  assert.deepEqual(result, { view: null, memory: { suppressed_turn: 9 } });
});

test("R4 and R11 equal and older turns stay hidden after a lock", () => {
  const memory = { suppressed_turn: 11 };
  for (const turn of [11, 10]) {
    assert.equal(step(signal("working", turn), orb(), false, memory).view, null);
  }
});

test("R3 and R11 a larger turn shows after a lock ends", () => {
  assert.deepEqual(
    step(signal("working", 12), orb(), false, { suppressed_turn: 11 }).view,
    expectedView("arc", "rotate"),
  );
});

test("R10 a lock with an older turn never decreases suppression memory", () => {
  const result = step(signal("failed", 3), orb({ locked: true }), false, { suppressed_turn: 8 });
  assert.deepEqual(result.memory, { suppressed_turn: 8 });
});

test("R5 cold without a player-started turn stays hidden", () => {
  assert.equal(step(signal("cold", 7, false)).view, null);
});

test("R5 cold with a player-started turn shows the thin dim arc", () => {
  assert.deepEqual(step(signal("cold", 7, true)).view, expectedView("thin_arc", "none", true));
});

test("R5 other voice states ignore player_started", () => {
  for (const state of ["listening", "working", "speaking", "failed"] as const) {
    assert.notEqual(step(signal(state, 7, false)).view, null, `${state} false`);
    assert.notEqual(step(signal(state, 7, true)).view, null, `${state} true`);
  }
});

test("R6 (L) maps all five states with and without reduced motion", () => {
  const cases: { state: RingVoiceState; reduced: boolean; expected: RingView }[] = [
    { state: "listening", reduced: false, expected: expectedView("solid", "none") },
    { state: "listening", reduced: true, expected: expectedView("solid", "none") },
    { state: "working", reduced: false, expected: expectedView("arc", "rotate") },
    { state: "working", reduced: true, expected: expectedView("arc", "none") },
    { state: "speaking", reduced: false, expected: expectedView("arc", "none") },
    { state: "speaking", reduced: true, expected: expectedView("arc", "none") },
    { state: "failed", reduced: false, expected: expectedView("flash", "flash_once") },
    { state: "failed", reduced: true, expected: expectedView("flash", "none") },
    { state: "cold", reduced: false, expected: expectedView("thin_arc", "none", true) },
    { state: "cold", reduced: true, expected: expectedView("thin_arc", "none", true) },
  ];
  for (const item of cases) {
    assert.deepEqual(step(signal(item.state), orb(), item.reduced).view, item.expected, `${item.state}, reduced=${item.reduced}`);
  }
});

test("R7 (L) keeps the fixed width for every visible state and motion flag", () => {
  for (const state of ["listening", "working", "speaking", "failed", "cold"] as const) {
    for (const reducedMotion of [false, true]) {
      const view = step(signal(state), orb(), reducedMotion).view;
      assert.ok(view, `${state}, reduced=${reducedMotion} must be visible`);
      assert.equal(view.width_px, RING_WIDTH_PX);
    }
  }
});

test("R8 returns only the four RingView fields", () => {
  const view = step(signal("listening")).view;
  assert.ok(view);
  assert.deepEqual(Object.keys(view).sort(), ["dim", "kind", "motion", "width_px"]);
});

test("R9 recursively frozen inputs do not throw", () => {
  const frozenSignal = Object.freeze({ ...signal("working") });
  const frozenOrb = Object.freeze({ ...orb(), layout: Object.freeze({ ...layout, hot: Object.freeze({ ...layout.hot }) }) });
  const frozenMemory = Object.freeze({ suppressed_turn: -1 });
  assert.doesNotThrow(() => ringStep(frozenSignal, frozenOrb, false, frozenMemory));
});

test("R9 equal inputs produce deeply equal outputs", () => {
  const first = step(signal("speaking"));
  const second = step(signal("speaking"));
  assert.deepEqual(first, second);
});

test("R9 returns a new memory object", () => {
  const memory = { suppressed_turn: 2 };
  const result = step(signal("listening"), orb(), false, memory);
  assert.notStrictEqual(result.memory, memory);
});
