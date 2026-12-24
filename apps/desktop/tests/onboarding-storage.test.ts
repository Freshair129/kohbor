import assert from "node:assert/strict";
import test from "node:test";
import {
  checklistDone,
  checklistHidden,
  installSucceeded,
  loadOnboarding,
  lockShown,
  modeNoteSeen,
  NEW_ONBOARDING,
  ONBOARDING_STORAGE_KEY,
  playerLeft,
  saveOnboarding,
} from "../src/onboarding/onboardingStorage.ts";
import { GSI_FIRST_RUN_STORAGE_KEY } from "../src/shell/gsiSetupModel.ts";

function memory(initial: Record<string, string> = {}) {
  const values = new Map(Object.entries(initial));
  const writes: string[] = [];
  const store = {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => {
      writes.push(key);
      values.set(key, value);
    },
  };
  return { values, writes, store: () => store };
}
const denied = () => {
  throw new Error("storage denied");
};

test("migration of the earlier dialog answer writes nothing and keeps the old key", () => {
  for (const [old, expected] of [
    [undefined, null],
    ["accepted", null],
    ["unknown", null],
    ["declined", { ...NEW_ONBOARDING, legacy: true }],
  ] as const) {
    const fake = memory(old === undefined ? {} : { [GSI_FIRST_RUN_STORAGE_KEY]: old });
    assert.deepEqual(loadOnboarding(fake.store), expected, String(old));
    assert.deepEqual(fake.writes, []);
    assert.equal(fake.values.get(GSI_FIRST_RUN_STORAGE_KEY), old);
  }
});

test("a saved state round-trips and wins over the old answer", () => {
  const fake = memory({ [GSI_FIRST_RUN_STORAGE_KEY]: "declined" });
  const state = playerLeft(NEW_ONBOARDING, "no_dota");
  assert.equal(saveOnboarding(fake.store, state), true);
  assert.deepEqual(loadOnboarding(fake.store), state);
  assert.deepEqual(fake.writes, [ONBOARDING_STORAGE_KEY]);
  assert.equal(fake.values.get(GSI_FIRST_RUN_STORAGE_KEY), "declined");
});

test("bad JSON, another shape and read errors are unreadable", () => {
  for (const text of [
    "{",
    "null",
    "[]",
    JSON.stringify({ ...NEW_ONBOARDING, v: 2 }),
    JSON.stringify({ ...NEW_ONBOARDING, leave: "soon" }),
    JSON.stringify({ ...NEW_ONBOARDING, done: "yes" }),
    JSON.stringify({ v: 1 }),
  ]) {
    assert.equal(loadOnboarding(memory({ [ONBOARDING_STORAGE_KEY]: text }).store), "unreadable", text);
  }
  assert.equal(loadOnboarding(denied), "unreadable");
  assert.equal(saveOnboarding(denied, NEW_ONBOARDING), false);
});

test("state changes", () => {
  assert.equal(lockShown(NEW_ONBOARDING).started, true);
  const left = playerLeft(NEW_ONBOARDING, "later");
  assert.deepEqual([left.started, left.leave], [true, "later"]);
  const installed = installSucceeded(checklistDone(left), false);
  assert.deepEqual([installed.started, installed.leave, installed.done], [true, null, false]);
  assert.equal(installSucceeded(left, true), left, "data already arrived: nothing to restart");
  assert.equal(checklistDone(NEW_ONBOARDING).done, true);
  assert.equal(checklistHidden(NEW_ONBOARDING, true).hidden, true);
  assert.equal(modeNoteSeen(NEW_ONBOARDING).mode_note_seen, true);
  assert.equal(modeNoteSeen(NEW_ONBOARDING).done, false, "the note completes no step");
});
