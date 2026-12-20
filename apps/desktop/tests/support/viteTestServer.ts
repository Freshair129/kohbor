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
import { createServer, type InlineConfig, type ViteDevServer } from "vite";

export const desktopRoot = new URL("../..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");

export async function createTestViteServer(overrides: InlineConfig = {}): Promise<ViteDevServer> {
  const cacheDir = mkdtempSync(join(tmpdir(), "kohbor-vite-test-"));
  try {
    const server = await createServer({
      root: desktopRoot,
      appType: "custom",
      logLevel: "silent",
      cacheDir,
      optimizeDeps: { noDiscovery: true, include: [] },
      server: { middlewareMode: true, hmr: false, watch: null },
      ...overrides,
    });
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
