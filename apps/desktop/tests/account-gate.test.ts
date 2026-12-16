import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";

// Required-sign-in slice S3 (frontend gate). Synthetic: no native process, no network.
// Authority: DEC-MON-ACCOUNT-REQUIRED-20261211; plan 2026-12-15-required-signin-build-plan.md section 2.

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.(?:[cm]?js|ts|mts|cts|json)$/.test(specifier)) {
      try { return nextResolve(`${specifier}.ts`, context); } catch { /* Try Node's normal resolver. */ }
    }
    return nextResolve(specifier, context);
  },
});

const gate = await import("../src/account/gate.ts");
const { TauriAccountPort } = await import("../src/account/tauriAccountPort.ts");

type NativeGate = {
  state: string; open: boolean; lockPending: boolean; daysLeft: number | null;
  networkNeeded: boolean; matchActive: boolean;
};

const nativeGate = (state: string, values: Partial<NativeGate> = {}): NativeGate => ({
  state, open: state === "open" || state === "open_offline", lockPending: false, daysLeft: null,
  networkNeeded: state !== "open" && state !== "open_offline", matchActive: false, ...values,
});

function status(state: string, extra: Record<string, unknown> = {}) {
  return { state, displayName: null, avatarUrl: null, liveMatchBlocksHandoff: false, ...extra };
}

async function portWith(response: unknown) {
  const port = new TauriAccountPort(async () => response as never);
  await port.refreshStatus();
  return port;
}

test("a status without a gate field keeps the shipped snapshot shape exactly (flag off)", async () => {
  const port = await portWith(status("signed_out"));
  const snapshot = port.getState();
  assert.equal("gate" in snapshot, false, "no gate key may appear when the native status has none");
  assert.equal(snapshot.state, "signed_out");
  assert.equal(port.get().state, "guest");
});

test("signed in with a gate that is open maps to the online view and carries the gate", async () => {
  const port = await portWith(status("signed_in", { displayName: "A", gate: nativeGate("open") }));
  assert.equal(port.getState().state, "signed_in_online");
  assert.equal(port.getState().gate?.state, "open");
  assert.equal(port.get().state, "online");
});

test("open_offline maps to signed_in_offline with days left", async () => {
  const port = await portWith(status("service_unavailable", { gate: nativeGate("open_offline", { daysLeft: 12 }) }));
  const snapshot = port.getState();
  assert.equal(snapshot.state, "signed_in_offline");
  assert.equal(snapshot.gate?.daysLeft, 12);
  assert.equal(port.get().state, "offline");
});

test("session_revoked maps to the expired view", async () => {
  const port = await portWith(status("signed_out", { gate: nativeGate("session_revoked") }));
  assert.equal(port.getState().state, "session_revoked");
  assert.equal(port.get().state, "expired");
  assert.equal(port.getState().gate?.state, "session_revoked");
});

test("verify_required, lock pending and the native match flag cross the port", async () => {
  const port = await portWith(status("service_unavailable", {
    gate: nativeGate("verify_required", { open: true, lockPending: true, matchActive: true, networkNeeded: true }),
  }));
  const g = port.getState().gate;
  assert.equal(g?.state, "verify_required");
  assert.equal(g?.lockPending, true);
  assert.equal(g?.networkNeeded, true);
  assert.equal(g?.matchActive, true);
});

test("with a gate the native match definition wins over the shell's own phase push", async () => {
  const port = await portWith(status("signed_out", { gate: nativeGate("sign_in_required", { matchActive: true, open: true, lockPending: true }) }));
  port.setLiveMatch(false); // the shell excludes PostGame; the native rule includes it
  assert.equal(port.getState().liveMatch, true);
  const off = await portWith(status("signed_out", { gate: nativeGate("sign_in_required") }));
  off.setLiveMatch(true);
  await off.refreshStatus();
  assert.equal(off.getState().liveMatch, false);
});

test("without a gate the shell's phase push still overrides, as today", async () => {
  const port = await portWith(status("signed_out"));
  port.setLiveMatch(true);
  assert.equal(port.getState().liveMatch, true);
});

test("an unknown or malformed gate fails closed", () => {
  const parsed = gate.gateFromNative({ state: "surprise", open: true });
  assert.equal(parsed?.open, false);
  assert.equal(parsed?.state, "verify_required");
  assert.equal(gate.gateFromNative(undefined), undefined);
  assert.equal(gate.gateFromNative(null), undefined);
});

test("screen resolution covers every state of the build plan", () => {
  const g = (state: string, values: Partial<NativeGate> = {}) => gate.gateFromNative(nativeGate(state, values));
  const idle = { state: "signed_out", requestFailed: false };
  assert.equal(gate.resolveGateScreen(undefined, idle), null);
  assert.equal(gate.resolveGateScreen(g("open"), idle), null);
  assert.equal(gate.resolveGateScreen(g("open_offline", { daysLeft: 9 }), idle), null);
  assert.equal(gate.resolveGateScreen(g("sign_in_required"), idle), "G1");
  assert.equal(gate.resolveGateScreen(g("sign_in_required"), { state: "browser_handoff", requestFailed: false }), "G2");
  assert.equal(gate.resolveGateScreen(g("sign_in_required"), { state: "signing_in", requestFailed: false }), "G2");
  assert.equal(gate.resolveGateScreen(g("sign_in_required"), { state: "service_unavailable", requestFailed: true }), "G3");
  assert.equal(gate.resolveGateScreen(g("verify_required"), { state: "service_unavailable", requestFailed: true }), "G5");
  assert.equal(gate.resolveGateScreen(g("session_revoked"), idle), "G6");
  assert.equal(gate.resolveGateScreen(g("session_revoked"), { state: "browser_handoff", requestFailed: false }), "G2");
  // The native rule never reports a closed gate during a match; if it ever did, G7 explains the wait.
  assert.equal(gate.resolveGateScreen(g("sign_in_required", { matchActive: true, open: false }), idle), "G7");
  // Lock deferred by a match: the shell stays (open true), no screen.
  assert.equal(gate.resolveGateScreen(g("sign_in_required", { matchActive: true, open: true, lockPending: true }), idle), null);
});

test("Thai wording is the plan's proposal, unreviewed, and has no 'optional' claim", () => {
  const th = (key: string, values?: Record<string, string | number>) => gate.gateCopy("th", key as never, values);
  assert.equal(th("g1.title"), "เข้าสู่ระบบก่อนเริ่มใช้งาน");
  assert.equal(th("g1.action"), "เข้าสู่ระบบด้วย Google");
  assert.equal(th("g3.title"), "ต้องต่อเน็ตเพื่อเข้าสู่ระบบครั้งแรก");
  assert.equal(th("g3.action"), "ลองเชื่อมต่ออีกครั้ง");
  assert.equal(th("g4b.line", { n: 3 }), "ต้องต่อเน็ตเพื่อตรวจสอบบัญชีภายใน 3 วัน");
  assert.equal(th("g5.title"), "ต้องต่อเน็ตเพื่อตรวจสอบบัญชี");
  assert.match(th("g5.body", { v: 30 }), /นานเกิน 30 วัน/);
  assert.equal(th("g6.title"), "เครื่องนี้ออกจากระบบแล้ว");
  assert.match(th("g6.body"), /ประวัติการเล่นในเครื่องยังอยู่/);
  assert.equal(th("g7.title"), "รอจบแมตช์ก่อนเข้าสู่ระบบ");
  assert.equal(th("g8.reason"), "ออกจากระบบได้เมื่อแมตช์จบ");
  assert.equal(th("g10.title"), "เวอร์ชันนี้ต้องเข้าสู่ระบบก่อนใช้งาน");
  assert.equal(th("g10.body.signed_in"), "คุณเข้าสู่ระบบอยู่แล้ว ไม่ต้องทำอะไร");
  for (const locale of ["th", "en"] as const) {
    for (const key of Object.keys(gate.GATE_COPY[locale])) {
      assert.doesNotMatch(gate.GATE_COPY[locale][key as keyof typeof gate.GATE_COPY.th], /ไม่บังคับ|optional/i, `${locale} ${key}`);
    }
  }
});

test("both locales define exactly the same keys", () => {
  assert.deepEqual(Object.keys(gate.GATE_COPY.en).sort(), Object.keys(gate.GATE_COPY.th).sort());
});

test("the quiet near-expiry line shows only offline within three days and never as a dialog", () => {
  const g = (days: number | null, state = "open_offline") => gate.gateFromNative(nativeGate(state, { daysLeft: days }));
  assert.equal(gate.gateNotice(g(4), "th"), null);
  const notice = gate.gateNotice(g(3), "th");
  assert.equal(notice?.id, "G4b");
  assert.equal(notice?.text, "ต้องต่อเน็ตเพื่อตรวจสอบบัญชีภายใน 3 วัน");
  assert.equal(gate.gateNotice(g(0), "th")?.id, "G4b");
  assert.equal(gate.gateNotice(g(null, "open"), "th"), null);
  assert.equal(gate.gateNotice(undefined, "th"), null);
});

test("a lock deferred by a match shows one quiet line and nothing else", () => {
  const pending = gate.gateFromNative(nativeGate("verify_required", { open: true, lockPending: true, matchActive: true }));
  const notice = gate.gateNotice(pending, "th");
  assert.equal(notice?.id, "pending");
  assert.ok(notice && notice.text.length > 0);
});

test("sign-out is blocked in a match only when the gate is present", () => {
  const withGate = { state: "signed_in_online", liveMatch: true, gate: gate.gateFromNative(nativeGate("open", { matchActive: true })) };
  assert.equal(gate.signOutBlockedByMatch(withGate as never), true);
  assert.equal(gate.signOutBlockedByMatch({ ...withGate, gate: undefined } as never), false);
  assert.equal(gate.signOutBlockedByMatch({ ...withGate, gate: gate.gateFromNative(nativeGate("open")) } as never), false);
});

test("the readiness account line changes only when the gate is present", () => {
  const text = { accountDetail: "old optional wording", accountDetailRequired: "new required wording" };
  assert.equal(gate.readinessAccountDetail(text, false), "old optional wording");
  assert.equal(gate.readinessAccountDetail(text, true), "new required wording");
});

test("the shipped copy file keeps its optional wording and adds the required line beside it", async () => {
  const { copy } = await import("../src/copy.ts");
  assert.equal(copy("th").readiness.accountDetail, "ไม่บังคับ — ฟังก์ชันในเครื่องใช้ได้โดยไม่ต้องล็อกอิน");
  assert.equal(copy("en").readiness.accountDetail, "Optional — local functions work without signing in");
  assert.ok(copy("th").readiness.accountDetailRequired.length > 0);
  assert.ok(copy("en").readiness.accountDetailRequired.length > 0);
  assert.doesNotMatch(copy("th").readiness.accountDetailRequired, /ไม่บังคับ/);
});

test("the Thai screens are marked unreviewed in the source", () => {
  const source = readFileSync(new URL("../src/account/gate.ts", import.meta.url), "utf8");
  assert.match(source, /unreviewed/i);
});
