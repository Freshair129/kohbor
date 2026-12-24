import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import test from "node:test";
import { SUPPORT_COPY } from "../src/support/copy.ts";
import {
  canPreview,
  charCount,
  emptyDraft,
  findSensitive,
  SUPPORT_AREAS,
  SUPPORT_TYPES,
} from "../src/support/supportModel.ts";

// Source and synthetic checks only: no native window, clipboard or network capture is exercised here.
const source = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const fields = JSON.parse(source("../../../docs/data/support-ticket-fields.json"));

test("types, areas and limits come from the one closed field list", () => {
  assert.deepEqual([...SUPPORT_TYPES], fields.types);
  assert.deepEqual([...SUPPORT_AREAS], fields.areas);
  for (const locale of ["th", "en"] as const) {
    assert.deepEqual(Object.keys(SUPPORT_COPY[locale].types), fields.types);
    assert.deepEqual(Object.keys(SUPPORT_COPY[locale].areas), fields.areas);
    assert.deepEqual(Object.keys(SUPPORT_COPY[locale].bodyHints), fields.types);
  }
});

test("a new draft never has diagnostics ticked and no reference yet", () => {
  assert.equal(emptyDraft().includeDiagnostics, false);
  assert.equal(emptyDraft().reportRef, null);
});

test("length limits count characters, after trimming", () => {
  const draft = { ...emptyDraft(), title: "abc", body: "1234567890" };
  assert.equal(canPreview(draft), true);
  assert.equal(canPreview({ ...draft, title: "  ab  " }), false);
  assert.equal(canPreview({ ...draft, title: "a".repeat(121) }), false);
  assert.equal(canPreview({ ...draft, body: "123456789" }), false);
  assert.equal(canPreview({ ...draft, body: "ก".repeat(4000) }), true);
  assert.equal(canPreview({ ...draft, body: "ก".repeat(4001) }), false);
  assert.equal(charCount("😀ก"), 2);
});

test("things that look private are pointed at by field and line", () => {
  const found = findSensitive("mail me a@b.example", [
    "steam 76561198000000001",
    "path C:\\Users\\somchai\\AppData",
    "token eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl",
    "key sk-abcdefghijklmnopqrstuvwxyz012345",
  ].join("\n"));
  assert.deepEqual(found.map(({ kind, field, line }) => [kind, field, line]), [
    ["email", "title", 1],
    ["steam_id", "body", 1],
    ["user_path", "body", 2],
    ["token", "body", 3],
    ["token", "body", 4],
  ]);
  assert.deepEqual(findSensitive("ไม่มีเสียงเตือน", "match 8012345678 ค้างตอน draft แล้ว overlay หาย"), []);
});

test("Thai and English copy have the same keys and keep the Dota terms in English", () => {
  const shape = (value: unknown): unknown => typeof value === "object" && value !== null
    ? Object.fromEntries(Object.entries(value).map(([key, entry]) => [key, shape(entry)])) : typeof value;
  assert.deepEqual(shape(SUPPORT_COPY.th), shape(SUPPORT_COPY.en));
  assert.match(SUPPORT_COPY.th.diagnosticsHelp, /GSI/);
  assert.match(SUPPORT_COPY.th.areas.display, /Live.*overlay/);
});

test("the feature has one way out: the host's support-ticket function", () => {
  const web = readdirSync(new URL("../src/support/", import.meta.url)).map((name) => source(`../src/support/${name}`));
  const host = readdirSync(new URL("../src-tauri/src/support/", import.meta.url)).map((name) => source(`../src-tauri/src/support/${name}`));
  // CORE-003: the call itself lives in the account-side module.
  host.push(source("../src-tauri/src/account_support.rs"));
  for (const text of web) {
    assert.doesNotMatch(text, /\bfetch\s*\(|XMLHttpRequest|WebSocket|sendBeacon|https?:\/\/|<a\s|window\.open/);
    assert.doesNotMatch(text, /access_?token|refresh_?token|Authorization|dangerouslySetInnerHTML/i);
  }
  for (const text of host) {
    assert.doesNotMatch(text, /WinHttp|TcpStream|UdpSocket|https?:\/\/|tiny_http|ShellExecute|std::process::Command|installation_id/);
  }
  assert.equal(host.join("").match(/\.function\("support-ticket"/g)?.length, 1);
  // The stage A builders store nothing and know nothing about sending.
  for (const name of ["report.rs", "diagnostics.rs"]) {
    assert.doesNotMatch(source(`../src-tauri/src/support/${name}`), /std::fs|SupabaseAuth/);
  }
});

test("the page is reachable from the rail and from the sign-in gate", () => {
  const page = source("../src/support/SupportPage.tsx");
  const app = source("../src/App.tsx");
  assert.match(source("../src/shell/state.ts"), /id: "support", group: "secondary"/);
  assert.match(app, /activePage === "support" && <SupportPage/);
  assert.match(app, /renderSupport=\{/);
  assert.match(source("../src/account/GateScreen.tsx"), /className="gate-report"/);
  assert.match(source("../src/account/GateHost.tsx"), /renderSupport/);
  assert.match(page, /invoke<SupportReport \| null>\("support_report_build"/);
  assert.match(page, /const copyReport = async \(value = report\?\.text\) =>/);
  assert.match(page, /writeText\(value\)/);
  assert.match(page, /readOnly value=\{report\.text\}/);
});
