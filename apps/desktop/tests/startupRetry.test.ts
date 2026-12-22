import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { retryAtStartup, STARTUP_RETRY_DELAYS_MS } from "../src/startupRetry.ts";

// Synthetic: no native process, no timers. The real cause of a failed first call (a host that is
// still preparing packs) is not reproduced here.

function failing(times: number) {
  let calls = 0;
  return {
    call: async () => {
      calls += 1;
      if (calls <= times) throw new Error(`attempt ${calls}`);
      return "ok";
    },
    calls: () => calls,
  };
}

function recordedWait() {
  const waited: number[] = [];
  return { waited, wait: async (ms: number) => void waited.push(ms) };
}

test("a success on the first call does not wait", async () => {
  const source = failing(0);
  const { waited, wait } = recordedWait();
  assert.equal(await retryAtStartup(source.call, { wait }), "ok");
  assert.equal(source.calls(), 1);
  assert.deepEqual(waited, []);
});

test("a call that fails while the host starts is made again", async () => {
  const source = failing(2);
  const { waited, wait } = recordedWait();
  assert.equal(await retryAtStartup(source.call, { wait }), "ok");
  assert.equal(source.calls(), 3);
  assert.deepEqual(waited, STARTUP_RETRY_DELAYS_MS.slice(0, 2));
});

test("retries are bounded and the last failure is reported", async () => {
  const source = failing(100);
  const { wait } = recordedWait();
  await assert.rejects(retryAtStartup(source.call, { wait }), {
    message: `attempt ${STARTUP_RETRY_DELAYS_MS.length + 1}`,
  });
  assert.equal(source.calls(), STARTUP_RETRY_DELAYS_MS.length + 1);
});

test("a cancelled caller stops retrying", async () => {
  const source = failing(100);
  let cancelled = false;
  await assert.rejects(
    retryAtStartup(source.call, {
      wait: async () => {
        cancelled = true;
      },
      cancelled: () => cancelled,
    }),
    { message: "attempt 1" },
  );
  assert.equal(source.calls(), 1);
});

test("the pack list and the pending media probe both use the startup retry", () => {
  const read = (name: string) => readFileSync(new URL(`../src/${name}`, import.meta.url), "utf8");
  assert.match(read("useMediaListing.ts"), /retryAtStartup\(/);
  assert.match(read("MediaProbeContext.tsx"), /retryAtStartup\(mediaProbePending/);
});
