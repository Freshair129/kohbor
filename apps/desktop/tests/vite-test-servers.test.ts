import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import test from "node:test";
import { createTestViteServer } from "./support/viteTestServer.ts";

// Guards the fix for the frontend test hang: a Vite server started with its defaults shares the
// node_modules/.vite cache and the HMR port 24678 with every other concurrent run, which makes runs hang.
// See tests/support/viteTestServer.ts.
const testsDir = new URL(".", import.meta.url);
const testFiles = readdirSync(testsDir).filter((name) => /\.test\.(ts|mjs)$/.test(name));

test("no test file starts Vite directly: they all use the shared test server helper", () => {
  assert.ok(testFiles.length > 20);
  const offenders = testFiles.filter((name) => /\bcreateServer\s*\(/.test(readFileSync(new URL(name, testsDir), "utf8")) && name !== "vite-test-servers.test.ts");
  assert.deepEqual(offenders, []);
});

test("the test script caps how many test files run at once (many Vite servers loading the icon set together time out)", () => {
  const scripts = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8")).scripts;
  assert.match(scripts.test, /--test-concurrency=3\b/);
});

test("the helper gives each server its own cache folder, no HMR socket, and removes the folder on close", async () => {
  const [a, b] = await Promise.all([createTestViteServer(), createTestViteServer()]);
  const cacheA = a.config.cacheDir;
  const cacheB = b.config.cacheDir;
  assert.notEqual(cacheA, cacheB);
  assert.equal(a.config.server.hmr, false);
  assert.equal(a.config.optimizeDeps.noDiscovery, true);
  assert.ok(!cacheA.replaceAll("\\", "/").includes("node_modules/.vite"));
  await a.close();
  await b.close();
  assert.equal(existsSync(cacheA), false);
  assert.equal(existsSync(cacheB), false);
});

// Vite skips null values when it merges inline options with vite.config.ts, so `server: { watch: null }` alone
// has no effect: every server then opened about 3,000 file watches, one blocking call each, and passed the
// 60 s module-runner limit when the files were not in the disk cache.
test("the helper really turns the file watcher off, also when a test passes its own plugins", async () => {
  const servers = await Promise.all([createTestViteServer(), createTestViteServer({ plugins: [{ name: "test-plugin" }] })]);
  try {
    for (const server of servers) {
      assert.equal(server.config.server.watch, null);
    }
    assert.ok(servers[1].config.plugins.some((plugin) => plugin.name === "test-plugin"));
  } finally {
    await Promise.all(servers.map((server) => server.close()));
  }
});
