import assert from "node:assert/strict";
import test from "node:test";
import { onboardingCopy } from "../src/copy.ts";
import type { ChecklistScreen, LockScreen } from "../src/onboarding/onboardingModel.ts";

/** Every leaf as `path = text`; functions are called so their text is checked too. */
function leaves(value: unknown, path = ""): [string, string][] {
  if (typeof value === "string") return [[path, value]];
  if (typeof value === "function") return [[path, (value as (a: number, b: number) => string)(2, 3)]];
  return Object.entries(value as object).flatMap(([key, child]) => leaves(child, path ? `${path}.${key}` : key));
}

test("both languages have the same keys and no empty text", () => {
  const th = leaves(onboardingCopy.th);
  const en = leaves(onboardingCopy.en);
  assert.deepEqual(th.map(([path]) => path), en.map(([path]) => path));
  for (const [path, text] of [...th, ...en]) assert.ok(text.trim().length > 0, path);
});

test("every screen the model can show has a title and a body", () => {
  // `unknown` shows an em dash, not text.
  const screens: Record<LockScreen | Exclude<ChecklistScreen, "unknown">, true> = {
    welcome: true, resume: true, busy: true, notfound: true, nosteam: true, multiple: true, write: true,
    port: true, secret: true, conflict: true, escape: true, install: true, closed: true, running: true,
    unknownDota: true, waiting: true, nodata: true, rejected: true, received: true, hostlost: true,
  };
  for (const locale of ["th", "en"] as const) {
    for (const screen of Object.keys(screens)) {
      const entry = onboardingCopy[locale][screen as keyof typeof screens];
      assert.ok(entry.title && entry.body, `${locale} ${screen}`);
    }
  }
});

test("no text says connected or receiving before data was received", () => {
  for (const [path, text] of [...leaves(onboardingCopy.en), ...leaves(onboardingCopy.th)]) {
    if (path.startsWith("received.")) continue;
    assert.doesNotMatch(text, /\bconnected\b|is receiving|เชื่อมต่อแล้ว|กำลังรับข้อมูล/i, path);
  }
});

test("release 1 offers no folder choice and no way to close the app", () => {
  for (const [path, text] of [...leaves(onboardingCopy.en), ...leaves(onboardingCopy.th)]) {
    assert.doesNotMatch(text, /choose .*folder|close app|เลือกโฟลเดอร์/i, path);
  }
});

test("the display mode note never says which mode was detected", () => {
  for (const [path, text] of [...leaves(onboardingCopy.en.mode), ...leaves(onboardingCopy.th.mode)]) {
    assert.doesNotMatch(text, /detected|you are using|ตรวจพบ|คุณกำลังใช้/i, path);
  }
});
