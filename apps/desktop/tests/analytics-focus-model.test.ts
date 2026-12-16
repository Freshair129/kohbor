import assert from "node:assert/strict";
import test from "node:test";
import {
  FOCUS_PHASES, GOLD_LOST_REASON, NEEDS_PICK, NO_DIGEST_REASON, OLD_DIGEST_REASON, RECAP_METRICS, UNKNOWN_MARK,
  buildFocusDeaths, buildFocusRecap, deathsTable, focusRoster, recapTable, resolveFocusHero,
} from "../src/analytics/focusModel.mjs";
import { MATCH_TABS, isTabOpen } from "../src/analytics/matchPageModel.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { ALL, OWN, SECONDS, syntheticBundle, syntheticLaneDigest } from "./fixtures/analyticsBundleFixture.mjs";

// Synthetic fixtures only (source evidence): shapes follow bundle schema 3.2/3.3, every value is invented.

const LION = "npc_dota_hero_lion";
const rosterOf = (match: any, digest: any) => focusRoster(match, digest);

function bundleWithDeaths() {
  const bundle: any = syntheticBundle();
  bundle.match.deaths = [
    // The own hero dies twice; the second row has no gold_lost and the first carries full damage and heal rows.
    { t: 700, hero: OWN, killer: LION, last: 1, by: LION, win: 1, hits: [[690, LION, "lion_hex", "magical", 300], [695, LION, "attack", "physical", 120], ["bad"]], heals: [[694, OWN, "item_tango", 40]], seen: {}, out: [], gold_lost: 210 },
    { t: 185, hero: LION, killer: OWN, last: 1, by: OWN, win: 1, hits: [], heals: [], seen: {}, out: [], gold_lost: 90 },
    { t: 1800, hero: OWN, killer: null, last: 1, by: null, win: 1, hits: [], heals: [], seen: {}, out: [] },
  ];
  return bundle;
}

test("the tab is now open: all ten tabs are built", () => {
  assert.deepEqual(MATCH_TABS.filter(tab => !tab.built).map(tab => tab.id), []);
  assert.equal(isTabOpen("focus"), true);
});

test("hero choice: one selected hero wins, else the own hero, else a request to pick", () => {
  const digest = syntheticLaneDigest();
  const roster = rosterOf(bundleWithDeaths().match, digest);
  assert.equal(roster.length, 10);
  assert.deepEqual(resolveFocusHero({ selectedHeroIds: [LION], ownHeroId: OWN, roster }), { state: "ok", heroId: LION, how: "selected", own: false });
  assert.deepEqual(resolveFocusHero({ selectedHeroIds: [], ownHeroId: OWN, roster }), { state: "ok", heroId: OWN, how: "own", own: true });
  // several selected: the own hero
  assert.equal(resolveFocusHero({ selectedHeroIds: [LION, OWN, ALL[2]], ownHeroId: OWN, roster }).heroId, OWN);
  // own hero unknown and nothing single selected: ask, show nothing else
  const none = resolveFocusHero({ selectedHeroIds: [], ownHeroId: null, roster });
  assert.equal(none.state, "needs_pick");
  assert.equal(none.heroId, null);
  assert.equal((none as any).reason, NEEDS_PICK);
  assert.equal(resolveFocusHero({ selectedHeroIds: [LION, OWN], ownHeroId: null, roster }).state, "needs_pick");
  // a hero that is not in the match is never chosen
  assert.equal(resolveFocusHero({ selectedHeroIds: ["npc_dota_hero_nobody"], ownHeroId: null, roster }).state, "needs_pick");
});

test("the roster falls back to the bundle when there is no digest", () => {
  const roster = rosterOf(bundleWithDeaths().match, null);
  assert.equal(roster.length, 10);
  assert.equal(roster.find(hero => hero.id === OWN)?.side, "radiant");
  assert.equal(roster.find(hero => hero.id === LION)?.side, "dire");
});

test("the recap reads phases on the 10:00 and 25:00 boundaries and drops an unreached phase", () => {
  const { match } = bundleWithDeaths();
  const digest = syntheticLaneDigest();
  const recap = buildFocusRecap({ match, digest, heroId: OWN, durationSeconds: SECONDS });
  assert.equal(recap.state, "available");
  assert.deepEqual(recap.phases.map(phase => phase.id), ["start", "laning", "mid", "late"]);
  assert.deepEqual(FOCUS_PHASES.map(phase => [phase.from, phase.to]), [[null, 0], [0, 600], [600, 1500], [1500, null]]);
  const laning = recap.phases.find(phase => phase.id === "laning")!;
  assert.equal(laning.readMinute, 10);
  const row = (digest.heroes.find((hero: any) => hero.id === OWN) as any).series_per_min[10];
  assert.equal(laning.metrics.netWorth.value, row.nw);
  assert.equal(laning.metrics.lastHits.value, row.lh);
  assert.equal(laning.metrics.level.value, row.lvl);
  // items: the buy at 200 s is in Laning, the buy at 650 s in Mid, the buys at 900 s in Mid; the -85 s buys are the Start phase
  const names = (phase: any) => phase.items.rows.map((event: any) => event.id);
  assert.deepEqual(names(recap.phases[0]), ["item_tango", "item_branches"]);
  assert.ok(names(laning).includes("item_branches"));
  assert.ok(names(recap.phases.find(phase => phase.id === "mid")).includes("item_boots"));
  // a short match does not reach Late
  const short = buildFocusRecap({ match: { ...match, t1: match.t0 + 700 }, digest: { ...digest, heroes: digest.heroes.map((hero: any) => ({ ...hero, series_per_min: hero.series_per_min.slice(0, 12) })) }, heroId: OWN, durationSeconds: 700 });
  assert.deepEqual(short.phases.map(phase => phase.id), ["start", "laning", "mid"]);
  assert.equal(short.phases.find(phase => phase.id === "mid")!.partial, true);
});

test("a match that starts at the horn has no Start phase", () => {
  const { match } = bundleWithDeaths();
  const digest = syntheticLaneDigest();
  const recap = buildFocusRecap({ match: { ...match, t0: 0 }, digest, heroId: OWN, durationSeconds: SECONDS });
  assert.equal(recap.phases.some(phase => phase.id === "start"), false);
});

test("an old digest shows a dash with a reason for last hits, denies, kills and deaths, never zero", () => {
  const { match } = bundleWithDeaths();
  const digest = syntheticLaneDigest();
  const old = {
    ...digest,
    heroes: digest.heroes.map((hero: any) => ({
      ...hero,
      series_per_min: hero.series_per_min.map(({ minute, nw, xp, lvl }: any) => ({ minute, nw, xp, lvl })),
    })),
  };
  const recap = buildFocusRecap({ match, digest: old, heroId: OWN, durationSeconds: SECONDS });
  const laning = recap.phases.find(phase => phase.id === "laning")!;
  for (const id of ["lastHits", "denies", "kills", "deaths"] as const) {
    assert.equal(laning.metrics[id].value, null, id);
    assert.equal(laning.metrics[id].reason, OLD_DIGEST_REASON, id);
  }
  assert.notEqual(laning.metrics.netWorth.value, null);
  const table = recapTable(recap, "en");
  assert.equal(table.rows[1]![RECAP_METRICS.findIndex(metric => metric.id === "lastHits") + 1], UNKNOWN_MARK);
});

test("a digest that gives its own reason for a gap keeps that reason", () => {
  const { match } = bundleWithDeaths();
  const digest = syntheticLaneDigest();
  const gap = { ...digest, heroes: digest.heroes.map((hero: any) => ({ ...hero, series_per_min: hero.series_per_min.map((row: any) => ({ ...row, k: null, k_reason: "a death up to this minute has no recorded hero killer" })) })) };
  const laning = buildFocusRecap({ match, digest: gap, heroId: OWN, durationSeconds: SECONDS }).phases.find(phase => phase.id === "laning")!;
  assert.equal(laning.metrics.kills.value, null);
  assert.equal(laning.metrics.kills.reason, "a death up to this minute has no recorded hero killer");
});

test("without a digest, a series or purchase rows the recap says so and does not guess", () => {
  const { match } = bundleWithDeaths();
  const digest = syntheticLaneDigest();
  assert.deepEqual(buildFocusRecap({ match, digest: null, heroId: OWN, durationSeconds: SECONDS }), { state: "unknown", reason: NO_DIGEST_REASON, phases: [] });
  const noSeries = { ...digest, heroes: digest.heroes.map((hero: any) => (hero.id === OWN ? { ...hero, series_per_min: undefined, series_per_min_reason: "no samples" } : hero)) };
  const missing = buildFocusRecap({ match, digest: noSeries, heroId: OWN, durationSeconds: SECONDS });
  assert.equal(missing.state, "unknown");
  assert.equal(missing.reason, "no samples");
  // the lich has no purchase rows at all: the metrics still render, the items are unknown with a reason
  const lich = buildFocusRecap({ match, digest, heroId: "npc_dota_hero_lich", durationSeconds: SECONDS });
  assert.equal(lich.state, "available");
  assert.equal(lich.phases[1]!.items.known, false);
  assert.ok(lich.phases[1]!.items.reason);
  assert.equal(lich.phases[1]!.items.rows.length, 0);
});

test("deaths: this hero only, in time order, damage and heal rows kept, malformed rows left out and counted", () => {
  const bundle = bundleWithDeaths();
  const model = buildFocusDeaths({ match: bundle.match, digest: syntheticLaneDigest(), heroId: OWN });
  assert.equal(model.state, "available");
  assert.deepEqual(model.deaths.map(death => death.time), [700, 1800]);
  const first = model.deaths[0]!;
  assert.equal(first.killer.id, LION);
  assert.equal(first.killer.isHero, true);
  assert.deepEqual(first.hits.map(hit => hit.amount), [300, 120]);
  assert.equal(first.hits[0]!.inflictor, "lion_hex");
  assert.equal(first.heals.length, 1);
  assert.equal(first.skippedRows, 1);
  assert.equal(first.damageTotal.value, 420);
  assert.equal(first.goldLost.value, 210);
  // an index points at the bundle row, so "Open in Playback" and the map pin address the same death
  assert.equal(first.index, 0);
});

test("deaths: an unnamed killer is unknown, a missing gold_lost is a dash with a reason, no damage rows is a dash", () => {
  const bundle = bundleWithDeaths();
  const late = buildFocusDeaths({ match: bundle.match, digest: syntheticLaneDigest(), heroId: OWN }).deaths[1]!;
  assert.equal(late.killer.id, null);
  assert.equal(late.killer.name, null);
  assert.equal(late.goldLost.value, null);
  assert.equal(late.goldLost.reason, GOLD_LOST_REASON);
  assert.equal(late.damageTotal.value, null);
  assert.equal(late.hits.length, 0);
  const table = deathsTable(buildFocusDeaths({ match: bundle.match, digest: null, heroId: OWN }), "en");
  assert.deepEqual(table.rows[1]!.slice(1), [UNKNOWN_MARK, UNKNOWN_MARK, "0", UNKNOWN_MARK]);
});

test("deaths: gold lost falls back to the digest row of the same death and a no-death hero is a real none", () => {
  const bundle = bundleWithDeaths();
  delete bundle.match.deaths[0].gold_lost;
  const digest = { ...syntheticLaneDigest(), deaths: [{ event_ref: "deaths/0", time_s: 700, hero: OWN, gold_lost: 333 }] };
  assert.equal(buildFocusDeaths({ match: bundle.match, digest, heroId: OWN }).deaths[0]!.goldLost.value, 333);
  assert.deepEqual(buildFocusDeaths({ match: bundle.match, digest, heroId: "npc_dota_hero_zeus" }), { state: "none", reason: null, deaths: [] });
  // a replay without a death list is unknown, not "no deaths"
  const noList = buildFocusDeaths({ match: { ...bundle.match, deaths: undefined }, digest, heroId: OWN });
  assert.equal(noList.state, "unknown");
  assert.ok(noList.reason);
});

test("deaths and the recap never throw on hostile or empty input", () => {
  for (const match of [null, undefined, {}, { deaths: "x" }, { deaths: [null, 1, { hero: OWN }] }] as any[]) {
    assert.doesNotThrow(() => buildFocusDeaths({ match, digest: null, heroId: OWN }));
    assert.doesNotThrow(() => buildFocusRecap({ match, digest: {} as any, heroId: OWN, durationSeconds: null }));
    assert.doesNotThrow(() => focusRoster(match, null));
  }
});
