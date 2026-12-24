import assert from "node:assert/strict";
import test from "node:test";
import { inertAround, lockKey } from "../src/onboarding/setupLockModel.ts";
import { newRun, reduceRun } from "../src/onboarding/onboardingModel.ts";

test("Tab stays inside the step and Esc asks for the leave screen", () => {
  assert.deepEqual(lockKey("Tab", false, 3, 4), { type: "focus", index: 0 });
  assert.deepEqual(lockKey("Tab", true, 0, 4), { type: "focus", index: 3 });
  assert.equal(lockKey("Tab", false, 1, 4), null);
  assert.deepEqual(lockKey("Tab", false, -1, 4), { type: "focus", index: 0 });
  assert.deepEqual(lockKey("Tab", true, -1, 4), { type: "focus", index: 3 });
  assert.deepEqual(lockKey("Escape", false, 0, 4), { type: "escape" });
  assert.equal(lockKey("Enter", false, 0, 4), null);
});

test("Esc opens and closes the leave screen and does nothing while busy", () => {
  const opened = reduceRun(newRun(null), { type: "escape_key" });
  assert.equal(opened.escapeOpen, true);
  assert.equal(reduceRun(opened, { type: "escape_key" }).escapeOpen, false);
  const busy = reduceRun(newRun(null), { type: "install_pressed" });
  assert.equal(reduceRun(busy, { type: "escape_key" }), busy);
});

interface Node { inert: boolean; parentElement: Node | null; children: Node[]; classList: { contains(name: string): boolean } }
const node = (name: string, children: Node[] = []): Node => {
  const result: Node = { inert: false, parentElement: null, children, classList: { contains: (value) => value === name } };
  for (const child of children) child.parentElement = result;
  return result;
};

test("everything around the step is inert and released on exit", () => {
  const step = node("setup-lock");
  const header = node("header");
  const footer = node("footer");
  const main = node("shell-main", [header, step, footer]);
  const rail = node("rail");
  const other = node("other");
  other.inert = true;
  const dev = node("shell-dev-layer");
  const app = node("app", [dev, rail, main, other]);
  const restore = inertAround(step, app);
  assert.deepEqual([header, footer, rail, step, main, dev].map((n) => n.inert), [true, true, true, false, false, false]);
  restore();
  assert.deepEqual([header, footer, rail, other].map((n) => n.inert), [false, false, false, true]);
});
