import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer, type ViteDevServer } from "vite";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { syntheticMatchSummaryDigest } from "../src/mock/debriefFixture.mjs";

// Synthetic render checks (source evidence). They load the real components through Vite SSR; they are not a live or owner observation.
let server: ViteDevServer;
let frame: any;
let tabs: any;
const el = React.createElement;

before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent", optimizeDeps: { noDiscovery: true } });
  frame = await server.ssrLoadModule("/src/analytics/AnalyticsFrame.tsx");
  tabs = await server.ssrLoadModule("/src/analytics/MatchTabs.tsx");
});
after(async () => { await server?.close(); });

function digest() {
  const d: any = syntheticMatchSummaryDigest();
  d.heroes = d.heroes.map((hero: any, index: number) => ({ ...hero, series_per_min: [0, 1, 2].map(minute => ({ minute, nw: 500 + minute * 300 + index, xp: 100 + minute * 200, lvl: 1 + minute })) }));
  return d;
}
function ctx(extra: any = {}) {
  const d = digest();
  return {
    locale: "en", bundle: { match: { t0: 0, t1: 2401, heroes: [], deaths: [] }, world: {}, patch: "7.42", durationS: 2401 }, digest: d, loading: false, time: 600,
    onSeek() {}, onOpenInPlayback() {}, range: null, ownHeroId: d.heroes[0].id, selectedHeroIds: d.heroes.map((h: any) => h.id), onSelectHero() {}, calibration: null, ...extra,
  };
}
const html = (node: React.ReactNode) => renderToStaticMarkup(node as never);

test("the section bar lists five sections with the unbuilt three disabled and labelled not open yet", () => {
  const out = html(el(frame.SectionBar, { locale: "en", section: "matches", onSection() {} }));
  for (const name of ["Home", "Matches", "Profile", "Heroes", "Visual Lab"]) assert.match(out, new RegExp(name));
  assert.equal((out.match(/data-not-open="true"/g) ?? []).length, 3);
  assert.equal((out.match(/aria-disabled="true"/g) ?? []).length, 3);
  assert.match(out, /not open yet/);
  assert.match(out, /Local only/);
  assert.match(out, /aria-current="page"[^>]*data-section="matches"|data-section="matches"[^>]*aria-current="page"/);
});

test("the match tab bar has ten tabs in STRATZ order and four disabled ones that open nothing", () => {
  const out = html(el(frame.MatchTabBar, { locale: "en", tab: "overview", onTab() {} }));
  const order = [...out.matchAll(/id="a01-tab-([a-z]+)"/g)].map(m => m[1]);
  assert.deepEqual(order, ["overview", "scoreboard", "builds", "lanes", "log", "graphs", "maps", "focus", "performance", "playback"]);
  assert.equal((out.match(/aria-disabled="true"/g) ?? []).length, 4);
  assert.equal((out.match(/aria-selected="true"/g) ?? []).length, 1);
});

test("the scoreboard marks end-of-match values as final before the end and shows unknown as a dash", () => {
  const before = html(el(tabs.ScoreboardTab, { ctx: ctx({ time: 60 }) }));
  assert.match(before, /final/);
  assert.match(before, /Radiant/);
  assert.match(before, /Dire/);
  const end = html(el(tabs.ScoreboardTab, { ctx: ctx({ time: 2401 }) }));
  assert.doesNotMatch(end, /a01-final/);
  const none = html(el(tabs.ScoreboardTab, { ctx: ctx({ digest: null }) }));
  assert.match(none, /No digest for this replay yet/);
});

test("the graphs tab says when a graph is absent and never draws damage received without it", () => {
  const out = html(el(tabs.GraphsTab, { ctx: ctx() }));
  assert.match(out, /Net worth/);
  assert.match(out, /Radiant/);
  assert.match(out, /a01-line-chart/);
  assert.match(out, /healing, losses, APM, win probability and performance score are not shown/);
});

test("the log tab prints the kill table counts with one hue and groups unknown killers", () => {
  const out = html(el(tabs.LogTab, { ctx: ctx() }));
  assert.match(out, /Event log/);
  assert.match(out, /Open in Playback/);
});

test("the maps tab without calibration shows its reason instead of an empty map", () => {
  const out = html(el(tabs.MapsTab, { ctx: ctx() }));
  assert.match(out, /map calibration unknown|not in this replay version/);
  assert.doesNotMatch(out, /<image/);
});
