import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { createRoot } from "react-dom/client";
import type { ViteDevServer } from "vite";
import { createTestViteServer } from "./support/viteTestServer.ts";

// Synthetic check (source evidence): runs the real hook with effects, outside SSR.
let server: ViteDevServer;
let useSightingMark: (state: unknown, live: boolean) => unknown;

before(async () => {
  server = await createTestViteServer();
  ({ useSightingMark } = (await server.ssrLoadModule("/src/live/useSightingMark.ts")) as any);
  // Just enough DOM for createRoot to commit a component that renders nothing.
  const listen = { addEventListener() {}, removeEventListener() {} };
  (globalThis as any).window = { ...listen, setTimeout, clearTimeout, HTMLIFrameElement: class {} };
});
after(async () => {
  await server?.close();
});

test("a new risk object with the same count does not loop the hook (capture not live)", async () => {
  const doc: any = { nodeType: 9, addEventListener() {}, removeEventListener() {} };
  const container: any = { nodeType: 1, nodeName: "DIV", tagName: "DIV", namespaceURI: "http://www.w3.org/1999/xhtml", ownerDocument: doc, addEventListener() {}, removeEventListener() {} };
  const limit = 200;
  let renders = 0;
  function Probe() {
    renders += 1;
    if (renders > limit) return null;
    // captureGatedRiskView builds a new object on every render while capture is not live.
    useSightingMark({ visible: null }, false);
    return null;
  }
  const root = createRoot(container);
  root.render(React.createElement(Probe));
  await new Promise((resolve) => setTimeout(resolve, 500));
  root.unmount();
  assert.ok(renders > 0, "the probe rendered");
  assert.ok(renders < 10, `hook re-rendered ${renders} times`);
});
