import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ViteDevServer } from "vite";
import { createTestViteServer } from "./support/viteTestServer.ts";

// Synthetic render checks of the device list. Not a native or owner observation.
let server: ViteDevServer;
let card: any;

before(async () => {
  server = await createTestViteServer();
  card = await server.ssrLoadModule("/src/account/DevicesCard.tsx");
});
after(async () => { await server?.close(); });

const render = (view: unknown) => renderToStaticMarkup(React.createElement(card.DevicesList, {
  view, locale: "th", busy: false, failed: false, onShare: () => {}, onRefresh: () => {},
}));

test("an unreadable list is unknown, not empty, and the switch starts off", () => {
  const html = render({ share: false, devices: null });
  assert.match(html, /ยังอ่านรายการอุปกรณ์ไม่ได้/);
  assert.doesNotMatch(html, /ไม่พบอุปกรณ์/);
  assert.doesNotMatch(html, /checked=""/);
});

test("the card names what is sent and shows each device", () => {
  const row = { isCurrent: true, label: "Windows PC", platform: "windows", appVersion: "0.4.0", signedInAt: null,
    lastSeen: null, online: true, ip: "203.0.113.7", country: "TH" };
  const html = render({ share: true, devices: [row, { ...row, isCurrent: false, label: null, online: false, ip: null, country: null }] });
  for (const text of ["เครื่องนี้", "ออนไลน์", "203.0.113.7", "อุปกรณ์อื่น", "IP", "90 วัน", "Supabase"]) assert.ok(html.includes(text), text);
});
