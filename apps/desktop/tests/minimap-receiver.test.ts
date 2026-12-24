import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { createFrameReceiver, MINIMAP_ACK_EVENT } from "../src/live/minimapReceiver.ts";

function harness(receive: (buffer: ArrayBuffer) => void = () => {}) {
  const state = { acks: 0, disposed: false };
  const onFrame = createFrameReceiver({ receive, acknowledge: () => { state.acks += 1; }, isDisposed: () => state.disposed });
  return { state, onFrame };
}

test("every received frame is acknowledged once", () => {
  const { state, onFrame } = harness();
  onFrame(new ArrayBuffer(4));
  onFrame(new ArrayBuffer(4));
  assert.equal(state.acks, 2);
});

test("a frame that fails to paint is still acknowledged", () => {
  const { state, onFrame } = harness(() => { throw new Error("paint"); });
  assert.throws(() => onFrame(new ArrayBuffer(4)));
  assert.equal(state.acks, 1);
});

test("a disposed panel neither receives nor acknowledges", () => {
  let received = 0;
  const { state, onFrame } = harness(() => { received += 1; });
  state.disposed = true;
  onFrame(new ArrayBuffer(4));
  assert.deepEqual([received, state.acks], [0, 0]);
});

test("the renderer and the host use the same acknowledgement event", () => {
  const host = readFileSync(new URL("../src-tauri/src/capture_host.rs", import.meta.url), "utf8");
  assert.ok(host.includes(`const FRAME_ACK_EVENT: &str = "${MINIMAP_ACK_EVENT}";`));
});

test("the minimap panel receives through the acknowledging receiver", () => {
  const hook = readFileSync(new URL("../src/live/useMinimap.ts", import.meta.url), "utf8");
  assert.match(hook, /channel\.onmessage = createFrameReceiver\(\{/);
  assert.match(hook, /emit\(MINIMAP_ACK_EVENT, webview\)/);
});

test("the host applies subscriptions in the order the renderer asked", () => {
  // An async command may run two quick subscribes in reverse order, leaving a disposed channel in place.
  const host = readFileSync(new URL("../src-tauri/src/capture_host.rs", import.meta.url), "utf8");
  assert.match(host, /#\[tauri::command\]\r?\npub\(crate\) fn minimap_subscribe\(/);
});
