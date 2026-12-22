import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ViteDevServer } from "vite";
import { createTestViteServer } from "./support/viteTestServer.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { canGrant, healthState, parseHealthView, sentLogRows } from "../src/measure/healthModel.mjs";

// Synthetic checks (source evidence) of the P-HEALTH Settings section (MEASURE-001, MEASURE-003). They load the real
// component through Vite SSR; they are not a native or owner observation, and TP-20 stays NOT_RUN.
let server: ViteDevServer;
let panel: any;
const el = React.createElement;

before(async () => {
  server = await createTestViteServer();
  panel = await server.ssrLoadModule("/src/settings/HealthMeasureSetting.tsx");
});
after(async () => { await server?.close(); });

const copy = {
  title: "ช่วยหาจุดที่แอปพังหรือช้า", draftNotice: "ข้อความนี้เอเจนต์ร่างไว้ ยังไม่ผ่านผู้ตรวจภาษาไทย", why: "เหตุผล",
  fields: "ส่งเฉพาะ: installation_id", never: "ไม่ส่ง: ภาพหน้าจอ", stored: "เก็บใน Supabase", recipient: "ผู้รับ: Supabase ของ Kohbor",
  retention: "เก็บไม่เกิน 12 เดือน", when: "ไม่ส่งระหว่างแมตช์", revoke: "ปิดได้ทุกเมื่อ", declining: "ปฏิเสธได้",
  sentLogLink: "ดูตัวอย่างข้อมูลที่ส่ง", providerIp: "ผู้ให้บริการโฮสต์มองเห็น IP ประมาณ 1 วัน",
};
const raw = (over: Record<string, unknown> = {}) => ({
  switchVisible: true, on: false, deletePending: false, deleteFailed: false, queued: 0, consentVersion: 1,
  recipientHost: "wmmvawvfnwdfzxvumlfc.supabase.co",
  retention: { plan: "free", platformLogDays: 1, checkedOn: "2026-12-21", dashboardInspected: false },
  copy, sentLog: [], ...over,
});
const view = (over: Record<string, unknown> = {}) => parseHealthView(raw(over));

test("the host view is read strictly; anything else is null and the section stays hidden", () => {
  assert.equal(parseHealthView(null), null);
  assert.equal(parseHealthView([]), null);
  assert.equal(parseHealthView({}), null);
  assert.equal(view({ queued: -1 }), null);
  assert.equal(view({ on: "yes" }), null);
  assert.equal(view({ sentLog: [{ time: "x", kind: "event" }] }), null);
  assert.equal(view({ copy: { ...copy, providerIp: "" } }), null);
  // a visible switch without the retention record or the consent text is refused
  assert.equal(view({ retention: null }), null);
  assert.equal(view({ copy: null }), null);
  // a switch that is hidden cannot be on
  assert.equal(view({ switchVisible: false, on: true, retention: null, copy: null }), null);
  assert.ok(view());
});

test("hidden without a retention record: no switch, no grant", () => {
  const hidden = view({ switchVisible: false, retention: null, copy: null });
  assert.equal(healthState(hidden), "hidden");
  assert.equal(canGrant(hidden), false);
  assert.equal(healthState(null), "hidden");
  assert.equal(canGrant(null), false);
});

test("states: off by default, on, and delete pending blocks a new grant", () => {
  assert.equal(healthState(view()), "off");
  assert.equal(canGrant(view()), true);
  assert.equal(healthState(view({ on: true })), "on");
  assert.equal(canGrant(view({ on: true })), false);
  assert.equal(healthState(view({ deletePending: true })), "delete_pending");
  assert.equal(canGrant(view({ deletePending: true })), false);
});

test("the sent-log preview lists the newest first, as sent", () => {
  const log = [1, 2, 3].map((n) => ({ time: `t${n}`, kind: "event", body: `{"n":${n}}` }));
  const rows = sentLogRows(view({ sentLog: log }), 2);
  assert.deepEqual(rows.map((r: any) => r.time), ["t3", "t2"]);
  assert.deepEqual(sentLogRows(null), []);
});

const noop = () => undefined;
const render = (v: unknown, extra: Record<string, unknown> = {}) =>
  renderToStaticMarkup(el(panel.HealthMeasurePanel, {
    view: v, locale: "th", busy: false, failed: false, showLog: false, onGrant: noop, onRevoke: noop, onToggleLog: noop, ...extra,
  }));

test("the panel shows the draft notice, recipient, exact fields and the provider-IP sentence, and offers only the grant when off", () => {
  const html = render(view());
  for (const piece of [copy.draftNotice, copy.fields, copy.never, copy.providerIp, copy.recipient, "wmmvawvfnwdfzxvumlfc.supabase.co", "2026-12-21", "free"]) {
    assert.ok(html.includes(piece), `missing: ${piece}`);
  }
  assert.ok(html.includes("เปิดการวัดนี้"));
  assert.ok(!html.includes("ลบข้อมูลที่ส่งไปแล้ว"), "no revoke while off");
  assert.ok(!html.includes("checked"), "no checkbox is pre-ticked");
});

test("when on, revoke-keep and revoke-delete are each one button and the grant is gone", () => {
  const html = render(view({ on: true, queued: 3 }));
  assert.ok(html.includes("ปิด และเก็บข้อมูลที่ส่งไปแล้ว"));
  assert.ok(html.includes("ปิด และลบข้อมูลที่ส่งไปแล้ว"));
  assert.ok(!html.includes("เปิดการวัดนี้"));
  assert.ok(html.includes("3"));
});

test("a failed delete is shown and the grant stays blocked while it is pending", () => {
  const html = render(view({ deletePending: true, deleteFailed: true }));
  assert.ok(html.includes('role="alert"'));
  assert.ok(html.includes("ยังไม่ถือว่าลบแล้ว"));
  assert.ok(!html.includes("เปิดการวัดนี้"));
});

test("hidden view renders nothing, and the sent-log preview shows the bytes as sent", () => {
  assert.equal(render(view({ switchVisible: false, retention: null, copy: null })), "");
  const body = '{"event":"crash","installation_id":"abc"}';
  const html = render(view({ sentLog: [{ time: "2026-12-22T10:00Z", kind: "event", body }] }), { showLog: true });
  assert.ok(html.includes(body.replace(/"/g, "&quot;")), "the body is shown exactly as sent");
});

test("english shows the Thai-only notice; the consent text stays the host's", () => {
  const html = render(view(), { locale: "en" });
  assert.ok(html.includes("Thai only"));
  assert.ok(html.includes(copy.providerIp));
});

test("the section is wired into Settings, has no pre-ticked state and sends no URL or payload from the renderer", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /<HealthMeasureSetting locale=\{displayLocale\} \/>/);
  const client = readFileSync(new URL("../src/measure/healthClient.ts", import.meta.url), "utf8");
  assert.doesNotMatch(client, /https?:\/\//, "the renderer never names a host");
  assert.match(client, /measure_health_grant/);
  assert.match(client, /measure_health_revoke/);
  const component = readFileSync(new URL("../src/settings/HealthMeasureSetting.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(component, /defaultChecked|checked=\{true\}/);
});
