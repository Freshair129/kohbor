// One way to start a Vite server inside a node:test file (SSR render tests).
//
// Why a helper: `node --test` runs every test file in its own process, and several gates or runs can be
// active on one machine at once. A Vite server started with its defaults shares two machine-wide resources
// across those processes, and the collisions make a run hang instead of fail:
//   - the dependency cache folder node_modules/.vite (an empty "optimisation" still renames deps_temp_* to
//     deps, which fails with EPERM / ENOENT when another process does the same), and
//   - the HMR websocket port 24678 (Port 24678 is already in use).
// So each server gets its own cache folder, no HMR socket, no file watcher and no dependency discovery.
// The test script also caps node --test at 3 files at once: with every file loading the 2,290 bundled icons
// at the same time, a loaded machine passes the 60 s Vite module-runner limit. tests/vite-test-servers.test.ts
// keeps every test file on this helper and the cap in place.
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { performance } from "node:perf_hooks";
import { createServer, type InlineConfig, type Plugin, type ViteDevServer } from "vite";
import { watchSlowStep, type SlowStepOptions } from "./slowStepReport.ts";

export const desktopRoot = new URL("../..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");

// Vite skips null values when it merges inline options with a config file, so `watch: null` has to be set after
// that merge. Otherwise each server opens about 3,000 file watches, one blocking call each: under a second when
// the files are in the disk cache, longer than the 60 s limit when they are not (after the Rust tests of a gate).
const watcherOff: Plugin = {
  name: "kohbor-test-watcher-off",
  enforce: "post",
  config(config) {
    config.server = { ...config.server, watch: null };
  },
};

// Records the SSR module fetches, so a slow load can say which modules it was waiting for.
function trackFetches(server: ViteDevServer): () => Record<string, unknown> {
  const environment = server.environments.ssr;
  const fetchModule = environment.fetchModule.bind(environment);
  const pending = new Map<number, [string, number]>();
  let slowest: [number, string][] = [];
  let fetches = 0;
  environment.fetchModule = async (...args: Parameters<typeof fetchModule>) => {
    const key = ++fetches;
    const started = performance.now();
    pending.set(key, [args[0], started]);
    try {
      return await fetchModule(...args);
    } finally {
      pending.delete(key);
      slowest = [...slowest, [Math.round(performance.now() - started), args[0]] as [number, string]].sort((a, b) => b[0] - a[0]).slice(0, 5);
    }
  };
  return () => ({
    fetches,
    pendingCount: pending.size,
    pending: [...pending.values()].slice(0, 5).map(([id, started]) => [Math.round(performance.now() - started), id]),
    slowest,
  });
}

export async function createTestViteServer(overrides: InlineConfig = {}, slow: SlowStepOptions = {}): Promise<ViteDevServer> {
  const cacheDir = mkdtempSync(join(tmpdir(), "kohbor-vite-test-"));
  try {
    const server = await watchSlowStep("createServer", () => createServer({
      root: desktopRoot,
      appType: "custom",
      logLevel: "silent",
      cacheDir,
      optimizeDeps: { noDiscovery: true, include: [] },
      server: { middlewareMode: true, hmr: false },
      ...overrides,
      plugins: [watcherOff, ...(overrides.plugins ?? [])],
    }), slow);
    const detail = trackFetches(server);
    const load = server.ssrLoadModule.bind(server);
    server.ssrLoadModule = (url, options) => watchSlowStep(`ssrLoadModule ${url}`, () => load(url, options), { ...slow, detail });
    const close = server.close.bind(server);
    server.close = async () => {
      try {
        await close();
      } finally {
        rmSync(cacheDir, { recursive: true, force: true });
      }
    };
    return server;
  } catch (error) {
    rmSync(cacheDir, { recursive: true, force: true });
    throw error;
  }
}
