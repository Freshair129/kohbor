import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ViteDevServer } from "vite";
import { createTestViteServer } from "./support/viteTestServer.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { parseHealthView, shouldOfferHealth } from "../src/measure/healthModel.mjs";

// Synthetic checks (source evidence) of the one-time P-HEALTH offer after sign-in (MEASURE-001). Not a native or
// owner observation; TP-20 stays NOT_RUN.
let server: ViteDevServer;
let offer: any;
const el = React.createElement;

before(async () => {
  server = await createTestViteServer();
  offer = await server.ssrLoadModule("/src/measure/HealthOffer.tsx");
});
after(async () => { await server?.close(); });

const copy = {
  title: "ช่วยหาจุดที่แอปพังหรือช้า", draftNotice: "ร่าง", why: "เหตุผล", fields: "ส่งเฉพาะ: installation_id",
  never: "ไม่ส่ง: ภาพหน้าจอ", stored: "เก็บใน Supabase", recipient: "ผู้รับ: Supabase ของ Kohbor",
  retention: "เก็บไม่เกิน 12 เดือน", when: "ไม่ส่งระหว่างแมตช์", revoke: "ปิดได้ทุกเมื่อ", declining: "ปฏิเสธได้",
  sentLogLink: "ดูตัวอย่างข้อมูลที่ส่ง", providerIp: "ผู้ให้บริการโฮสต์มองเห็น IP ประมาณ 1 วัน",
};
const view = (over: Record<string, unknown> = {}) => parseHealthView({
  switchVisible: true, on: false, deletePending: false, deleteFailed: false, queued: 0, consentVersion: 2,
  recipientHost: "wmmvawvfnwdfzxvumlfc.supabase.co",
  retention: { plan: "free", platformLogDays: 1, checkedOn: "2026-12-21", dashboardInspected: false },
  copy, sentLog: [], ...over,
});
const ready = { signedIn: true, blocked: false, offeredVersion: 0 };

test("offered once: signed in, switch visible and off, not blocked, not yet offered for this consent version", () => {
  assert.equal(shouldOfferHealth(view(), ready), true);
  assert.equal(shouldOfferHealth(view(), { ...ready, signedIn: false }), false);
  assert.equal(shouldOfferHealth(view(), { ...ready, blocked: true }), false);
  assert.equal(shouldOfferHealth(view(), { ...ready, offeredVersion: 2 }), false);
  assert.equal(shouldOfferHealth(view(), { ...ready, offeredVersion: 1 }), true, "a raised consent version asks again");
  assert.equal(shouldOfferHealth(view({ on: true }), ready), false);
  assert.equal(shouldOfferHealth(view({ deletePending: true }), ready), false);
  assert.equal(shouldOfferHealth(view({ switchVisible: false, retention: null, copy: null }), ready), false);
  assert.equal(shouldOfferHealth(null, ready), false);
});

test("the stored offer version is read strictly and a broken store never re-offers", () => {
  assert.equal(offer.readOfferedVersion(() => null), 0);
  assert.equal(offer.readOfferedVersion(() => "2"), 2);
  assert.equal(offer.readOfferedVersion(() => "yes"), 0);
  assert.equal(offer.readOfferedVersion(() => { throw new Error("no storage"); }), Number.MAX_SAFE_INTEGER);
});

test("the dialog carries the whole consent text, two equal answers and nothing pre-ticked", () => {
  const html = renderToStaticMarkup(el(offer.HealthOfferDialog, {
    view: view(), locale: "th", busy: false, failed: false, onGrant: () => undefined, onClose: () => undefined,
  }));
  for (const piece of Object.values(copy)) assert.ok(html.includes(piece), `missing: ${piece}`);
  assert.ok(html.includes("wmmvawvfnwdfzxvumlfc.supabase.co"));
  assert.ok(html.includes("เปิดการวัดนี้") && html.includes("ไม่เปิด"));
  assert.ok(!html.includes("checked"));
  assert.ok(!html.includes("gsi-primary"), "neither answer is highlighted");
});

test("the shell mounts the offer behind sign-in, never during a match or beside the GSI first run", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /<HealthOffer\s/);
  assert.match(app, /signedIn=\{account\.state === "online" \|\| account\.state === "offline"\}/);
  assert.match(app, /blocked=\{status === null \|\| hostLost \|\| accountHandoffBlocked !== false \|\| onboarding\.holdsOffers\}/);
});
