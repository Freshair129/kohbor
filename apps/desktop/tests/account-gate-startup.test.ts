import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";

// Required sign-in, first native run (2026-12-22): the control window asked for the account status
// before the native side had finished setup, the call failed, no gate was ever seen, and the shell
// rendered with the gate build. Synthetic: a fake invoker, not native evidence.

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.(?:[cm]?js|ts|mts|cts|json)$/.test(specifier)) {
      try { return nextResolve(`${specifier}.ts`, context); } catch { /* Try Node's normal resolver. */ }
    }
    return nextResolve(specifier, context);
  },
});

const { TauriAccountPort } = await import("../src/account/tauriAccountPort.ts");

const gateStatus = {
  state: "signed_out", displayName: null, avatarUrl: null, liveMatchBlocksHandoff: false,
  gate: { state: "sign_in_required", open: false, lockPending: false, daysLeft: null, networkNeeded: true, matchActive: false },
};

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

test("a failed first status read is retried until the gate is seen", async () => {
  let calls = 0;
  const port = new TauriAccountPort(async <T>(command: string): Promise<T> => {
    assert.equal(command, "account_status");
    calls += 1;
    if (calls === 1) throw new Error("state not managed yet");
    return gateStatus as T;
  });
  await port.refreshStatus();
  assert.equal(port.getState().gate, undefined, "no gate is known after the failed read");
  assert.equal(port.getState().state, "service_unavailable");
  await wait(900);
  assert.equal(calls, 2);
  assert.equal(port.getState().gate?.open, false);
  assert.equal(port.getState().gate?.state, "sign_in_required");
});

test("once a status was read the failed reads are not retried by the port", async () => {
  let calls = 0;
  const port = new TauriAccountPort(async <T>(): Promise<T> => {
    calls += 1;
    if (calls === 1) return gateStatus as T;
    throw new Error("later failure");
  });
  await port.refreshStatus();
  await port.refreshStatus();
  await wait(700);
  assert.equal(calls, 2);
  assert.equal(port.getState().gate?.state, "sign_in_required", "the known gate is kept");
});

test("a status that keeps failing is retried with a growing delay, one at a time", async () => {
  let calls = 0;
  const port = new TauriAccountPort(async <T>(): Promise<T> => {
    calls += 1;
    throw new Error("still starting");
  });
  await port.refreshStatus();
  await port.refreshStatus();
  assert.equal(calls, 2, "two explicit reads");
  await wait(600);
  assert.equal(calls, 3, "exactly one scheduled retry, not one per failed read");
});
