import assert from "node:assert/strict";
import { test } from "node:test";
import type { OrbState } from "../src/orb/orbModel.ts";
import type { RingMemory, RingSignal, RingVoiceState, RingView } from "../src/orb/orbRing.ts";

const ring = await import("../src/orb/orbRing.ts");
const { FAILED_HOLD_MS, INITIAL_RING_MEMORY, RING_WIDTH_PX, STALE_SIGNAL_MS, createRingTurns, parseRingSignal, ringHoldMs, ringStep } = ring;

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

function signal(state: RingVoiceState, turn = 7): RingSignal {
  return { state, turn };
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

test("P1 accepts each closed voice state and returns only the state name", () => {
  for (const state of ["listening", "working", "speaking", "failed", "cold"] as const) {
    assert.deepEqual(parseRingSignal({ state }), { state });
  }
});

test("P1 rejects an unknown or missing state", () => {
  assert.equal(parseRingSignal({ state: "thinking" }), null);
  assert.equal(parseRingSignal({}), null);
});

test("P1 rejects non-object payloads", () => {
  for (const payload of [null, [], "listening", 4, true]) {
    assert.equal(parseRingSignal(payload), null);
  }
});

test("P1 drops every field beyond the state name", () => {
  assert.deepEqual(parseRingSignal({ state: "listening", turn: 4, player_started: true, text: "private", level: 0.8 }), { state: "listening" });
});

test("T1 signals between two clears share one turn number and the next turn gets a larger one", () => {
  const number = createRingTurns();
  assert.deepEqual(number({ state: "cold" }), { state: "cold", turn: 1 });
  assert.deepEqual(number({ state: "listening" }), { state: "listening", turn: 1 });
  assert.deepEqual(number({ state: "working" }), { state: "working", turn: 1 });
  assert.equal(number(null), null);
  assert.equal(number(null), null);
  assert.deepEqual(number({ state: "listening" }), { state: "listening", turn: 2 });
});

test("T2 a turn locked by a critical alert stays hidden and the turn after the next clear shows", () => {
  const number = createRingTurns();
  const locked = step(number({ state: "listening" }), orb({ locked: true }));
  assert.equal(step(number({ state: "speaking" }), orb(), false, locked.memory).view, null);
  number(null);
  assert.deepEqual(step(number({ state: "listening" }), orb(), false, locked.memory).view, expectedView("solid", "none"));
});

test("H1 the failed mark keeps its short hold and every other state has a backstop longer than any turn", () => {
  assert.equal(ringHoldMs("failed"), FAILED_HOLD_MS);
  // Hold cap 15 s, then decode 5 s, answer 6 s and first speech 3 s; the backstop must never cut a live turn short.
  assert.ok(STALE_SIGNAL_MS >= 2 * (15_000 + 5_000 + 6_000 + 3_000));
  for (const state of ["listening", "working", "speaking", "cold"] as const) {
    assert.equal(ringHoldMs(state), STALE_SIGNAL_MS);
  }
});

test("R1 null signal and unknown state show no ring", () => {
  assert.equal(step(null).view, null);
  const unknown = { state: "future-state", turn: 7 } as unknown as RingSignal;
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

test("R5 cold shows the thin dim arc (the host sends it only for a turn the player started)", () => {
  assert.deepEqual(step(signal("cold")).view, expectedView("thin_arc", "none", true));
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
