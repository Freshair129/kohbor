import assert from "node:assert/strict";
import { test } from "node:test";

const model = await import("../src/orbProbeModel.ts").catch(() => null) as Record<string, any> | null;

function api(name: string): any {
  assert.ok(model, "orb probe model is implemented");
  assert.equal(typeof model[name], "function", `${name} is exported`);
  return model[name];
}

test("orb clicks toggle the fake panel and increment the click counter", () => {
  const initial = api("initialOrbProbeState");
  const reduce = api("reduceOrbProbeClick");
  let state = initial();

  state = reduce(state, "orb");
  assert.deepEqual(state, { open: true, clicks: 1 });
  state = reduce(state, "orb");
  assert.deepEqual(state, { open: false, clicks: 2 });
});

test("fake panel buttons count clicks without closing the panel", () => {
  const reduce = api("reduceOrbProbeClick");
  const state = reduce({ open: true, clicks: 7 }, "b");
  assert.deepEqual(state, { open: true, clicks: 8 });
});

test("counter text shows the current clicks against the 200-click target", () => {
  const text = api("orbProbeCounterText");
  assert.equal(text(0), "คลิกแล้ว 0 / 200");
  assert.equal(text(200), "คลิกแล้ว 200 / 200");
});
