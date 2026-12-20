import assert from "node:assert/strict";
import test from "node:test";
import { PROFILE_VIEWS } from "../src/analytics/matchPageModel.mjs";
import {
  DURATION_EDGES_S, FAVOURITE_HERO_COUNT, MOVING_AVERAGE_WINDOW, RECENT_FORM_COUNT, TRENDS_METRICS,
  breakdownDigestCandidates, buildProfileBreakdown, buildProfileOverview, buildProfileTrends, tally, trendsDigestCandidates,
} from "../src/analytics/profileSummaryModel.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { AXE, LION, P_D, P_E, ZONE, digestWith, prow } from "./fixtures/profileViewsFixture.mjs";

// Synthetic fixtures only (source evidence for AC-UI-046 to AC-UI-048); nothing here reads a real replay, a log or a vault.
const SPARK = "npc_dota_hero_spectre";
const CM = "npc_dota_hero_crystal_maiden";
const day = (n: number, hour = 10) => `2026-12-${String(n).padStart(2, "0")}T${String(hour).padStart(2, "0")}:00:00Z`;
const digestsOf = (rows: any[], make: (row: any, i: number) => any = () => ({})) => Object.fromEntries(rows.map((row, i) => [row.matchId, digestWith(row, make(row, i))]));
const sum = (cells: any[]) => cells.reduce((total, cell) => total + cell.matches, 0);

test("the three views are open on the Profile bar (UI-028 amended 2026-12-20)", () => {
  assert.deepEqual(PROFILE_VIEWS.filter(v => v.built).map(v => v.id), ["overview", "matches", "heroes", "maps", "trends", "records", "activity", "breakdown"]);
  assert.deepEqual(PROFILE_VIEWS.filter(v => !v.built).map(v => v.id), []);
});

test("the owner's values are the ones signed on 2026-12-20", () => {
  assert.equal(RECENT_FORM_COUNT, 10);
  assert.equal(FAVOURITE_HERO_COUNT, 3);
  assert.equal(MOVING_AVERAGE_WINDOW, 5);
  assert.deepEqual([...DURATION_EDGES_S], [1800, 2700]);
  assert.deepEqual(TRENDS_METRICS.map((m: any) => m.id), ["netWorth", "lastHits", "kills", "deaths", "assists", "heroDamage"]);
});

test("tally: the win rate counts known results only and an unknown result is never a loss", () => {
  const result = tally([{ result: "win" }, { result: "win" }, { result: "loss" }, { result: null }]);
  assert.deepEqual([result.matches, result.wins, result.losses, result.unknownResult, result.knownResults], [4, 2, 1, 1, 3]);
  assert.equal(result.winRate, 2 / 3);
  assert.equal(tally([{ result: null }]).winRate, null);
  assert.equal(tally([]).winRate, null);
});

// ---------------------------------------------------------------- UI-046 Overview

test("Overview: zero matches is the empty state with a chip that says 0", () => {
  const model = buildProfileOverview({ rows: [] });
  assert.equal(model.state, "empty");
  assert.match(model.chip.textEn, /^0 matches/);
  assert.equal(model.totals.matches, 0);
  assert.equal(model.totals.winRate, null);
  assert.deepEqual(model.favourites.heroes, []);
  assert.deepEqual(model.form.items, []);
});

test("Overview: one match gives one favourite hero and a one-match form, with no minimum", () => {
  const model = buildProfileOverview({ rows: [prow("a", { result: "win" })] });
  assert.equal(model.state, "ready");
  assert.equal(model.totals.matches, 1);
  assert.equal(model.totals.winRate, 1);
  assert.deepEqual(model.favourites.heroes.map((h: any) => h.heroId), [AXE]);
  assert.equal(model.form.shown, 1);
});

test("Overview: totals, wins, losses and unknown results are right and the win rate counts known results only", () => {
  const rows = [prow("a", { result: "win" }), prow("b", { result: "win" }), prow("c", { result: "loss" }), prow("d", { result: null }), prow("e", { result: null })];
  const { totals } = buildProfileOverview({ rows });
  assert.deepEqual([totals.matches, totals.wins, totals.losses, totals.unknownResult, totals.knownResults], [5, 2, 1, 2, 3]);
  assert.equal(totals.winRate, 2 / 3);
});

test("Overview: the favourite heroes are the three with most matches, each with its known wins and losses", () => {
  const rows = [
    ...[1, 2, 3, 4].map(i => prow(`axe${i}`, { hero: AXE, date: day(i), result: i < 4 ? "win" : "loss" })),
    ...[1, 2, 3].map(i => prow(`lion${i}`, { hero: LION, date: day(10 + i), result: "loss" })),
    ...[1, 2].map(i => prow(`spark${i}`, { hero: SPARK, date: day(20 + i), result: null })),
    prow("cm1", { hero: CM, date: day(25), result: "win" }),
  ];
  const { favourites } = buildProfileOverview({ rows });
  assert.deepEqual(favourites.heroes.map((h: any) => h.heroId), [AXE, LION, SPARK]);
  assert.equal(favourites.heroesTotal, 4);
  const axe = favourites.heroes[0];
  assert.deepEqual([axe.matches, axe.wins, axe.losses, axe.unknownResult], [4, 3, 1, 0]);
  assert.equal(favourites.heroes[2].winRate, null);
});

test("Overview: a tie for the third place goes to the hero of the newest match", () => {
  const rows = [
    prow("a1", { hero: AXE, date: day(1) }), prow("a2", { hero: AXE, date: day(2) }), prow("a3", { hero: AXE, date: day(3) }),
    prow("l1", { hero: LION, date: day(4) }), prow("l2", { hero: LION, date: day(5) }),
    prow("s1", { hero: SPARK, date: day(6) }), prow("s2", { hero: SPARK, date: day(7) }),
    prow("c1", { hero: CM, date: day(15) }), prow("c2", { hero: CM, date: day(16) }),
  ];
  const { favourites } = buildProfileOverview({ rows });
  assert.deepEqual(favourites.heroes.map((h: any) => h.heroId), [AXE, CM, SPARK]);
});

test("Overview: fewer than three heroes lists only those; a match without a hero is counted as left out of that block", () => {
  const rows = [prow("a", { hero: AXE }), prow("u", { hero: null }), prow("b", { hero: AXE })];
  const { favourites, totals } = buildProfileOverview({ rows });
  assert.deepEqual(favourites.heroes.map((h: any) => h.heroId), [AXE]);
  assert.equal(favourites.leftOutNoHero, 1);
  assert.equal(typeof favourites.reason, "string");
  assert.equal(totals.matches, 3);
});

test("Overview: the recent form is the ten newest dated matches, newest first, with the count behind it", () => {
  const rows = Array.from({ length: 12 }, (_v, i) => prow(`m${i + 1}`, { date: day(i + 1), result: i % 2 === 0 ? "win" : "loss" }));
  const { form } = buildProfileOverview({ rows });
  assert.equal(form.shown, 10);
  assert.deepEqual(form.items.map((item: any) => item.matchId), ["m12", "m11", "m10", "m9", "m8", "m7", "m6", "m5", "m4", "m3"]);
  assert.equal(form.wins + form.losses, form.knownResults);
  assert.equal(form.knownResults, 10);
  assert.equal(form.wins, 5);
});

test("Overview: fewer than ten matches shows them all; a match without a date is left out of the form and counted", () => {
  const rows = [prow("a", { date: day(1) }), prow("n", { date: null }), prow("b", { date: day(2), result: null })];
  const { form, totals } = buildProfileOverview({ rows });
  assert.deepEqual(form.items.map((item: any) => item.matchId), ["b", "a"]);
  assert.equal(form.leftOutNoDate, 1);
  assert.equal(form.unknownResult, 1);
  assert.equal(form.items[0].result, null);
  assert.equal(totals.matches, 3);
});

test("Overview: two patches are named in the scope, and a chosen patch or hero leaves the others out and counts them", () => {
  const rows = [prow("e1", { patch: P_E }), prow("e2", { patch: P_E, hero: LION }), prow("d1", { patch: P_D }), prow("u1", { patch: null })];
  const all = buildProfileOverview({ rows });
  assert.deepEqual(all.patchesInside, [P_D, P_E]);
  assert.equal(all.unknownPatch, 1);
  assert.equal(all.totals.matches, 4);
  assert.match(all.chip.textEn, /all patches/);
  const patch = buildProfileOverview({ rows, patch: P_E });
  assert.equal(patch.totals.matches, 2);
  assert.deepEqual(patch.patchesInside, [P_E]);
  assert.equal(patch.scope.filteredOut, 2);
  const hero = buildProfileOverview({ rows, heroId: LION });
  assert.equal(hero.totals.matches, 1);
  assert.equal(hero.scope.filteredOut, 3);
});

test("Overview: no match is counted twice and nothing reads a digest", () => {
  const rows = [prow("a"), prow("a"), prow("b")];
  assert.equal(buildProfileOverview({ rows }).totals.matches, 2);
});

// ---------------------------------------------------------------- UI-047 Trends

const five = (patch = P_E) => Array.from({ length: 5 }, (_v, i) => prow(`t${i + 1}`, { date: day(i + 1), patch }));

test("Trends: zero matches has no digest to read and says so", () => {
  const model = buildProfileTrends({ rows: [], digests: {} });
  assert.equal(model.state, "no_digest");
  assert.deepEqual(model.series, {});
});

test("Trends: one match is one point and no average, with the reason", () => {
  const rows = [prow("a", { date: day(1) })];
  const model = buildProfileTrends({ rows, digests: digestsOf(rows, () => ({ nw: 12345 })) });
  assert.equal(model.state, "ready");
  const nw = model.series.netWorth;
  assert.equal(nw.drawn, 1);
  assert.equal(nw.points[0].value, 12345);
  assert.equal(nw.points[0].average, null);
  assert.equal(typeof nw.averageReason, "string");
});

test("Trends: four matches draw four points and no average; five matches draw the average at the fifth point only", () => {
  const rows = five();
  const four = buildProfileTrends({ rows: rows.slice(0, 4), digests: digestsOf(rows.slice(0, 4), (_r, i) => ({ lh: 100 + i })) });
  assert.equal(four.series.lastHits.drawn, 4);
  assert.ok(four.series.lastHits.points.every((p: any) => p.average === null));
  assert.notEqual(four.series.lastHits.averageReason, null);
  const model = buildProfileTrends({ rows, digests: digestsOf(rows, (_r, i) => ({ lh: 100 + i * 10 })) });
  const points = model.series.lastHits.points;
  assert.deepEqual(points.map((p: any) => p.average), [null, null, null, null, 120]);
  assert.equal(model.series.lastHits.averageReason, null);
});

test("Trends: every point equals the digest value and the average equals the mean of the five values behind it", () => {
  const rows = Array.from({ length: 8 }, (_v, i) => prow(`t${i + 1}`, { date: day(i + 1) }));
  const values = [3, 9, 4, 1, 7, 8, 2, 6];
  const model = buildProfileTrends({ rows, digests: digestsOf(rows, (_r, i) => ({ k: values[i] })) });
  const points = model.series.kills.points;
  assert.deepEqual(points.map((p: any) => p.value), values);
  for (let i = 4; i < 8; i += 1) assert.equal(points[i].average, values.slice(i - 4, i + 1).reduce((a, b) => a + b, 0) / 5);
});

test("Trends: the points follow the match date, not the order of the rows, and two matches on one date keep a stable order", () => {
  const rows = [prow("late", { date: day(9) }), prow("early", { date: day(2) }), prow("tieB", { date: day(5) }), prow("tieA", { date: day(5) })];
  const model = buildProfileTrends({ rows, digests: digestsOf(rows) });
  assert.deepEqual(model.series.netWorth.points.map((p: any) => p.matchId), ["early", "tieA", "tieB", "late"]);
  assert.deepEqual(model.series.netWorth.range, { from: Date.parse(day(2)), to: Date.parse(day(9)) });
});

test("Trends: a digest missing one value leaves that match out of that value only, counted, never drawn as zero", () => {
  const rows = five();
  const model = buildProfileTrends({ rows, digests: digestsOf(rows, (_r, i) => (i === 2 ? { d: null } : {})) });
  assert.equal(model.series.deaths.drawn, 4);
  assert.equal(model.series.deaths.unknown, 1);
  assert.equal(model.series.deaths.points.some((p: any) => p.matchId === "t3"), false);
  assert.equal(model.series.netWorth.drawn, 5);
  assert.equal(model.series.kills.unknown, 0);
});

test("Trends: the average of a value with a gap is the mean of the last five drawn points", () => {
  const rows = Array.from({ length: 6 }, (_v, i) => prow(`t${i + 1}`, { date: day(i + 1) }));
  const model = buildProfileTrends({ rows, digests: digestsOf(rows, (_r, i) => ({ a: i === 1 ? null : i + 1 })) });
  const points = model.series.assists.points;
  assert.deepEqual(points.map((p: any) => p.value), [1, 3, 4, 5, 6]);
  assert.equal(points[4].average, (1 + 3 + 4 + 5 + 6) / 5);
});

test("Trends: a match without a date is left out and counted; a match without a digest is left out and counted", () => {
  const rows = [prow("a", { date: day(1) }), prow("n", { date: null }), prow("x", { date: day(3) }), prow("r", { date: day(4), state: "queued" })];
  const digests = { ...digestsOf([rows[0], rows[1], rows[3]]), x: null };
  const model = buildProfileTrends({ rows, digests });
  assert.deepEqual(model.series.netWorth.points.map((p: any) => p.matchId), ["a"]);
  assert.equal(model.leftOut.length, 3);
  assert.equal(model.series.netWorth.leftOut, 3);
  assert.ok(model.leftOut.every((item: any) => typeof item.reason === "string"));
});

test("Trends: mixed and unknown patches are refused by name; a chosen patch is accepted", () => {
  const rows = [prow("e", { patch: P_E }), prow("d", { patch: P_D })];
  const mixed = buildProfileTrends({ rows, digests: digestsOf(rows) });
  assert.equal(mixed.state, "mixed_patch");
  assert.match(mixed.reason ?? "", /7\.37d, 7\.37e/);
  assert.deepEqual(mixed.series, {});
  const chosen = buildProfileTrends({ rows, digests: digestsOf(rows), patch: P_E });
  assert.equal(chosen.state, "ready");
  assert.equal(chosen.series.netWorth.drawn, 1);
  assert.equal(chosen.scope.filteredOut, 1);
  const unknown = buildProfileTrends({ rows: [prow("u", { patch: null })], digests: {} });
  assert.equal(unknown.state, "unknown_patch");
});

test("Trends: a hero filter narrows the points and counts the rest", () => {
  const rows = [prow("a", { hero: AXE, date: day(1) }), prow("l", { hero: LION, date: day(2) })];
  const model = buildProfileTrends({ rows, digests: digestsOf(rows), heroId: LION });
  assert.deepEqual(model.series.netWorth.points.map((p: any) => p.matchId), ["l"]);
  assert.equal(model.scope.filteredOut, 1);
});

test("Trends: a digest still being read is loading with its progress, and nothing is drawn", () => {
  const rows = five();
  const model = buildProfileTrends({ rows, digests: { t1: digestWith(rows[0]) } });
  assert.equal(model.state, "loading");
  assert.deepEqual(model.progress, { read: 1, total: 5 });
  assert.deepEqual(model.series, {});
  assert.deepEqual(trendsDigestCandidates({ rows }).sort(), ["t1", "t2", "t3", "t4", "t5"]);
});

// ---------------------------------------------------------------- UI-048 Breakdown

test("Breakdown: zero matches is the empty state", () => {
  const model = buildProfileBreakdown({ rows: [], digests: {}, offsetMinutes: ZONE });
  assert.equal(model.state, "empty");
  assert.deepEqual(model.splits, []);
  assert.equal(model.notAvailable.length, 2);
});

test("Breakdown: each split's rows plus its unknown row sum to the matches in scope", () => {
  const rows = [
    prow("a", { date: day(1), result: "win", durationS: 1500 }), prow("b", { date: day(2), result: "loss", durationS: 2100 }),
    prow("c", { date: day(3), result: null, durationS: 3000 }), prow("d", { date: null, result: "win", durationS: null }),
    prow("e", { date: day(5), result: "loss", durationS: 2400, hero: null }), prow("f", { date: day(6), result: "win", state: "queued" }),
  ];
  const digests = { a: digestWith(rows[0], { side: "radiant", mode: 22 }), b: digestWith(rows[1], { side: "dire", mode: 23 }), c: digestWith(rows[2], { side: "dire", mode: null }), d: digestWith(rows[3]), e: digestWith(rows[4]) };
  const model = buildProfileBreakdown({ rows, digests, offsetMinutes: ZONE });
  assert.equal(model.state, "ready");
  assert.equal(model.total, 6);
  assert.deepEqual(model.splits.map((s: any) => s.id), ["side", "mode", "duration", "weekday"]);
  for (const split of model.splits) assert.equal(sum(split.rows) + split.unknown.matches, 6, split.id);
});

test("Breakdown: wins, losses and unknown results are right in a row and the win rate counts known results only", () => {
  const rows = [prow("a", { result: "win" }), prow("b", { result: "win" }), prow("c", { result: "loss" }), prow("d", { result: null })];
  const model = buildProfileBreakdown({ rows, digests: digestsOf(rows, () => ({ side: "radiant" })), offsetMinutes: ZONE });
  const radiant = model.splits.find((s: any) => s.id === "side").rows.find((r: any) => r.key === "radiant");
  assert.deepEqual([radiant.matches, radiant.wins, radiant.losses, radiant.unknownResult], [4, 2, 1, 1]);
  assert.equal(radiant.winRate, 2 / 3);
  const dire = model.splits.find((s: any) => s.id === "side").rows.find((r: any) => r.key === "dire");
  assert.equal(dire.matches, 0);
  assert.equal(dire.winRate, null);
});

test("Breakdown: the side comes from the own hero in the digest; an unknown hero or a digest without it is unknown", () => {
  const rows = [prow("a", { hero: AXE }), prow("b", { hero: null }), prow("c", { hero: LION })];
  const digests = { a: digestWith(rows[0], { side: "dire" }), b: digestWith(rows[1]), c: digestWith(rows[0], { side: "radiant" }) };
  const side = buildProfileBreakdown({ rows, digests, offsetMinutes: ZONE }).splits.find((s: any) => s.id === "side");
  assert.equal(side.rows.find((r: any) => r.key === "dire").matches, 1);
  assert.equal(side.rows.find((r: any) => r.key === "radiant").matches, 0);
  assert.equal(side.unknown.matches, 2);
  assert.equal(typeof side.unknown.reason, "string");
});

test("Breakdown: the game mode is the one recorded in the digest, most matches first, and a digest without it is unknown", () => {
  const rows = [prow("a"), prow("b"), prow("c"), prow("d")];
  const digests = { a: digestWith(rows[0], { mode: 23 }), b: digestWith(rows[1], { mode: 22 }), c: digestWith(rows[2], { mode: 22 }), d: digestWith(rows[3], { mode: null }) };
  const mode = buildProfileBreakdown({ rows, digests, offsetMinutes: ZONE }).splits.find((s: any) => s.id === "mode");
  assert.deepEqual(mode.rows.map((r: any) => [r.key, r.matches]), [[22, 2], [23, 1]]);
  assert.equal(mode.unknown.matches, 1);
  assert.equal(mode.rows[0].mode, 22);
});

test("Breakdown: the duration rows use the edges at 30 and 45 minutes", () => {
  const rows = [1799, 1800, 2699, 2700, 5000, null].map((durationS, i) => prow(`m${i}`, { durationS }));
  const duration = buildProfileBreakdown({ rows, digests: digestsOf(rows), offsetMinutes: ZONE }).splits.find((s: any) => s.id === "duration");
  assert.deepEqual(duration.rows.map((r: any) => [r.key, r.matches]), [["short", 1], ["mid", 2], ["long", 2]]);
  assert.equal(duration.unknown.matches, 1);
});

test("Breakdown: the weekday follows the PC's local time zone, around local midnight", () => {
  const rows = [
    prow("tueLate", { date: "2026-12-01T16:59:59Z" }), prow("wedFirst", { date: "2026-12-01T17:00:00Z" }), prow("sun", { date: "2026-12-06T10:00:00Z" }), prow("mon", { date: "2026-12-07T10:00:00Z" }), prow("n", { date: null }),
  ];
  const weekday = (offset: number) => buildProfileBreakdown({ rows, digests: digestsOf(rows), offsetMinutes: offset }).splits.find((s: any) => s.id === "weekday");
  const local = weekday(420);
  const count = (split: any, key: string) => split.rows.find((r: any) => r.key === key).matches;
  assert.equal(count(local, "tue"), 1);
  assert.equal(count(local, "wed"), 1);
  assert.equal(count(local, "sun"), 1);
  assert.equal(count(local, "mon"), 1);
  assert.equal(local.unknown.matches, 1);
  assert.equal(count(weekday(0), "tue"), 2);
  assert.equal(local.rows.length, 7);
});

test("Breakdown: no row is hidden for having few matches", () => {
  const rows = [prow("a")];
  const model = buildProfileBreakdown({ rows, digests: digestsOf(rows), offsetMinutes: ZONE });
  const by = Object.fromEntries(model.splits.map((s: any) => [s.id, s.rows.length]));
  assert.deepEqual([by.side, by.duration, by.weekday], [2, 3, 7]);
});

test("Breakdown: role and lane are listed as not available with the reason, and nothing is computed for them", () => {
  const model = buildProfileBreakdown({ rows: [prow("a")], digests: digestsOf([prow("a")]), offsetMinutes: ZONE });
  assert.deepEqual(model.notAvailable.map((item: any) => item.id), ["role", "lane"]);
  assert.ok(model.notAvailable.every((item: any) => /replay file/i.test(item.reasonEn)));
  assert.equal(model.splits.some((s: any) => s.id === "role" || s.id === "lane"), false);
});

test("Breakdown: digests still being read leave side and mode loading, while duration and weekday are ready at once", () => {
  const rows = [prow("a"), prow("b"), prow("c", { state: "queued" })];
  const model = buildProfileBreakdown({ rows, digests: { a: digestWith(rows[0]) }, offsetMinutes: ZONE });
  assert.deepEqual(model.progress, { read: 1, total: 2 });
  assert.deepEqual(model.splits.map((s: any) => [s.id, s.state]), [["side", "loading"], ["mode", "loading"], ["duration", "ready"], ["weekday", "ready"]]);
  assert.equal(sum(model.splits.find((s: any) => s.id === "duration").rows), 3);
  assert.deepEqual(breakdownDigestCandidates({ rows }).sort(), ["a", "b"]);
});

test("Breakdown: two patches span one view and are named; a chosen patch or hero leaves the others out and counts them", () => {
  const rows = [prow("e", { patch: P_E }), prow("d", { patch: P_D, hero: LION }), prow("u", { patch: null })];
  const all = buildProfileBreakdown({ rows, digests: digestsOf(rows), offsetMinutes: ZONE });
  assert.equal(all.total, 3);
  assert.deepEqual(all.patchesInside, [P_D, P_E]);
  const one = buildProfileBreakdown({ rows, digests: digestsOf(rows), patch: P_D, offsetMinutes: ZONE });
  assert.equal(one.total, 1);
  assert.equal(one.scope.filteredOut, 2);
  assert.equal(buildProfileBreakdown({ rows, digests: digestsOf(rows), heroId: AXE, offsetMinutes: ZONE }).total, 2);
});

test("Breakdown: a digest that could not be read puts the match in the unknown row of side and mode, never in a guessed one", () => {
  const rows = [prow("a"), prow("b")];
  const model = buildProfileBreakdown({ rows, digests: { a: digestWith(rows[0]), b: null }, offsetMinutes: ZONE });
  const side = model.splits.find((s: any) => s.id === "side");
  assert.equal(side.unknown.matches, 1);
  assert.deepEqual(side.unknown.matchIds, ["b"]);
});
