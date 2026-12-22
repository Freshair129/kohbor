import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";

// Required-sign-in follow-up: the optional sign-in wording on pages A1/A1b/A1c must change only when
// the native status carries a gate. Synthetic: no native process, no network.
// Thai and English wording here is UNREVIEWED; the owner's wording review is still open.

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.(?:[cm]?js|ts|mts|cts|json)$/.test(specifier)) {
      try { return nextResolve(`${specifier}.ts`, context); } catch { /* Try Node's normal resolver. */ }
    }
    return nextResolve(specifier, context);
  },
});

const vm = await import("../src/account/accountViewModel.ts");
const gate = await import("../src/account/gate.ts");
const { guestAccountPort } = await import("../src/account/accountView.ts");

const OPTIONAL_TH = /ไม่บังคับ|ทางเลือก|โดยไม่ต้องเข้าสู่ระบบ|แบบไม่เข้าสู่ระบบ|แม้ไม่เข้าสู่ระบบ/;
const OPTIONAL_EN = /optional|without signing in|without one|skip/i;
const KEYS = ["guest.title", "guest.body", "signin.promise", "guest.no_google"] as const;

const guest = guestAccountPort.getState();
const nativeGate = (matchActive: boolean) => gate.gateFromNative({
  state: "open", open: true, lockPending: matchActive, daysLeft: null, networkNeeded: false, matchActive,
});
const gated = (over: Record<string, unknown> = {}) => ({ ...guest, gate: nativeGate(false), ...over });

test("without a gate the shipped optional wording is unchanged", () => {
  assert.equal(vm.accountCopy("th", "guest.title"), "บัญชี (ไม่บังคับ)");
  assert.equal(vm.accountCopy("en", "guest.title"), "Account (optional)");
  const model = vm.buildAccountViewModel(guest, "th");
  assert.equal(model.signInRequired, false);
  assert.equal(model.title, "บัญชี (ไม่บังคับ)");
  assert.match(model.copy["guest.body"], /ใช้ได้โดยไม่ต้องเข้าสู่ระบบ/);
  assert.equal(vm.accountControlStatus(guest, "en"), "Account (optional)");
});

test("with a gate the A1, A1b and A1c pages carry no optional wording in either locale", () => {
  const snapshots = [
    gated({ serviceOpen: true }),
    gated({ serviceOpen: false }),
    gated({ serviceOpen: true, liveMatch: true, gate: nativeGate(true) }),
  ];
  const seen = new Set<string>();
  for (const snapshot of snapshots) {
    for (const locale of ["th", "en"] as const) {
      const model = vm.buildAccountViewModel(snapshot, locale);
      seen.add(model.screenId);
      assert.equal(model.signInRequired, true);
      const bad = locale === "th" ? OPTIONAL_TH : OPTIONAL_EN;
      for (const key of KEYS) assert.doesNotMatch(model.copy[key], bad, `${model.screenId} ${locale} ${key}`);
      assert.doesNotMatch(model.title, bad, `${model.screenId} ${locale} title`);
      assert.doesNotMatch(vm.accountControlStatus(snapshot, locale), bad, `${locale} control status`);
    }
  }
  assert.deepEqual([...seen].sort(), ["A1", "A1b", "A1c"]);
});

test("the gated wording says sign-in is required and keeps the local data promise", () => {
  const model = vm.buildAccountViewModel(gated({ serviceOpen: true }), "en");
  assert.match(model.copy["signin.promise"], /need to sign in/i);
  assert.match(model.copy["guest.body"], /required/i);
  assert.match(model.copy["guest.no_google"], /not deleted/i);
});

test("gating does not change the other keys or the screen set", () => {
  for (const locale of ["th", "en"] as const) {
    for (const key of Object.keys(vm.ACCOUNT_COPY[locale]) as (keyof typeof vm.ACCOUNT_COPY.en)[]) {
      if ((KEYS as readonly string[]).includes(key)) continue;
      assert.equal(vm.accountCopy(locale, key, {}, true), vm.accountCopy(locale, key), `${locale} ${key}`);
    }
  }
});

test("AccountPages routes every label through the gate-aware copy", () => {
  const source = readFileSync(new URL("../src/account/AccountPages.tsx", import.meta.url), "utf8");
  assert.match(source, /accountCopy\(locale, key, \{\}, model\.signInRequired\)/);
});
