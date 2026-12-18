import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import { readFileSync } from "node:fs";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer, type ViteDevServer } from "vite";
import { buildProfileActivity, buildProfileHeroes, buildProfileRecords } from "../src/analytics/profileViewsModel.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { AXE, LION, P_D, P_E, ZONE, digestFor, prow } from "./fixtures/profileViewsFixture.mjs";

// Synthetic render checks (source evidence for AC-UI-041 to AC-UI-044). They load the real components through Vite SSR; they are not a native or owner observation.
let server: ViteDevServer;
let views: any;
let list: any;
let section: any;
const el = React.createElement;
const html = (node: React.ReactNode) => renderToStaticMarkup(node as never);

before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent", optimizeDeps: { noDiscovery: true } });
  views = await server.ssrLoadModule("/src/analytics/ProfileViews.tsx");
  list = await server.ssrLoadModule("/src/analytics/MatchLibraryList.tsx");
  section = await server.ssrLoadModule("/src/analytics/ProfileSection.tsx");
});
after(async () => { await server?.close(); });

const digestsOf = (rows: any[], values: (row: any, i: number) => any = () => ({})) => Object.fromEntries(rows.map((row, i) => [row.matchId, digestFor(row, values(row, i))]));
const byId = (rows: any[]) => new Map(rows.map(row => [row.matchId, row]));
const noop = () => {};

test("Heroes: a table with the number of matches behind every mean, an unknown win rate as a dash, and no chart, grade or rank", () => {
  const rows = [prow("a1", { result: "win" }), prow("a2", { result: null }), prow("l1", { hero: LION, result: null })];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows, (_r, i) => (i === 1 ? { lh: null } : {})) });
  const out = html(el(views.ProfileHeroesView, { locale: "en", model, rowsById: byId(rows), openHero: null, onOpenHero: noop, onOpenMatch: noop }));
  assert.match(out, /data-module="profile-heroes" data-state="ready"/);
  assert.match(out, /2 matches/);
  assert.match(out, /1 match</);
  assert.match(out, /n=2\/2/);
  assert.match(out, /n=1\/2/);
  assert.match(out, /1 unknown/);
  assert.match(out, /1 of 1 known/);
  assert.match(out, /Lion[\s\S]*?—/);
  assert.equal(out.includes("<svg"), false);
  assert.equal(/grade|rank|probability/i.test(out), false);
  assert.match(out, /Source: replay file/);
});

test("Heroes: an open hero lists its matches with date, result and a button that opens the match", () => {
  const rows = [prow("a1", { date: "2026-12-01T10:00:00Z", result: "win" }), prow("a2", { date: "2026-12-02T10:00:00Z", result: "loss" })];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows) });
  const out = html(el(views.ProfileHeroesView, { locale: "en", model, rowsById: byId(rows), openHero: AXE, onOpenHero: noop, onOpenMatch: noop }));
  assert.match(out, /class="a01-hero-matches"/);
  assert.equal((out.match(/Open match/g) ?? []).length, 2);
  assert.match(out, /Loss[\s\S]*Win/);
});

test("Heroes and Records: mixed patches say so by name and show no table", () => {
  const rows = [prow("e", { patch: P_E }), prow("d", { patch: P_D })];
  for (const [component, model] of [["ProfileHeroesView", buildProfileHeroes({ rows, digests: digestsOf(rows) })], ["ProfileRecordsView", buildProfileRecords({ rows, digests: digestsOf(rows) })]] as const) {
    const out = html(el(views[component], { locale: "en", model, rowsById: byId(rows), openHero: null, onOpenHero: noop, onOpenMatch: noop }));
    assert.match(out, /data-state="mixed_patch"/);
    assert.match(out, /7\.37d/);
    assert.match(out, /7\.37e/);
    assert.equal(out.includes("<table"), false);
  }
});

test("Heroes: while digests are being read the view says how many were read and shows no figure", () => {
  const rows = [prow("a"), prow("b")];
  const out = html(el(views.ProfileHeroesView, { locale: "en", model: buildProfileHeroes({ rows, digests: { a: digestFor(rows[0]) } }), rowsById: byId(rows), openHero: null, onOpenHero: noop, onOpenMatch: noop }));
  assert.match(out, /data-state="loading"/);
  assert.match(out, /1 of 2 matches read/);
  assert.equal(out.includes("<table"), false);
});

test("Records: best and worst with hero, date, the number compared, a tie note, an open-match button and a lower-is-better note for deaths", () => {
  const rows = [prow("old", { date: "2026-12-01T10:00:00Z" }), prow("new", { date: "2026-12-05T10:00:00Z" }), prow("low", { date: "2026-12-04T10:00:00Z", hero: LION })];
  const values: Record<string, any> = { old: { k: 10 }, new: { k: 10 }, low: { k: 2, hd: null } };
  const model = buildProfileRecords({ rows, digests: digestsOf(rows, row => values[row.matchId]) });
  const out = html(el(views.ProfileRecordsView, { locale: "en", model, onOpenMatch: noop }));
  assert.match(out, /data-module="profile-records" data-state="ready"/);
  assert.match(out, /2 matches tie; the newest is shown/);
  assert.match(out, /lower is better/);
  assert.match(out, /Lion/);
  assert.match(out, /1 unknown/);
  assert.ok((out.match(/Open match/g) ?? []).length >= 6);
  assert.equal(/<svg|grade|rank/i.test(out), false);
});

test("Records: with no digest it says so and shows no record", () => {
  const model = buildProfileRecords({ rows: [prow("p", { state: "parsing" })], digests: {} });
  const out = html(el(views.ProfileRecordsView, { locale: "en", model, onOpenMatch: noop }));
  assert.match(out, /data-state="no_digest"/);
  assert.equal(out.includes("<table"), false);
  assert.match(out, /1 matches left out/);
});

test("Activity: cells carry the count as a number as well as a shade, the legend and zone are printed, and a match without a date is counted apart", () => {
  const rows = [prow("a", { date: "2026-12-02T05:00:00Z" }), prow("b", { date: "2026-12-02T06:00:00Z" }), prow("c", { date: "2026-12-09T05:00:00Z" }), prow("u", { date: null })];
  const model = buildProfileActivity({ rows, offsetMinutes: ZONE });
  const out = html(el(views.ProfileActivityView, { locale: "en", model, rowsById: byId(rows), zone: "Asia/Bangkok", onOpenMatch: noop }));
  assert.match(out, /data-module="profile-activity" data-state="ready"/);
  assert.match(out, /3 matches · 2 days played · 1 without a date/);
  assert.match(out, /This PC&#x27;s time zone: Asia\/Bangkok/);
  assert.match(out, /data-level="4" data-count="2"[^>]*aria-label="2026-12-02: 2 matches"[^>]*>2</);
  assert.match(out, /data-level="2" data-count="1"[^>]*aria-label="2026-12-09: 1 match"[^>]*>1</);
  assert.match(out, /class="a01-legend"/);
  assert.match(out, /number in a cell = matches that day/);
  assert.match(out, /Show table/);
  assert.equal((out.match(/class="a01-activity-weekday"/g) ?? []).length, 7);
});

test("Activity: no match shows the empty state and no grid", () => {
  const model = buildProfileActivity({ rows: [], offsetMinutes: ZONE });
  const out = html(el(views.ProfileActivityView, { locale: "en", model, rowsById: new Map(), zone: "UTC", onOpenMatch: noop }));
  assert.match(out, /data-state="empty"/);
  assert.match(out, /No match in this scope yet/);
  assert.equal(out.includes("a01-activity-grid"), false);
});

test("Matches: the shared list shows a dash with the reason as its tooltip for an unknown hero, result and duration, and one row per match", () => {
  const entry = { match_key: null, match_id: "m1", source: "manual_pick", engine_version: null, parse_time_unix_ms: null, status: { state: "ready" }, bundle_bytes: 0, storage_bytes: 0, created_at_unix_ms: 0, match_date_utc: "2026-12-01T10:00:00Z", own_hero: null, duration_s: null, patch: "7.37e", bundle_hash: null };
  const groups = [{ dateKey: "2026-12-01", label: "1 ธ.ค.", entries: [entry] }];
  const reasons = { m1: { hero: "own hero unknown", result: "result unknown", duration: "duration unknown" } };
  const out = html(el(list.MatchLibraryList, { locale: "th", groups, count: 1, selectedId: null, reasons,
    filters: { dateFilter: "all", resultFilter: "all", specificDay: "", onDateFilter: noop, onResultFilter: noop, onSpecificDay: noop },
    actions: { onOpen: noop, onParse: noop, onReparse: noop, onPin: noop, onRemove: noop } }));
  assert.equal((out.match(/class="analytics-match-row"/g) ?? []).length, 1);
  assert.match(out, /title="own hero unknown"/);
  assert.match(out, /title="result unknown"/);
  assert.match(out, /title="duration unknown"/);
  assert.match(out, /Open|เปิด/);
});

test("the Profile bar opens Matches, Heroes, Maps, Records and Activity, keeps Maps mounted and leaves Overview, Trends and Breakdown disabled", () => {
  const out = html(el(section.ProfileSection, { locale: "en", entries: [], loadDigest: async () => null, mapsPanel: el("div", { id: "maps-panel" }, "maps"),
    actions: { onParse: noop, onReparse: noop, onPin: noop, onRemove: noop, onPick: noop }, onOpenMatch: noop }));
  for (const name of ["Matches", "Heroes", "Maps", "Records", "Activity"]) assert.match(out, new RegExp(`aria-disabled="false"[^>]*aria-label="${name}"|aria-label="${name}"[^>]*aria-disabled="false"|aria-disabled="false"[^>]*>${name}<`));
  for (const name of ["Overview", "Trends", "Breakdown"]) assert.match(out, new RegExp(`aria-label="${name} — not open yet`));
  assert.match(out, /id="maps-panel"/);
  assert.match(out, /class="a01-profile-maps"/);
});

test("the Profile views read only local library rows and digests: no network call, no other player's data, and the page opens a match by the same route as the map", () => {
  for (const file of ["ProfileViews.tsx", "ProfileSection.tsx", "profileViewsModel.mjs", "profileRows.ts", "MatchLibraryList.tsx"]) {
    const source = readFileSync(new URL(`../src/analytics/${file}`, import.meta.url), "utf8");
    assert.equal(/\bfetch\(|XMLHttpRequest|WebSocket|https?:\/\//.test(source), false, `${file} must not reach the network`);
  }
  const page = readFileSync(new URL("../src/analytics/AnalyticsPage.tsx", import.meta.url), "utf8");
  assert.match(page, /<ProfileSection /);
  assert.match(page, /loadDigest=\{loadProfileDigest\}/);
  assert.match(page, /openMatchFromProfile\(matchId, "maps"\)/);
  assert.match(page, /setReturnToProfile\(view\)/);
});
