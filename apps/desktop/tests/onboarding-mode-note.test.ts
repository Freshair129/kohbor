import assert from "node:assert/strict";
import test from "node:test";
import { noteApplies } from "../src/onboarding/setupChecklistModel.ts";
import { NEW_ONBOARDING, loadOnboarding, modeNoteSeen, saveOnboarding } from "../src/onboarding/onboardingStorage.ts";

test("Got it folds the note and it stays folded after a restart, completing no step", () => {
  const data = new Map<string, string>();
  const store = () => ({ getItem: (key: string) => data.get(key) ?? null, setItem: (key: string, value: string) => { data.set(key, value); } });
  const seen = modeNoteSeen(NEW_ONBOARDING);
  assert.deepEqual(seen, { ...NEW_ONBOARDING, mode_note_seen: true });
  saveOnboarding(store, seen);
  assert.deepEqual(loadOnboarding(store), seen);
});

test("the note belongs to steps 2 and 3 only", () => {
  assert.deepEqual([1, 2, 3, "done", "unknown"].map((step) => noteApplies(step as never)), [false, true, true, false, false]);
});
