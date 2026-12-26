import test, { beforeEach } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

// Issue 428: the sign-in screen names the real problem instead of always saying "connect to the
// internet". Synthetic: a fake native side, no network. The wording is UNREVIEWED by the owner.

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

const native = (state: string, gateState: string, reason?: string) => ({
  state, displayName: null, avatarUrl: null, liveMatchBlocksHandoff: false, ...(reason ? { reason } : {}),
  gate: { state: gateState, open: gateState === "open_offline", lockPending: false, daysLeft: null, networkNeeded: true, matchActive: false },
});

type Call = { command: string; args?: Record<string, unknown> };
let calls: Call[] = [];
let online = true;
beforeEach(() => { calls = []; online = true; });

function portWith(answers: Record<string, () => unknown>) {
  return new TauriAccountPort(async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    calls.push(args ? { command, args } : { command });
    return answers[command]?.() as T;
  }, () => online);
}

const signedOut = () => native("signed_out", "sign_in_required");
const failed = (reason?: string) => () => native("service_unavailable", "sign_in_required", reason);
const g3 = () => `${gate.gateCopy("en", "g3.title")} ${gate.gateCopy("en", "g3.body")}`;
const screen = (port: InstanceType<typeof TauriAccountPort>) => {
  const { state, requestFailed, gate: current } = port.getState();
  return gate.resolveGateScreen(current, { state, requestFailed });
};

test("a blocked service is not reported as a missing internet connection", async () => {
  const port = portWith({ account_status: signedOut, account_sign_in: failed("network") });
  await port.refreshStatus();
  await port.signIn();
  assert.equal(screen(port), "G3");
  assert.doesNotMatch(g3(), /You need a connection|Connect to the internet and try/);
  assert.match(g3(), /another network/);
  assert.match(gate.gateCopy("th", "g3.body"), /เครือข่ายอื่น/);
});

test("with no network at all the shipped text stays", async () => {
  online = false;
  const port = portWith({ account_status: signedOut, account_sign_in: failed("network") });
  await port.refreshStatus();
  await port.signIn();
  assert.match(g3(), /You need a connection for the first sign-in Connect to the internet/);
});

test("every other cause has its own plain line, also on the check-your-account screen", async () => {
  const seen = new Set<string>();
  for (const reason of ["network", "service", "browser", "storage", undefined]) {
    const port = portWith({ account_status: () => native("service_unavailable", "verify_required", reason) });
    await port.refreshStatus();
    assert.equal(screen(port), "G5");
    const body = gate.gateCopy("en", "g5.body", { v: 30 });
    assert.doesNotMatch(`${gate.gateCopy("en", "g5.title")} ${body}`, /^Connect|Connect once/);
    assert.match(body, /Your data on this PC is all still here/);
    seen.add(body);
    for (const locale of ["th", "en"] as const) {
      const all = ["g3.title", "g3.body", "g5.title", "g5.body"].map((key) => gate.gateCopy(locale, key as "g3.title", { v: 30 })).join(" ");
      assert.doesNotMatch(all, /DNS|TLS|HTTP|proxy|server|token|\{|undefined/i);
    }
  }
  assert.equal(seen.size, 5);
});

test("an unknown reason from the native side is never shown as text", async () => {
  const port = portWith({ account_status: () => native("service_unavailable", "verify_required", "winhttp-12007") });
  await port.refreshStatus();
  assert.equal(port.getState().failure, "other");
});

test("the reason of a failed sign-in outlives the poll and goes when the player retries", async () => {
  const port = portWith({ account_status: signedOut, account_sign_in: failed("browser") });
  await port.refreshStatus();
  await port.signIn();
  await port.refreshStatus();
  assert.equal(screen(port), "G3", "the 15 second poll must not wipe the message");
  assert.match(g3(), /browser/);
  await port.retryConnection();
  assert.equal(screen(port), "G1");
  assert.match(g3(), /You need a connection/);
});

test("a retry by the player and a returned network skip the native waiting time, a poll does not", async () => {
  const port = portWith({ account_status: failed("network") });
  await port.refreshStatus();
  await port.retryConnection();
  online = false;
  await port.refreshStatus();
  online = true;
  await port.refreshStatus();
  await port.refreshStatus();
  assert.deepEqual(calls.map((call) => call.args?.retry === true), [false, true, false, true, false]);
});

test("a success clears the reason", async () => {
  let answer: () => unknown = failed("service");
  const port = portWith({ account_status: () => answer() });
  await port.refreshStatus();
  assert.equal(port.getState().failure, "service");
  answer = () => native("signed_in", "open");
  await port.refreshStatus();
  assert.equal(port.getState().failure, undefined);
  assert.match(g3(), /You need a connection/);
});
