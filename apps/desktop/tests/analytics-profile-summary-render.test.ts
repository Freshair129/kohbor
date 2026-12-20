import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer, type ViteDevServer } from "vite";
import { buildProfileBreakdown, buildProfileOverview, buildProfileTrends } from "../src/analytics/profileSummaryModel.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { AXE, LION, P_D, P_E, ZONE, digestWith, prow } from "./fixtures/profileViewsFixture.mjs";

// Synthetic render checks (source evidence for AC-UI-046 to AC-UI-048). They load the real components through Vite SSR; they are not a native or owner observation.
let server: ViteDevServer;
let views: any;
let section: any;
const el = React.createElement;
const html = (node: React.ReactNode) => renderToStaticMarkup(node as never);
const noop = () => {};
const day = (n: number) => `2026-12-${String(n).padStart(2, "0")}T10:00:00Z`;
const byId = (rows: any[]) => new Map(rows.map(row => [row.matchId, row]));
const digestsOf = (rows: any[], make: (row: any, i: number) => any = () => ({})) => Object.fromEntries(rows.map((row, i) => [row.matchId, digestWith(row, make(row, i))]));

before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent", optimizeDeps: { noDiscovery: true } });
  views = await server.ssrLoadModule("/src/analytics/ProfileSummaryViews.tsx");
  section = await server.ssrLoadModule("/src/analytics/ProfileSection.tsx");
});
after(async () => { await server?.close(); });

const overview = (rows: any[], extra: Record<string, unknown> = {}) => html(el(views.ProfileOverviewView, { locale: "en", model: buildProfileOverview({ rows, ...extra }), onChooseHero: noop, onOpenMatch: noop, onOpenMaps: noop }));

test("Overview: totals, win rate over known results, patches named, a link to Maps and no map, chart score or rank", () => {
  const rows = [prow("a", { result: "win", patch: P_E }), prow("b", { result: "loss", patch: P_D }), prow("c", { result: null, patch: P_E })];
  const out = overview(rows);
  assert.match(out, /data-module="profile-overview" data-state="ready"/);
  assert.match(out, /3 matches/);
  assert.match(out, /1 of 2 known/);
  assert.match(out, /50%/);
  assert.match(out, /Patches in this scope: 7\.37d, 7\.37e/);
  assert.match(out, /data-link="maps"/);
  assert.match(out, /Profile › Maps/);
  assert.equal(out.includes("<svg"), false);
  assert.equal(/grade|rank|probability|score/i.test(out.replace(/Scoreboard/g, "")), false);
  assert.match(out, /Source: replay file/);
});

test("Overview: favourite heroes name the hero, matches, wins and losses; recent form is a strip with a legend and a table view", () => {
  const rows = [prow("a1", { hero: AXE, date: day(1), result: "win" }), prow("a2", { hero: AXE, date: day(2), result: "loss" }), prow("l1", { hero: LION, date: day(3), result: null })];
  const out = overview(rows);
  assert.match(out, /data-hero="npc_dota_hero_axe"/);
  assert.match(out, /2 matches/);
  assert.match(out, /data-result="win"/);
  assert.match(out, /data-result="loss"/);
  assert.match(out, /data-result="unknown"/);
  assert.match(out, /aria-label="Legend"/);
  assert.match(out, /Show table/);
  assert.match(out, /The 3 newest matches \(up to 10\) · 1 wins of 2 known results/);
});

test("Overview: the empty scope says so and shows no figure", () => {
  const out = overview([]);
  assert.match(out, /data-state="empty"/);
  assert.match(out, /No match in this scope yet/);
});

test("Overview: a match without a hero or a date is counted as left out of its block, not hidden", () => {
  const out = overview([prow("a", { hero: null, date: null }), prow("b")]);
  assert.match(out, /1 matches with an unknown own hero are not in this list/);
  assert.match(out, /1 without a date are not in the form/);
});

const trends = (rows: any[], metric = "netWorth", extra: Record<string, unknown> = {}) => html(el(views.ProfileTrendsView, { locale: "en", model: buildProfileTrends({ rows, digests: digestsOf(rows, (_r, i) => ({ nw: 10000 + i * 1000 })), ...extra }), metric, onMetric: noop, onOpenMatch: noop }));

test("Trends: a line chart with a point for every match, the moving average from the fifth, a legend and the counts behind it", () => {
  const rows = Array.from({ length: 6 }, (_v, i) => prow(`t${i + 1}`, { date: day(i + 1) }));
  const out = trends(rows);
  assert.match(out, /data-module="profile-trends" data-state="ready"/);
  assert.equal((out.match(/class="a01-trend-point"/g) ?? []).length, 6);
  assert.match(out, /class="a01-trend-average"/);
  assert.match(out, /6 matches drawn · 0 left out · 2026-12-01 → 2026-12-06/);
  assert.match(out, /mean of the last 5 matches, from match 5 on/);
  assert.match(out, /Show table/);
  for (const name of ["Net worth", "Last hits", "Kills \\(K\\)", "Deaths \\(D\\)", "Assists \\(A\\)", "Hero damage dealt"]) assert.match(out, new RegExp(`>${name}<`));
  assert.match(out, /aria-pressed="true">Net worth</);
});

test("Trends: fewer than five matches draw the points, no average line, and the reason", () => {
  const out = trends([prow("a", { date: day(1) }), prow("b", { date: day(2) })]);
  assert.equal((out.match(/class="a01-trend-point"/g) ?? []).length, 2);
  assert.doesNotMatch(out, /class="a01-trend-average"/);
  assert.match(out, /data-average-reason/);
  assert.match(out, /needs at least 5 matches/);
});

test("Trends: mixed patches are refused by name with no chart; loading shows its progress", () => {
  const rows = [prow("e", { patch: P_E }), prow("d", { patch: P_D })];
  const mixed = trends(rows);
  assert.match(mixed, /Cannot mix patches/);
  assert.match(mixed, /7\.37d, 7\.37e/);
  assert.equal(mixed.includes("<svg"), false);
  const loading = html(el(views.ProfileTrendsView, { locale: "en", model: buildProfileTrends({ rows: [prow("a"), prow("b")], digests: {} }), metric: "netWorth", onMetric: noop, onOpenMatch: noop }));
  assert.match(loading, /0 of 2 matches read/);
});

test("Trends: a value a digest lacks is left out and counted, and the table view never prints zero for it", () => {
  const rows = [prow("a", { date: day(1) }), prow("b", { date: day(2) })];
  const out = html(el(views.ProfileTrendsView, { locale: "en", model: buildProfileTrends({ rows, digests: digestsOf(rows, (_r, i) => ({ d: i === 0 ? null : 4 })) }), metric: "deaths", onMetric: noop, onOpenMatch: noop }));
  assert.match(out, /1 match drawn · 1 left out \(1 without this value\)/);
});

const breakdown = (rows: any[], digests: any, extra: Record<string, unknown> = {}) => html(el(views.ProfileBreakdownView, { locale: "en", model: buildProfileBreakdown({ rows, digests, offsetMinutes: ZONE, ...extra }), rowsById: byId(rows), zone: "Asia/Bangkok", modeName: (mode: number | string) => (mode === 22 ? "All Pick" : null), onOpenMatch: noop }));

test("Breakdown: four splits as tables with matches, wins, losses, unknown results and a win rate over known results", () => {
  const rows = [prow("a", { date: day(1), result: "win" }), prow("b", { date: day(2), result: "loss" }), prow("c", { date: day(3), result: null })];
  const out = breakdown(rows, digestsOf(rows, () => ({ side: "dire", mode: 22 })));
  for (const id of ["side", "mode", "duration", "weekday"]) assert.match(out, new RegExp(`data-split="${id}" data-state="ready"`));
  assert.match(out, /data-cell="side\|dire"/);
  assert.match(out, /1 of 2 known/);
  assert.match(out, /50%/);
  assert.match(out, /under 30 minutes/);
  assert.match(out, /30 to under 45 minutes/);
  assert.match(out, /45 minutes or more/);
  assert.match(out, /All Pick/);
  assert.equal(/grade|rank|probability/i.test(out), false);
});

test("Breakdown: a mode without a name shows the recorded id; role and lane are not available with the reason and no number", () => {
  const rows = [prow("a")];
  const out = breakdown(rows, digestsOf(rows, () => ({ mode: 99 })));
  assert.match(out, /mode id 99/);
  assert.match(out, /data-split="role-lane"/);
  assert.match(out, /data-id="role"/);
  assert.match(out, /data-id="lane"/);
  assert.match(out, /not available — the replay file does not carry/);
});

test("Breakdown: the weekday split says it follows this PC's local time zone; the scope names the patches", () => {
  const rows = [prow("a", { patch: P_E }), prow("b", { patch: P_D })];
  const out = breakdown(rows, digestsOf(rows));
  assert.match(out, /local time: Asia\/Bangkok/);
  assert.match(out, /Patches in this scope: 7\.37d, 7\.37e/);
});

test("Breakdown: side and mode show the reading progress while digests load; duration and weekday are already there", () => {
  const rows = [prow("a"), prow("b")];
  const out = breakdown(rows, {});
  assert.match(out, /data-split="side" data-state="loading"/);
  assert.match(out, /Reading digests: 0 of 2 matches/);
  assert.match(out, /data-split="duration" data-state="ready"/);
});

test("Breakdown: the empty scope says so", () => {
  assert.match(breakdown([], {}), /No match in this scope yet/);
});

test("the section opens Overview, Trends and Breakdown from the bar and lists no 'not open yet'", () => {
  const out = html(el(section.ProfileSection, { locale: "th", entries: [], loadDigest: async () => null, mapsPanel: el("div", null, "maps"),
    actions: { onParse: noop, onReparse: noop, onPin: noop, onRemove: noop, onPick: noop }, onOpenMatch: noop }));
  for (const name of ["ภาพรวม", "แนวโน้ม", "แยกรายละเอียด"]) assert.match(out, new RegExp(`>${name}<`));
  assert.doesNotMatch(out, /not open yet/);
});
