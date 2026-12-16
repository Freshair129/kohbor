import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer, type ViteDevServer } from "vite";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { CALIBRATION, OWN, syntheticBundle, syntheticLaneDigest } from "./fixtures/analyticsBundleFixture.mjs";

// Synthetic render checks (source evidence). They load the real components through Vite SSR; they are not a live or owner observation.
let server: ViteDevServer;
let focus: any;
let page: any;
let model: any;
const el = React.createElement;
const LION = "npc_dota_hero_lion";

before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent", optimizeDeps: { noDiscovery: true } });
  focus = await server.ssrLoadModule("/src/analytics/FocusTab.tsx");
  page = await server.ssrLoadModule("/src/analytics/MatchPage.tsx");
  model = await server.ssrLoadModule("/src/analytics/matchPageModel.mjs");
});
after(async () => { await server?.close(); });

function bundleWithDeaths() {
  const bundle: any = syntheticBundle();
  bundle.match.deaths = [
    { t: 700, hero: OWN, killer: LION, last: 1, by: LION, win: 1, hits: [[690, LION, "lion_hex", "magical", 300], [695, LION, "attack", "physical", 120]], heals: [[694, OWN, "item_tango", 40]], seen: {}, out: [], gold_lost: 210 },
    { t: 185, hero: LION, killer: OWN, last: 1, by: OWN, win: 1, hits: [], heals: [], seen: {}, out: [], gold_lost: 90 },
    { t: 1800, hero: OWN, killer: null, last: 1, by: null, win: 1, hits: [], heals: [], seen: {}, out: [] },
  ];
  return bundle;
}

function ctx(extra: any = {}) {
  const digest = syntheticLaneDigest();
  return {
    locale: "en", bundle: bundleWithDeaths(), digest, loading: false, time: 800, onSeek() {}, onOpenInPlayback() {}, range: null, ownHeroId: OWN,
    selectedHeroIds: [], onSelectHero() {}, calibration: CALIBRATION, ...extra,
  };
}
const html = (node: React.ReactNode) => renderToStaticMarkup(node as never);
const tab = (extra: any = {}) => html(el(focus.FocusTab, { ctx: ctx(extra) }));
const blocks = (out: string) => [...out.matchAll(/data-block="([a-z-]+)"/g)].map(match => match[1]);

test("with nothing selected Focus shows my hero with a build, recap, deaths and map block", () => {
  const out = tab();
  assert.match(out, /data-state="ok"/);
  assert.match(out, /data-testid="focus-hero"/);
  assert.match(out, /My hero · select one hero/);
  for (const block of ["build", "map", "opponents", "compare"]) assert.ok(blocks(out).includes(block), block);
  for (const id of ["focus-recap", "focus-deaths"]) assert.match(out, new RegExp(`data-module="${id}" data-state="ok"`), id);
  assert.match(out, /data-module="builds-summary"/);
  // The opponents section moved here unchanged and it reads match.heroes[].name (pre-existing behaviour, reported in the CR notes);
  // every block that is new in Focus must keep that field off the page.
  const withoutOpponents = out.replace(/<section class="a01-focus-block" data-block="opponents".*?<\/section><\/section>/s, "");
  assert.equal(withoutOpponents.includes("PlayerNameMustNeverShow"), false);
});

test("a single selected hero wins over my hero and several selected fall back to mine", () => {
  const single = tab({ selectedHeroIds: [LION] });
  assert.match(single, /The hero selected in the bar above/);
  assert.equal((single.match(/data-module="focus-deaths"/g) ?? []).length, 1);
  assert.match(single, /data-block="jungle-note"/, "the jungle section is for my hero only");
  const several = tab({ selectedHeroIds: [LION, OWN] });
  assert.match(several, /My hero · select one hero/);
});

test("an unknown own hero with no single hero selected asks for a pick and shows nothing else", () => {
  const out = tab({ ownHeroId: null });
  assert.match(out, /data-state="needs_pick"/);
  assert.match(out, /pick one hero in the bar above/);
  assert.equal(blocks(out).length, 0);
  assert.equal(out.includes("data-module="), false);
});

test("the recap lists the four phases with clock spans and a dash for an unknown value, and has a table view and a legend", () => {
  const out = tab();
  for (const phase of ["start", "laning", "mid", "late"]) assert.match(out, new RegExp(`data-phase="${phase}"`), phase);
  assert.match(out, /Laning <small>0:00–10:00<\/small>/);
  assert.match(out, /aria-label="Legend"/);
  assert.match(out, /<button type="button" aria-pressed="false">Table<\/button>/);
  const old: any = syntheticLaneDigest();
  old.heroes = old.heroes.map((hero: any) => ({ ...hero, series_per_min: hero.series_per_min.map(({ minute, nw, xp, lvl }: any) => ({ minute, nw, xp, lvl })) }));
  const dashed = tab({ digest: old });
  assert.match(dashed, /data-metric="lastHits"><dt>Last hits<\/dt><dd class="a01-unknown"/);
  assert.match(dashed, /this digest was written before the per-minute series extension/);
  assert.equal(/data-metric="lastHits"><dt>Last hits<\/dt><dd[^>]*>0</.test(dashed), false, "never zero");
});

test("deaths list the hero's own deaths in time order with the killer, damage and gold lost, and a dash where the replay is silent", () => {
  const out = tab();
  const rows = [...out.matchAll(/data-death="(\d+)"/g)].map(match => Number(match[1]));
  assert.deepEqual(rows, [0, 2], "only my deaths, in time order");
  assert.match(out, /Killer: <b[^>]*>Lion<\/b>|Killer: <b[^>]*>lion<\/b>/i);
  assert.match(out, /Killer: <b class="a01-unknown">unknown<\/b>/);
  assert.match(out, /Gold lost: <b class="a01-unknown"/);
  assert.match(out, /Gold lost: <b[^>]*>210<\/b>/);
});

test("a death with no deaths for the hero says so and a replay without a death list says it is not in this replay", () => {
  const none = tab({ selectedHeroIds: ["npc_dota_hero_zeus"] });
  assert.match(none, /did not die in this replay/);
  const bundle: any = syntheticBundle();
  delete bundle.match.deaths;
  const missing = tab({ bundle });
  assert.match(missing, /data-module="focus-deaths" data-state="missing_field"/);
  assert.match(missing, /the replay carries no death list/);
  assert.match(missing, /data-module="focus-recap" data-state="ok"/, "the other blocks still render");
});

test("a missing digest leaves the recap unknown with its reason while the build and deaths still render", () => {
  const out = tab({ digest: null });
  assert.match(out, /data-module="focus-recap" data-state="missing_field"/);
  assert.match(out, /no digest for this replay yet/);
  assert.match(out, /data-module="focus-deaths"/);
});

test("the opponents and comparison sections moved here and the jungle section follows the own hero on schema 3.3", () => {
  const out = tab();
  assert.ok(blocks(out).indexOf("opponents") < blocks(out).indexOf("compare"));
  const bundle: any = bundleWithDeaths();
  bundle.manifest = { schema: "3.3" };
  const withJungle = tab({ bundle });
  assert.ok(blocks(withJungle).includes("jungle"));
  assert.equal(blocks(tab()).includes("jungle"), false, "schema 3.2 has no jungle section");
});

test("the match page opens the Focus tab and no tab is left closed", () => {
  const digest = syntheticLaneDigest();
  const out = html(el(page.MatchPage, {
    locale: "en", bundle: bundleWithDeaths(), digest, loading: false, tab: "focus", onTab() {}, ownHeroId: OWN, time: 800, onSeek() {}, onOpenInPlayback() {},
    calibration: CALIBRATION, dateText: null, playback: null,
  }));
  assert.match(out, /data-tab="focus"/);
  assert.match(out, /data-testid="focus-hero"/);
  assert.equal(out.includes("not open yet"), false);
  assert.equal(model.MATCH_TABS.every((item: any) => item.built), true);
  assert.equal(model.MATCH_TABS.find((item: any) => item.id === "focus").digit, "8");
});
