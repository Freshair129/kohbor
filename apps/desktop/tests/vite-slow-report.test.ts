import assert from "node:assert/strict";
import test from "node:test";
import { watchSlowStep } from "./support/slowStepReport.ts";
import { createTestViteServer } from "./support/viteTestServer.ts";

// The full gate sometimes stalls the first Vite loads for minutes and the only trace is the module
// runner's 60 s timeout. These lines are the evidence for that case. See tests/support/slowStepReport.ts.
const wait = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

test("a step faster than the threshold reports nothing", async () => {
  const lines: string[] = [];
  const value = await watchSlowStep("fast", async () => 7, { thresholdMs: 1000, report: line => lines.push(line) });
  assert.equal(value, 7);
  assert.deepEqual(lines, []);
});

test("a slow step reports while it is still running and again when it ends, with machine state", async () => {
  const lines: string[] = [];
  await watchSlowStep("slow", async () => { await wait(120); }, { thresholdMs: 30, report: line => lines.push(line), detail: () => ({ pending: ["/src/a.ts"] }) });
  assert.equal(lines.length, 2);
  const [running, done] = lines.map(line => JSON.parse(line.slice(line.indexOf("{"))));
  assert.equal(running.step, "slow");
  assert.equal(running.state, "running");
  assert.equal(done.state, "done");
  assert.ok(done.ms >= 100);
  for (const field of ["cpuMs", "maxEventLoopDelayMs", "freeMemMb"]) assert.equal(typeof done[field], "number", field);
  assert.deepEqual(running.pending, ["/src/a.ts"]);
});

test("a slow step that fails is reported as failed and the error is not changed", async () => {
  const lines: string[] = [];
  const error = new Error("boom");
  await assert.rejects(watchSlowStep("bad", async () => { await wait(60); throw error; }, { thresholdMs: 20, report: line => lines.push(line) }), thrown => thrown === error);
  assert.match(lines.at(-1) ?? "", /"state":"failed"/);
});

test("the shared Vite server reports slow loads with the module fetches behind them", async () => {
  const lines: string[] = [];
  const server = await createTestViteServer({}, { thresholdMs: 0, report: line => lines.push(line) });
  try {
    await server.ssrLoadModule("/src/copy.ts");
  } finally {
    await server.close();
  }
  const reports = lines.map(line => JSON.parse(line.slice(line.indexOf("{"))));
  assert.ok(reports.some(report => report.step === "createServer" && report.state === "done"));
  const load = reports.find(report => report.step === "ssrLoadModule /src/copy.ts" && report.state === "done");
  assert.ok(load, "the load is reported");
  assert.ok(load.fetches >= 1);
  assert.ok(Array.isArray(load.slowest) && Array.isArray(load.pending));
});
