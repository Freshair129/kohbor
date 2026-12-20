import assert from "node:assert/strict";
import test from "node:test";
import {
  ANALYTICS_SECTIONS, MATCH_TABS, PROFILE_VIEWS, buildEventLog, buildGraph, buildKillsTable, buildLeadSeries, buildScopeChip,
  buildScoreboardAt, filterEventLog, heroesForPerspective, isTabOpen, matchPageKeyAction, neighbourMatchId, phasePresets,
} from "../src/analytics/matchPageModel.mjs";
import {
  ANALYTICS_MODULES, DEATH_KILL_MAP, MOVEMENT_HEATMAP, OBJECTIVE_STRIP, TIME_BRUSHED_HEATMAP, VISION_MAP, ADVANTAGE_RIVER,
  createModuleRegistry, runModule, sideShape,
} from "../src/analytics/visualModules.mjs";
import { syntheticMatchSummaryDigest } from "../src/mock/debriefFixture.mjs";

// Synthetic fixtures only. They are source/synthetic evidence for logic, not live-match or owner evidence.

function digestWithSeries({ dropHero = null, gapMinute = null, extra = {} } = {}) {
  const digest = syntheticMatchSummaryDigest();
  digest.meta = { ...digest.meta, duration_s: 2401 };
  digest.heroes = digest.heroes.map((hero, index) => {
    if (hero.id === dropHero) return { ...hero, series_per_min: null, series_per_min_reason: "no per-minute samples for this hero" };
    const rows = [0, 1, 2, 3, 4].map(minute => ({
      minute,
      nw: gapMinute === minute ? null : 600 + minute * 400 + (hero.side === "radiant" ? 100 : 0) + index,
      xp: 100 + minute * 300 + (hero.side === "radiant" ? 50 : 0),
      lvl: 1 + minute,
      ...extra,
    }));
    return { ...hero, series_per_min: rows };
  });
  return digest;
}

test("sections and tabs follow the confirmed order; every match tab is built (Focus opened with UI-040)", () => {
  assert.deepEqual(ANALYTICS_SECTIONS.map(s => s.id), ["home", "matches", "profile", "heroes", "visual-lab"]);
  assert.deepEqual(ANALYTICS_SECTIONS.filter(s => s.built).map(s => s.id), ["matches", "profile"]);
  assert.deepEqual(MATCH_TABS.map(t => t.id), ["overview", "scoreboard", "builds", "lanes", "log", "graphs", "maps", "focus", "performance", "playback"]);
  assert.deepEqual(MATCH_TABS.filter(t => !t.built).map(t => t.id), []);
  assert.deepEqual(MATCH_TABS.map(t => t.digit), ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]);
  assert.deepEqual(PROFILE_VIEWS.filter(v => v.built).map(v => v.id), ["overview", "matches", "heroes", "maps", "trends", "records", "activity", "breakdown"]);
  assert.equal(isTabOpen("playback"), true);
  assert.equal(isTabOpen("builds"), true);
  assert.equal(isTabOpen("lanes"), true);
  assert.equal(isTabOpen("performance"), true);
  assert.equal(isTabOpen("focus"), true);
});

test("digits pick tabs only outside text fields; Alt+arrows move between matches; viewer keys are left alone", () => {
  const key = (k, extra = {}) => matchPageKeyAction({ key: k, target: { tagName: "DIV" }, ...extra });
  assert.deepEqual(key("1"), { type: "tab", id: "overview" });
  assert.deepEqual(key("0"), { type: "tab", id: "playback" });
  assert.deepEqual(key("3"), { type: "tab", id: "builds" });
  assert.deepEqual(key("8"), { type: "tab", id: "focus" });
  assert.equal(matchPageKeyAction({ key: "2", target: { tagName: "TEXTAREA" } }), null);
  assert.equal(matchPageKeyAction({ key: "2", target: { tagName: "INPUT", type: "text" } }), null);
  assert.equal(matchPageKeyAction({ key: "2", target: { tagName: "DIV", isContentEditable: true } }), null);
  assert.deepEqual(matchPageKeyAction({ key: "2", target: { tagName: "INPUT", type: "checkbox" } }), { type: "tab", id: "scoreboard" });
  assert.deepEqual(key("ArrowLeft", { altKey: true }), { type: "match", direction: -1 });
  assert.deepEqual(key("ArrowRight", { altKey: true }), { type: "match", direction: 1 });
  for (const k of ["[", "]", "/", "f", "n", "i", "Escape", "ArrowLeft"]) assert.equal(key(k), null, k);
  assert.equal(key("1", { shiftKey: true }), null);
  assert.equal(key("1", { ctrlKey: true }), null);
});

test("neighbour match has no wrap-around and an unknown current falls back to the first", () => {
  assert.equal(neighbourMatchId(["a", "b", "c"], "b", 1), "c");
  assert.equal(neighbourMatchId(["a", "b", "c"], "c", 1), null);
  assert.equal(neighbourMatchId(["a", "b", "c"], "a", -1), null);
  assert.equal(neighbourMatchId(["a", "b"], "zzz", 1), "a");
  assert.equal(neighbourMatchId([], "a", 1), null);
});

test("phase presets use the 10:00 and 25:00 boundaries and clip to the match", () => {
  const [laning, mid, late] = phasePresets(2401);
  assert.deepEqual(laning.range, { from: 0, to: 600 });
  assert.deepEqual(mid.range, { from: 600, to: 1500 });
  assert.deepEqual(late.range, { from: 1500, to: 2401 });
  const short = phasePresets(700);
  assert.deepEqual(short[1].range, { from: 600, to: 700 });
  assert.equal(short[2].range, null);
  assert.equal(phasePresets(null)[2].range.to, null);
});

test("perspective picks heroes and stays empty while the own hero is unknown", () => {
  const heroes = digestWithSeries().heroes;
  const own = heroes[0].id;
  assert.equal(heroesForPerspective(heroes, "all", null).length, 10);
  assert.deepEqual(heroesForPerspective(heroes, "me", own), [own]);
  assert.equal(heroesForPerspective(heroes, "my_team", own).length, 5);
  assert.equal(heroesForPerspective(heroes, "enemy", own).length, 5);
  assert.deepEqual(heroesForPerspective(heroes, "me", null), []);
});

test("lead is shown for a minute only when all ten heroes have the value", () => {
  const full = buildLeadSeries(digestWithSeries());
  assert.equal(full.state, "available");
  assert.equal(full.nw.length, 5);
  assert.ok(full.nw.every(row => typeof row.lead === "number"));
  const gap = buildLeadSeries(digestWithSeries({ gapMinute: 2 }));
  assert.equal(gap.nw.find(row => row.minute === 2).lead, null);
  assert.equal(gap.nw.find(row => row.minute === 3).lead !== null, true);
  assert.equal(gap.xp.find(row => row.minute === 2).lead !== null, true);
  const missingHero = buildLeadSeries(digestWithSeries({ dropHero: "npc_dota_hero_axe" }));
  assert.ok(missingHero.nw.every(row => row.lead === null));
  const none = buildLeadSeries({ heroes: [] });
  assert.equal(none.state, "unknown");
});

test("event log is chronological, has no invented times and filters by kind and hero", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.deaths.push({ event_ref: "no-time", killer: "npc_dota_hero_axe", victim: "npc_dota_hero_lion" });
  digest.objectives.runes = [{ type: "Bounty", t: 240, by: "npc_dota_hero_axe" }];
  const log = buildEventLog(digest);
  assert.equal(log.withoutTime, 1);
  assert.deepEqual(log.events.map(e => e.time), log.events.map(e => e.time).sort((a, b) => a - b));
  assert.deepEqual([...new Set(log.events.map(e => e.kind))].sort(), ["building", "kill", "roshan", "rune"]);
  assert.equal(filterEventLog(log.events, { kinds: ["roshan"] }).length, 1);
  const byHero = filterEventLog(log.events, { kinds: ["kill"], heroIds: ["npc_dota_hero_axe"] });
  assert.equal(byHero.length, 1);
  assert.equal(buildEventLog({}).deathsKnown, false);
});

test("kills table counts per cell, groups non-hero killers and prints 0 only when deaths are recorded", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.deaths.push({ time_s: 900, killer: "npc_dota_creep_goodguys_melee", killer_kind: "other", victim: "npc_dota_hero_zeus" });
  digest.deaths.push({ time_s: 910, victim: "npc_dota_hero_zeus" });
  const table = buildKillsTable(digest);
  assert.equal(table.state, "available");
  assert.equal(table.other.cells.npc_dota_hero_zeus, 1);
  assert.equal(table.unknown.cells.npc_dota_hero_zeus, 1);
  const axeRow = table.rows.find(row => row.key === "npc_dota_hero_axe");
  assert.equal(axeRow.shaded.npc_dota_hero_lion.count, 1);
  assert.ok(axeRow.shaded.npc_dota_hero_lion.level >= 1);
  const noDeaths = buildKillsTable({ ...syntheticMatchSummaryDigest(), deaths: undefined });
  assert.equal(noDeaths.state, "unknown");
});

test("scoreboard shows samples at the scrubbed time, labels finals and never extrapolates", () => {
  const digest = digestWithSeries();
  const early = buildScoreboardAt(digest, 120);
  assert.equal(early.atEnd, false);
  const row = early.radiant.rows[0];
  assert.equal(row.standard.netWorth.final, false);
  assert.equal(row.standard.netWorth.value, 600 + 2 * 400 + 100);
  assert.equal(row.standard.kda.final, true);
  assert.equal(row.damage.received.value, null);
  assert.match(row.damage.received.reason, /เอนจินรุ่นใหม่/);
  const end = buildScoreboardAt(digest, 2401);
  assert.equal(end.atEnd, true);
  assert.equal(end.radiant.rows[0].standard.kda.final, false);
  assert.equal(end.radiant.totals.kills.value, 15);
  const noSeries = buildScoreboardAt(digestWithSeries({ dropHero: "npc_dota_hero_axe" }), 120);
  assert.equal(noSeries.radiant.rows[0].standard.netWorth.value, null);
  assert.equal(noSeries.radiant.totals.netWorth.value, null);
});

test("graphs leave a gap for a missing minute, report absent fields and show damage received only when present", () => {
  const gap = buildGraph(digestWithSeries({ gapMinute: 2 }), "nw");
  assert.equal(gap.state, "available");
  assert.equal(gap.series[0].points.find(point => point.minute === 2).value, null);
  assert.equal(buildGraph(digestWithSeries(), "dr").state, "missing");
  assert.match(buildGraph(digestWithSeries(), "dr").reason, /ไม่มีในรีเพลย์รุ่นนี้/);
  assert.equal(buildGraph(digestWithSeries({ extra: { dr: 500 } }), "dr").state, "available");
  const partial = buildGraph(digestWithSeries({ dropHero: "npc_dota_hero_axe" }), "nw");
  const axe = partial.series.find(item => item.heroId === "npc_dota_hero_axe");
  assert.equal(axe.known, false);
  assert.equal(axe.points.length, 0);
  assert.ok(axe.reason);
  assert.equal(buildGraph(digestWithSeries(), "win-probability").state, "unknown");
});

function withRustSeries(digest: any, { unknownKills = false }: { unknownKills?: boolean } = {}) {
  // Rows shaped like the Rust digest: lh, dn, k, d per minute with `_reason` beside a null value.
  digest.heroes = digest.heroes.map((hero: any, index: number) => ({
    ...hero,
    series_per_min: hero.series_per_min.map((row: any) => ({
      ...row,
      lh: row.minute * 10 + index, lh_reason: null,
      dn: row.minute, dn_reason: null,
      k: unknownKills && row.minute >= 2 ? null : row.minute, k_reason: unknownKills && row.minute >= 2 ? "a death up to this minute has no recorded hero killer" : null,
      d: Math.floor(row.minute / 2), d_reason: null,
    })),
  }));
  return digest;
}

test("scoreboard reads last hits, denies, kills and deaths as samples at the scrubbed minute; assists stay unknown", () => {
  const digest = withRustSeries(digestWithSeries());
  const row = buildScoreboardAt(digest, 150).radiant.rows[0];
  assert.deepEqual([row.standard.lastHits.value, row.standard.lastHits.final], [20, false]);
  assert.deepEqual([row.standard.denies.value, row.standard.denies.final], [2, false]);
  assert.deepEqual([row.standard.kda.k.value, row.standard.kda.d.value], [2, 1]);
  // Assists are never sampled: a figure the digest holds is a final figure (labelled), an absent one stays unknown.
  assert.equal(row.standard.kda.a.final, true);
  assert.equal(buildScoreboardAt(withRustSeries({ ...digest, heroes: digest.heroes.map((hero: any) => ({ ...hero, final: { ...hero.final, a: null, a_reason: "exact assists are not in the bundle" } })) }), 150).radiant.rows[0].standard.kda.final, false);
  // Digests written before the series extension keep the final figures, labelled final.
  const old = buildScoreboardAt(digestWithSeries(), 150).radiant.rows[0];
  assert.equal(old.standard.lastHits.final, true);
  assert.equal(old.standard.kda.final, true);
});

test("graphs draw the new series, keep an unknown minute as a gap with its reason, and still hide absent fields", () => {
  const digest = withRustSeries(digestWithSeries(), { unknownKills: true });
  const lh = buildGraph(digest, "lh");
  assert.equal(lh.state, "available");
  assert.equal(lh.series[0].points.find(point => point.minute === 3)?.value, 30);
  const kills = buildGraph(digest, "kda");
  assert.equal(kills.series[0].points.find(point => point.minute === 1)?.value, 1);
  assert.equal(kills.series[0].points.find(point => point.minute === 3)?.value, null);
  assert.equal(buildGraph(digest, "deaths").state, "available");
  assert.equal(buildGraph(digest, "hd").state, "missing");
  // A field that exists but is null in every row reports the digest's own reason.
  const none = withRustSeries(digestWithSeries());
  for (const hero of none.heroes) for (const row of hero.series_per_min) { row.k = null; row.k_reason = "death events are missing from the bundle"; }
  const unknown = buildGraph(none, "kda");
  assert.equal(unknown.state, "missing");
  assert.equal(unknown.reason, "death events are missing from the bundle");
});

test("scope chip names matches, patch and hero filter and counts what the filter left out", () => {
  const chip = buildScopeChip({ matchCount: 6, leftOut: 2, patch: "7.42", heroFilter: "Axe" });
  assert.match(chip.text, /6 แมตช์ · 7\.42 · Axe/);
  assert.match(chip.leftOutText, /2/);
  assert.equal(buildScopeChip({ matchCount: 1, patch: null }).text.includes("ไม่ทราบแพตช์"), true);
  assert.equal(buildScopeChip({ matchCount: 1, patch: "7.42" }).leftOutText, null);
});

// --- visual modules -------------------------------------------------------------------------------------------

const calibration = { size: 100, a: 0.01, b: 50, c: -0.01, d: 50 };
function hero(id, team, count, x = 0, y = 0) {
  return { id, team, pos: Array.from({ length: count }, (_, i) => [x + i, y]), alive: Array.from({ length: count }, () => 1) };
}
function bundleData(extra = {}) {
  const heroes = [hero("npc_dota_hero_axe", 2, 40), hero("npc_dota_hero_lion", 3, 40, 100, 100)];
  return {
    match: { t0: 0, heroes, deaths: [{ hero: "npc_dota_hero_axe", t: 10, killer: "npc_dota_hero_lion" }, { hero: "npc_dota_hero_lion", t: 20, killer: "npc_dota_hero_axe" }] },
    world: { qu: 2, tracks: [{ k: "ward", team: 2, t0: 10, t1: 400, n: "ward_observer", p: [[0], [100], [-100]] }, { k: "ward", team: 3, t0: 50, t1: 100, p: [[0], [-300], [300]] }] },
    calibration, patch: "7.42", digest: digestWithSeries(), durationSeconds: 2401, ownHeroId: "npc_dota_hero_axe",
    ...extra,
  };
}

test("the registry refuses a module without a legend or a table and registers the six phase-1 modules", () => {
  assert.deepEqual(ANALYTICS_MODULES.list().map(m => m.id).sort(), ["advantage-river", "death-kill-map", "movement-heatmap", "objective-strip", "time-brushed-heatmap", "vision-map"]);
  const registry = createModuleRegistry();
  const base = { ...MOVEMENT_HEATMAP, id: "x" };
  assert.equal(registry.register({ ...base, legend: undefined }).ok, false);
  assert.equal(registry.register({ ...base, table: undefined }).ok, false);
  assert.equal(registry.register({ ...base, minSample: undefined }).ok, false);
  assert.equal(registry.register({ ...base, scope: "galaxy" }).ok, false);
  assert.equal(registry.register(base).ok, true);
  assert.equal(registry.register(base).ok, false);
  for (const def of ANALYTICS_MODULES.list()) assert.equal(def.source, "replay_file");
});

test("a module with a missing field or a too-small sample says why and draws nothing", () => {
  const noCal = runModule(MOVEMENT_HEATMAP, bundleData({ calibration: null }));
  assert.equal(noCal.state, "missing_field");
  assert.equal(noCal.model, null);
  const noPos = runModule(MOVEMENT_HEATMAP, bundleData({ match: { t0: 0, heroes: [{ id: "npc_dota_hero_axe", team: 2 }] } }));
  assert.equal(noPos.state, "missing_field");
  const tiny = runModule(MOVEMENT_HEATMAP, bundleData(), { heroIds: ["npc_dota_hero_axe"], range: [0, 5] });
  assert.equal(tiny.state, "small_sample");
  assert.match(tiny.reason, /sample too small/);
  const ok = runModule(MOVEMENT_HEATMAP, bundleData(), { heroIds: ["npc_dota_hero_axe"] });
  assert.equal(ok.state, "ok");
  assert.ok(MOVEMENT_HEATMAP.draw(ok.model).length > 0);
  assert.ok(MOVEMENT_HEATMAP.legend(ok.model).length > 0);
  assert.ok(MOVEMENT_HEATMAP.table(ok.model).rows.length > 0);
  assert.equal(runModule(TIME_BRUSHED_HEATMAP, bundleData()).state, "missing_field");
  assert.equal(runModule(TIME_BRUSHED_HEATMAP, bundleData(), { range: [0, 30] }).state, "ok");
});

test("side flip is off by default and moves only Dire samples when on", () => {
  const data = bundleData();
  const off = runModule(MOVEMENT_HEATMAP, data, { heroIds: ["npc_dota_hero_lion"] });
  const on = runModule(MOVEMENT_HEATMAP, data, { heroIds: ["npc_dota_hero_lion"], flip: true });
  assert.equal(off.model.flip, false);
  assert.notDeepEqual(off.model.cells.map(c => [c.x, c.y]), on.model.cells.map(c => [c.x, c.y]));
  const radiantOff = runModule(MOVEMENT_HEATMAP, data, { heroIds: ["npc_dota_hero_axe"] });
  const radiantOn = runModule(MOVEMENT_HEATMAP, data, { heroIds: ["npc_dota_hero_axe"], flip: true });
  assert.deepEqual(radiantOff.model.cells, radiantOn.model.cells);
});

test("death and kill map pins every recorded death with side shapes and without hero colours", () => {
  const result = runModule(DEATH_KILL_MAP, bundleData());
  assert.equal(result.state, "ok");
  const shapes = DEATH_KILL_MAP.draw(result.model).map(p => p.shape).sort();
  assert.deepEqual(shapes, ["diamond", "ring"]);
  assert.ok(DEATH_KILL_MAP.draw(result.model).every(p => p.hue === "death"));
  const unknownOwn = runModule(DEATH_KILL_MAP, bundleData({ ownHeroId: null }));
  assert.deepEqual(DEATH_KILL_MAP.draw(unknownOwn.model).map(p => p.shape), ["square", "square"]);
  assert.equal(sideShape(2, 3), "diamond");
  assert.equal(runModule(DEATH_KILL_MAP, bundleData({ match: { t0: 0, heroes: [hero("npc_dota_hero_axe", 2, 5)] } })).state, "missing_field");
});

test("vision map draws wards without a type and with lifetime, and refuses without world tracks", () => {
  const result = runModule(VISION_MAP, bundleData());
  assert.equal(result.state, "ok");
  assert.equal(result.model.wards.length, 2);
  assert.ok(result.model.wards.every(ward => !("type" in ward)));
  assert.equal(result.model.wards[0].lifetime, 390);
  assert.equal(runModule(VISION_MAP, bundleData(), { range: [60, 80] }).model.wards.length, 2);
  assert.equal(runModule(VISION_MAP, bundleData(), { range: [500, 600] }).state, "small_sample");
  assert.equal(runModule(VISION_MAP, bundleData({ world: {} })).state, "missing_field");
});

test("objective strip and advantage river build from the digest and refuse when the field is absent", () => {
  const strip = runModule(OBJECTIVE_STRIP, bundleData());
  assert.equal(strip.state, "ok");
  assert.deepEqual(strip.model.marks.map(m => m.kind).sort(), ["building", "building", "roshan"]);
  assert.equal(strip.model.marks.length, 3);
  assert.equal(runModule(OBJECTIVE_STRIP, bundleData({ digest: {} })).state, "missing_field");
  const river = runModule(ADVANTAGE_RIVER, bundleData());
  assert.equal(river.state, "ok");
  assert.ok(ADVANTAGE_RIVER.draw(river.model).some(p => p.shape === "poly"));
  assert.equal(runModule(ADVANTAGE_RIVER, bundleData({ digest: { heroes: [] } })).state, "missing_field");
  assert.equal(runModule(ADVANTAGE_RIVER, bundleData({ digest: digestWithSeries({ dropHero: "npc_dota_hero_axe" }) })).state, "missing_field");
});
