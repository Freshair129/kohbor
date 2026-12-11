import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer, type ViteDevServer } from "vite";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { syntheticMatchSummaryDigest } from "../src/mock/debriefFixture.mjs";

// Synthetic render checks (source evidence) for the Analytics layout polish: empty and below-minimum states, whole-team default, quiet disabled tabs.
// They load the real components through Vite SSR; they are not an owner or live-app observation.
let server: ViteDevServer;
let frame: any;
let tabs: any;
const el = React.createElement;

before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent" });
  frame = await server.ssrLoadModule("/src/analytics/AnalyticsFrame.tsx");
  tabs = await server.ssrLoadModule("/src/analytics/MatchTabs.tsx");
});
after(async () => { await server?.close(); });

function ctx(extra: any = {}) {
  const d: any = syntheticMatchSummaryDigest();
  return {
    locale: "en", bundle: { match: { t0: 0, t1: 2401, heroes: [], deaths: [] }, world: {}, patch: "7.42", durationS: 2401 }, digest: d, loading: false, time: 600,
    onSeek() {}, onOpenInPlayback() {}, range: null, ownHeroId: d.heroes[0].id, selectedHeroIds: [d.heroes[0].id], onSelectHero() {}, calibration: null, ...extra,
  };
}
const html = (node: React.ReactNode) => renderToStaticMarkup(node as never);

test("a state note is one compact status line with a hint and no dashed placeholder box", () => {
  const out = html(el(frame.StateNote, { reason: "sample too small (6 of 30)", hint: "Select more heroes or widen the time range" }));
  assert.match(out, /class="a01-state"/);
  assert.match(out, /role="status"/);
  assert.match(out, /sample too small \(6 of 30\)/);
  assert.match(out, /Select more heroes/);
  assert.doesNotMatch(out, /dashed/);
});

test("the maps tab names what is missing and what to do, and never draws an empty map", () => {
  const out = html(el(tabs.MapsTab, { ctx: ctx() }));
  assert.match(out, /a01-state/);
  assert.doesNotMatch(out, /<image/);
  assert.match(out, /try another match or re-parse it|Select more heroes|widen the time range/);
});

test("a team with no selected hero defaults to the whole team and says so in the card caption", () => {
  // only a Radiant hero is selected, so the Dire card must fall back to all five Dire heroes
  const d: any = syntheticMatchSummaryDigest();
  const radiant = d.heroes.find((h: any) => h.team === "radiant" || h.side === "radiant") ?? d.heroes[0];
  const out = html(el(tabs.MapsTab, { ctx: ctx({ digest: d, selectedHeroIds: [radiant.id] }) }));
  assert.match(out, /Whole team/);
  assert.match(out, /data-mark="ring"/);
  assert.match(out, /data-mark="diamond"/);
});

test("disabled match tabs stay visibly disabled without inline clutter but keep the not-open reason for assistive tech", () => {
  const out = html(el(frame.MatchTabBar, { locale: "en", tab: "overview", onTab() {} }));
  assert.doesNotMatch(out, /<small/);
  const disabled = [...out.matchAll(/<button[^>]*aria-disabled="true"[^>]*>/g)].map(m => m[0]);
  assert.equal(disabled.length, 2);
  for (const button of disabled) {
    assert.match(button, /data-not-open="true"/);
    assert.match(button, /title="[^"]*not open yet[^"]*"/i);
    assert.match(button, /aria-label="[^"]*not open yet[^"]*"/i);
  }
});

test("hero chips are grouped per team with a ring for the ally side and a diamond for the enemy side", () => {
  const heroes = [
    { id: "r1", hero: "npc_dota_hero_jakiro", side: "radiant", slot: 0 },
    { id: "d1", hero: "npc_dota_hero_sniper", side: "dire", slot: 0 },
  ];
  const out = html(el(frame.PerspectiveBar, { locale: "en", perspective: "me", onPerspective() {}, heroes, selected: ["d1"], onToggle() {}, ownKnown: true }));
  assert.equal((out.match(/class="a01-chip-row"/g) ?? []).length, 2);
  assert.match(out, /data-shape="ring"/);
  assert.match(out, /data-shape="diamond"/);
  assert.match(out, /aria-pressed="true"[^>]*data-side="dire"|data-side="dire"[^>]*aria-pressed="true"/);
  assert.match(out, /jakiro/);
});
