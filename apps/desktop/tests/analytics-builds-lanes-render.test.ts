import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer, type ViteDevServer } from "vite";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { CALIBRATION, OWN, syntheticBundle, syntheticLaneDigest } from "./fixtures/analyticsBundleFixture.mjs";

// Synthetic render checks (source evidence). They load the real components through Vite SSR; they are not a live or owner observation.
let server: ViteDevServer;
let tabs: any;
let views: any;
const el = React.createElement;

before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent", optimizeDeps: { noDiscovery: true } });
  tabs = await server.ssrLoadModule("/src/analytics/BuildsLanesTabs.tsx");
  views = await server.ssrLoadModule("/src/analytics/MatchTabs.tsx");
});
after(async () => { await server?.close(); });

function ctx(extra: any = {}) {
  const digest = syntheticLaneDigest();
  return {
    locale: "en", bundle: syntheticBundle(), digest, loading: false, time: 800, onSeek() {}, onOpenInPlayback() {}, range: null, ownHeroId: OWN,
    selectedHeroIds: digest.heroes.map((hero: any) => hero.id), onSelectHero() {}, calibration: CALIBRATION, ...extra,
  };
}
const html = (node: React.ReactNode) => renderToStaticMarkup(node as never);
const builds = (view: string, extra: any = {}) => html(el(tabs.BuildsTab, { ctx: ctx(extra), initialView: view }));
const lanes = (view: string, extra: any = {}) => html(el(tabs.LanesTab, { ctx: ctx(extra), initialView: view }));
const modules = (out: string, id: string) => [...out.matchAll(new RegExp(`<section class="a01-module"[^>]*data-module="${id}"[^>]*>`, "g"))].map(match => match[0]);

test("Builds summary shows ten heroes with items, purchase times and a dash where the replay has none, never a player name", () => {
  const out = builds("summary");
  assert.match(out, /data-module="builds-summary" data-state="ok"/);
  assert.equal((out.match(/<th scope="row" class="a01-herocell">/g) ?? []).length, 10);
  assert.match(out, /alt="Blink Dagger"/);
  assert.match(out, /<small[^>]*>8:20<\/small>/, "blink bought at 8:20");
  assert.match(out, /alt="Mysterious Hat"/);
  assert.match(out, /Ironclad/);
  assert.match(out, /inventory log is not in this replay/, "lich has no inv: the reason is printed");
  assert.match(out, /purchase log is not in this replay/, "zeus has no buys: purchase times carry the reason");
  assert.equal(out.includes("PlayerNameMustNeverShow"), false);
  assert.match(out, /<button type="button" aria-pressed="false">Table<\/button>/);
  assert.match(out, /aria-pressed="true">Summary<\/button>/);
});

test("Builds marks my side with a ring and the enemy with a diamond and never uses colour alone", () => {
  const out = builds("summary");
  const rings = (out.match(/data-shape="ring"/g) ?? []).length;
  const diamonds = (out.match(/data-shape="diamond"/g) ?? []).length;
  assert.ok(rings >= 5 && diamonds >= 5, `rings ${rings} diamonds ${diamonds}`);
  assert.match(out, /My side/);
  assert.match(out, /Enemy side/);
  assert.match(out, /<span class="a01-visually-hidden">, Dire<\/span>/);
});

test("Builds timeline lists purchase rows in time bands with neutral finds tagged and a hero without a log as unknown", () => {
  const out = builds("timeline");
  assert.match(out, /data-module="builds-timeline" data-state="ok"/);
  assert.match(out, /Pre-horn/);
  assert.match(out, /0–5′/);
  assert.match(out, /alt="Black King Bar"/);
  assert.match(out, /alt="Black King Bar Recipe"/);
  assert.match(out, /data-kind="neutral"/);
  assert.match(out, />N1<\/i>/);
  assert.match(out, /purchase log is not in this replay/);
  assert.match(out, /5-minute bands/);
});

test("Builds abilities say plainly that the order is not recorded and show only the level sample", () => {
  const out = builds("abilities");
  assert.match(out, /does not record the order of ability level-ups, so no order is shown/);
  assert.match(out, /Lv 2/);
  assert.match(out, /Lv 0/, "a real zero is printed as a zero");
  assert.match(out, /no level samples for this ability/);
  assert.match(out, /ability list is not in this replay/);
  assert.equal(/level-up order[^<]*:\s*\d/.test(out), false);
});

test("Builds with no inventory or purchase logs in the bundle names the missing field instead of an empty figure", () => {
  const bundle = syntheticBundle();
  bundle.match.heroes = bundle.match.heroes.map((hero: any) => ({ ...hero, inv: undefined, buys: undefined, finds: undefined, abil: undefined }));
  for (const view of ["summary", "timeline", "abilities"]) {
    const out = builds(view, { bundle });
    assert.match(out, /data-state="missing_field"/, view);
    assert.match(out, /not in this replay version/, view);
    assert.equal(out.includes("<table"), false, view);
  }
});

test("a hero filter narrows the Builds rows and a full roster shows all ten", () => {
  const out = builds("summary", { selectedHeroIds: [OWN] });
  assert.equal((out.match(/<th scope="row" class="a01-herocell">/g) ?? []).length, 1);
  assert.match(out, /1 selected/);
  assert.match(builds("summary"), /All heroes/);
});

test("Lanes summary keeps the lane cards and readings unchanged and labels every outcome experimental", () => {
  const out = lanes("summary");
  assert.match(out, /data-module="lane-results"/);
  assert.match(out, /a2k-lane-card/);
  assert.match(out, /Experimental · provisional thresholds/);
  assert.match(out, /data-kind="experimental" data-known="true"/);
  assert.match(out, /data-kind="experimental" data-known="false"/);
  assert.match(out, /outcome unknown/);
  assert.match(out, /UI-021/);
});

test("Lanes summary shows per-lane net worth, last hits, denies and K/D/A with assists as a dash and a reason", () => {
  const out = lanes("summary");
  for (const lane of ["Top lane", "Mid lane", "Bottom lane"]) assert.match(out, new RegExp(`<h3>${lane}</h3>`));
  assert.match(out, />2,500</, "axe NW at 5:00");
  assert.match(out, />4,500</, "axe NW at 10:00");
  assert.match(out, />25 \/ 5</, "axe LH/DN at 5:00");
  assert.match(out, />2 \/ 1 \/ —</, "K/D/A with assists unknown");
  assert.match(out, /assists are not recorded in the replay/);
  assert.match(out, /Lane total/);
  assert.match(out, /Lane unknown: lich/);
});

test("Lanes summary prints tower health only where a track exists and says unknown otherwise", () => {
  const out = lanes("summary");
  assert.match(out, /tier-1 tower: <b[^>]*>70%/);
  assert.match(out, /destroyed 9:45/);
  assert.match(out, /no building track for this tower/);
  const none = lanes("summary", { bundle: { ...syntheticBundle(), world: {} } });
  assert.match(none, /no building tracks in this replay version/);
  assert.equal(/tier-1 tower: <b[^>]*>\d+%/.test(none), false);
});

test("Lanes summary shows the net-worth lead from the digest and an unknown one with its reason", () => {
  const out = lanes("summary");
  assert.match(out, /Net-worth lead at 10:00: <b[^>]*>Radiant \+1,500/);
  assert.match(out, /Dire \+120/);
  assert.match(out, /lane boundary unknown for this game mode/);
});

test("Lanes summary without a digest says why and draws no lane card", () => {
  const out = lanes("summary", { digest: null });
  assert.match(out, /No digest for this replay yet/);
  assert.equal(out.includes("a01-lane-grid"), false);
  assert.match(lanes("summary", { digest: null, loading: true }), /Reading match data/);
});

test("Lanes positions draw one heat map per side for the own lane with ring and diamond marks and a fixed first-ten-minutes range", () => {
  const out = lanes("positions");
  const maps = modules(out, "time-brushed-heatmap");
  assert.equal(maps.length, 2);
  assert.ok(maps.every(tag => tag.includes('data-state="ok"')), maps.join("\n"));
  assert.match(maps[0], /data-mark="ring"/);
  assert.match(maps[1], /data-mark="diamond"/);
  assert.match(out, /Radiant · axe \+ earthshaker/);
  assert.match(out, /Dire · lion \+ pudge/);
  assert.match(out, /First ten minutes 0:00–10:00/);
  assert.match(out, /aria-pressed="true">Top lane<\/button>/);
  assert.match(out, /data-fill="true"/);
});

test("Lanes positions without a map calibration says so and without a lane member says that instead of an empty map", () => {
  const noCal = lanes("positions", { calibration: null });
  assert.equal(modules(noCal, "time-brushed-heatmap").every(tag => tag.includes('data-state="missing_field"')), true);
  assert.match(noCal, /map calibration unknown for this patch/);
  const digest = syntheticLaneDigest();
  digest.heroes = digest.heroes.map((hero: any) => (["npc_dota_hero_lion", "npc_dota_hero_pudge"].includes(hero.id) ? { ...hero, lane: { lane: null, reason: "no lane" } } : hero));
  const empty = lanes("positions", { digest });
  assert.match(empty, /No hero was assigned to this lane on this side/);
  assert.equal(modules(empty, "time-brushed-heatmap").length, 1);
});

test("Lanes positions with an unknown own side draws Radiant as a ring and Dire as a diamond", () => {
  const out = lanes("positions", { ownHeroId: null });
  const maps = modules(out, "time-brushed-heatmap");
  assert.match(maps[0], /data-mark="ring"/);
  assert.match(maps[1], /data-mark="diamond"/);
});

test("the Overview no longer repeats the lane cards, which moved to the Lanes tab", () => {
  const overview = html(el(views.OverviewTab, { ctx: ctx() }));
  assert.equal(overview.includes("a2k-lane-card"), false);
  assert.equal(overview.includes("a2k-lanes"), false);
});

test("every Builds and Lanes figure offers a table view and a legend", () => {
  for (const out of [builds("summary"), builds("timeline"), builds("abilities"), lanes("summary")]) {
    const figures = (out.match(/<section class="a01-module"[^>]*data-state="ok"/g) ?? []).length;
    const toggles = (out.match(/aria-pressed="false">Table<\/button>/g) ?? []).length;
    const legends = (out.match(/class="a01-legend"/g) ?? []).length;
    assert.ok(figures >= 1 && toggles >= figures - (out.includes("lane-results") ? 1 : 0) && legends >= figures - (out.includes("lane-results") ? 1 : 0), `${figures} ${toggles} ${legends}`);
  }
});
