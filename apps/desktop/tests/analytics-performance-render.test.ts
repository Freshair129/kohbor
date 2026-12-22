import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer, type ViteDevServer } from "vite";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { CURRENT, entry, history, perfDigest } from "./fixtures/performanceFixture.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { CALIBRATION, OWN, syntheticBundle, syntheticLaneDigest } from "./fixtures/analyticsBundleFixture.mjs";
import { readFileSync } from "node:fs";

// Synthetic render checks (source evidence for AC-UI-037). They load the real component through Vite SSR; they are not a native or owner observation.
let server: ViteDevServer;
let tab: any;
let model: any;
let page: any;
const el = React.createElement;
const html = (node: React.ReactNode) => renderToStaticMarkup(node as never);

before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent", optimizeDeps: { noDiscovery: true } });
  tab = await server.ssrLoadModule("/src/analytics/PerformanceTab.tsx");
  model = await server.ssrLoadModule("/src/analytics/performanceModel.mjs");
  page = await server.ssrLoadModule("/src/analytics/MatchPage.tsx");
});
after(async () => { await server?.close(); });

const render = (count: number, locale = "en", extra: any = {}) => {
  const { library, digests } = history(count, extra.history);
  return html(el(tab.PerformanceView, { locale, model: model.buildPerformanceView({ current: { ...CURRENT, ...extra.current }, library: extra.library ?? library, digests }) }));
};

test("below 3 matches the tab says there are not enough, shows how many were found and draws no table or chart", () => {
  for (const count of [0, 2]) {
    const out = render(count);
    assert.match(out, /data-module="performance" data-state="not_enough"/);
    assert.match(out, new RegExp(`${count} of 3`));
    assert.equal(out.includes("<table"), false);
    assert.equal(out.includes("<svg"), false);
    assert.equal(/Mean|Median/.test(out), false);
  }
});

test("Thai copy states the same not-enough fact", () => {
  assert.match(render(2, "th"), /ไม่พอ|ไม่เพียงพอ/);
});

test("with 3 matches the table shows this match, the mean, the median and the count for the six values", () => {
  const out = render(3);
  assert.match(out, /data-module="performance" data-state="ready"/);
  assert.equal((out.match(/<tr data-metric="/g) ?? []).length, 6);
  assert.match(out, /Net worth/);
  assert.match(out, />25,000</);
  assert.match(out, />11,000</);
  assert.match(out, /Hero damage/);
  assert.match(out, /Mean/);
  assert.match(out, /Median/);
  assert.match(out, /of 3 earlier matches|3 earlier matches/);
});

test("a missing value prints a dash and an unknown count, never a zero", () => {
  const { library, digests } = history(3, { values: (i: number) => ({ nw: 1000, lh: 1, k: 1, d: 1, a: 1, hd: i === 0 ? null : 100 }) });
  const out = html(el(tab.PerformanceView, { locale: "en", model: model.buildPerformanceView({ current: { ...CURRENT, digest: perfDigest({ hd: null }) }, library, digests }) }));
  assert.match(out, /—/);
  assert.match(out, /1 unknown/);
  assert.match(out, /needs at least 3 known values|ต้องมีอย่างน้อย 3 ค่า/);
  const hd = out.match(/<tr data-metric="heroDamage">[\s\S]*?<\/tr>/)![0];
  assert.equal((hd.match(/—/g) ?? []).length, 3, "this match (also unknown here), mean and median all print a dash");
  const cells = hd.match(/<td[^>]*>.*?<\/td>/g)!;
  assert.match(cells[1], /—/, "mean prints a dash when fewer than 3 values are known");
  assert.match(cells[2], /—/, "median prints a dash when fewer than 3 values are known");
  assert.equal(/>0</.test(out.replace(/<th[\s\S]*?<\/th>/g, "")), false);
});

test("left-out matches are listed with their reason and patch names", () => {
  const mixed = history(2, { patch: "7.38" });
  const same = history(2);
  const out = html(el(tab.PerformanceView, { locale: "en", model: model.buildPerformanceView({ current: CURRENT, library: [...same.library, ...mixed.library], digests: { ...same.digests, ...mixed.digests } }) }));
  assert.match(out, /7\.38/);
  assert.match(out, /left out/i);
});

test("an unknown own hero and an unknown patch each print their reason", () => {
  assert.match(render(5, "en", { current: { ownHeroId: null } }), /data-state="unknown_hero"/);
  assert.match(render(5, "en", { current: { patch: null } }), /data-state="unknown_patch"/);
});

test("loading shows a loading note, not a verdict", () => {
  const { library } = history(3);
  const out = html(el(tab.PerformanceView, { locale: "en", model: model.buildPerformanceView({ current: CURRENT, library, digests: {} }) }));
  assert.match(out, /data-state="loading"/);
});

test("the tab states its source, that it uses only the player's own matches, and shows no score, grade, rank or win probability", () => {
  const out = render(5);
  assert.match(out, /replay file|Source/i);
  assert.match(out, /my own matches/i);
  for (const word of ["Score", "Grade", "Rank", "win probability", "Win probability"]) assert.equal(out.includes(word), false, word);
});

test("the match page opens the Performance tab with the not-enough state when the library has no earlier matches", () => {
  const out = html(el(page.MatchPage, { locale: "en", bundle: syntheticBundle(), digest: syntheticLaneDigest(), loading: false, tab: "performance", onTab() {}, ownHeroId: OWN, time: 0, onSeek() {}, onOpenInPlayback() {}, calibration: CALIBRATION, dateText: null, playback: null, performance: { matchId: "m-now", dateUtc: "2026-12-10T12:00:00Z", library: [], loadDigest: async () => null } }));
  assert.match(out, /data-module="performance"/);
  assert.match(out, /data-state="not_enough"|data-state="unknown_patch"/);
  assert.equal(/not open yet/i.test(out.replace(/<nav[\s\S]*?<\/nav>|<div[^>]*role="tablist"[\s\S]*?<\/div>/g, "")), false);
});

test("the tab and its model make no network request and keep no copy of the digests", () => {
  for (const file of ["../src/analytics/performanceModel.mjs", "../src/analytics/PerformanceTab.tsx"]) {
    const code = readFileSync(new URL(file, import.meta.url), "utf8");
    for (const word of ["fetch(", "XMLHttpRequest", "WebSocket", "sendBeacon", "localStorage", "indexedDB"]) assert.equal(code.includes(word), false, `${file} uses ${word}`);
  }
});
