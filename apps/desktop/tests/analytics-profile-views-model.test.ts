import assert from "node:assert/strict";
import test from "node:test";
import { PROFILE_VIEWS } from "../src/analytics/matchPageModel.mjs";
import {
  HEROES_METRICS, RECORD_METRICS, activityDayMatches, buildProfileActivity, buildProfileHeroes, buildProfileMatches, buildProfileRecords, profileDigestCandidates,
} from "../src/analytics/profileViewsModel.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { AXE, LION, P_D, P_E, ZONE, digestFor, prow } from "./fixtures/profileViewsFixture.mjs";

// Synthetic fixtures only (source evidence for AC-UI-041 to AC-UI-044); nothing here reads a real replay, a log or a vault.
const digestsOf = (rows: any[], values: (row: any, i: number) => any = () => ({})) => Object.fromEntries(rows.map((row, i) => [row.matchId, digestFor(row, values(row, i))]));
const hero = (model: any, id: string) => model.heroes.find((item: any) => item.heroId === id);
const record = (model: any, id: string) => model.records.find((item: any) => item.id === id);

test("the four views are open on the Profile bar; Overview, Trends and Breakdown stay closed (UI-028)", () => {
  assert.deepEqual(PROFILE_VIEWS.filter(v => v.built).map(v => v.id), ["matches", "heroes", "maps", "records", "activity"]);
  assert.deepEqual(PROFILE_VIEWS.filter(v => !v.built).map(v => v.id), ["overview", "trends", "breakdown"]);
});

test("Heroes and Records use only the metrics of the Performance tab; GPM and XPM are not added", () => {
  assert.deepEqual(HEROES_METRICS.map((m: any) => m.id), ["netWorth", "lastHits", "kills", "deaths", "assists"]);
  assert.deepEqual(RECORD_METRICS.map((m: any) => m.id), ["netWorth", "lastHits", "kills", "deaths", "assists", "heroDamage"]);
});

// ---------------------------------------------------------------- UI-041 Matches

test("Matches: zero matches gives the empty state and a chip that says 0", () => {
  const model = buildProfileMatches({ rows: [] });
  assert.equal(model.state, "empty");
  assert.deepEqual(model.matchIds, []);
  assert.match(model.chip.textEn, /^0 matches/);
});

test("Matches: one and many rows, newest first, undated last, and no match is listed twice", () => {
  const rows = [prow("a", { date: "2026-12-01T10:00:00Z" }), prow("b", { date: "2026-12-03T10:00:00Z" }), prow("n", { date: null }), prow("c", { date: "2026-12-02T10:00:00Z" }), prow("b", { date: "2026-12-03T10:00:00Z" })];
  const model = buildProfileMatches({ rows });
  assert.equal(model.state, "ready");
  assert.deepEqual(model.matchIds, ["b", "c", "a", "n"]);
  assert.equal(model.count, 4);
  assert.equal(buildProfileMatches({ rows: [rows[0]] }).count, 1);
});

test("Matches: an unknown hero, result, duration or date is null with a reason, never zero or a default", () => {
  const model = buildProfileMatches({ rows: [prow("u", { hero: null, result: null, durationS: null, date: null })] });
  const row = model.rows[0];
  assert.equal(row.ownHero, null);
  assert.equal(row.result, null);
  assert.equal(row.durationS, null);
  assert.equal(row.dateMs, null);
  for (const key of ["heroReason", "resultReason", "durationReason", "dateReason"]) assert.equal(typeof row[key], "string", key);
});

test("Matches: two patches are listed and the scope chip says all patches; a chosen patch leaves the other out and counts it", () => {
  const rows = [prow("e1", { patch: P_E }), prow("e2", { patch: P_E }), prow("d1", { patch: P_D })];
  const all = buildProfileMatches({ rows });
  assert.equal(all.count, 3);
  assert.deepEqual(all.patches, [P_D, P_E]);
  assert.match(all.chip.textEn, /all patches/);
  const one = buildProfileMatches({ rows, patch: P_E });
  assert.deepEqual(one.matchIds.sort(), ["e1", "e2"]);
  assert.equal(one.scope.filteredOut, 1);
  assert.equal(one.chip.leftOut, 1);
  assert.match(one.chip.textEn, /7\.37e/);
});

test("Matches: a hero filter keeps one hero and counts the rest as left out", () => {
  const rows = [prow("a", { hero: AXE }), prow("b", { hero: LION }), prow("c", { hero: null })];
  const model = buildProfileMatches({ rows, heroId: AXE });
  assert.deepEqual(model.matchIds, ["a"]);
  assert.equal(model.scope.filteredOut, 2);
  assert.match(model.chip.textEn, /axe/i);
});

// ---------------------------------------------------------------- UI-042 Heroes

test("Heroes: mixed patches are refused by naming the patches and no figure is shown", () => {
  const rows = [prow("e", { patch: P_E }), prow("d", { patch: P_D })];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows) });
  assert.equal(model.state, "mixed_patch");
  assert.deepEqual(model.patches, [P_D, P_E]);
  assert.deepEqual(model.heroes, []);
  assert.match(model.reason, /7\.37d/);
  assert.match(model.reason, /7\.37e/);
});

test("Heroes: choosing a patch opens the view and counts the matches of the other patch as left out of the scope", () => {
  const rows = [prow("e", { patch: P_E }), prow("d", { patch: P_D })];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows), patch: P_E });
  assert.equal(model.state, "ready");
  assert.equal(model.patch, P_E);
  assert.equal(model.scope.filteredOut, 1);
  assert.equal(hero(model, AXE).matches, 1);
});

test("Heroes: when every row has an unknown patch the view is refused and says so", () => {
  const rows = [prow("x", { patch: null })];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows) });
  assert.equal(model.state, "unknown_patch");
  assert.deepEqual(model.heroes, []);
});

test("Heroes: one known patch is used on its own and a row with an unknown patch is left out with its reason", () => {
  const rows = [prow("e", { patch: P_E }), prow("x", { patch: null })];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows) });
  assert.equal(model.state, "ready");
  assert.equal(model.patch, P_E);
  assert.equal(model.leftOut.length, 1);
  assert.equal(model.leftOut[0].matchId, "x");
  assert.match(model.leftOut[0].reasonEn, /unknown patch/);
});

test("Heroes: means equal the digest values exactly, with the number of matches behind each", () => {
  const rows = [prow("a1", { date: "2026-12-01T10:00:00Z" }), prow("a2", { date: "2026-12-02T10:00:00Z" }), prow("a3", { date: "2026-12-03T10:00:00Z" })];
  const values = [{ nw: 10000, lh: 100, k: 2, d: 4, a: 6 }, { nw: 20000, lh: 200, k: 4, d: 6, a: 8 }, { nw: 30000, lh: 300, k: 9, d: 2, a: 10 }];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows, (_r, i) => values[i]) });
  const axe = hero(model, AXE);
  assert.equal(axe.matches, 3);
  assert.deepEqual(axe.matchIds, ["a3", "a2", "a1"]);
  assert.deepEqual({ mean: axe.metrics.netWorth.mean, n: axe.metrics.netWorth.n, unknown: axe.metrics.netWorth.unknown }, { mean: 20000, n: 3, unknown: 0 });
  assert.equal(axe.metrics.lastHits.mean, 200);
  assert.equal(axe.metrics.kills.mean, 5);
  assert.equal(axe.metrics.deaths.mean, 4);
  assert.equal(axe.metrics.assists.mean, 8);
  assert.equal("heroDamage" in axe.metrics, false);
});

test("Heroes: wins and losses come only from known results; an unknown result is counted apart and never inside a win rate", () => {
  const rows = [prow("w1", { result: "win" }), prow("w2", { result: "win" }), prow("l1", { result: "loss" }), prow("u1", { result: null }), prow("u2", { result: null })];
  const axe = hero(buildProfileHeroes({ rows, digests: digestsOf(rows) }), AXE);
  assert.equal(axe.matches, 5);
  assert.equal(axe.wins, 2);
  assert.equal(axe.losses, 1);
  assert.equal(axe.unknownResult, 2);
  assert.equal(axe.knownResults, 3);
  assert.equal(axe.winRate, 2 / 3);
});

test("Heroes: with no known result the win rate is unknown, not zero", () => {
  const rows = [prow("u1", { result: null })];
  const axe = hero(buildProfileHeroes({ rows, digests: digestsOf(rows) }), AXE);
  assert.equal(axe.winRate, null);
  assert.equal(axe.knownResults, 0);
  assert.equal(axe.unknownResult, 1);
});

test("Heroes: a value missing from a digest is left out of that mean and counted as unknown, never as zero", () => {
  const rows = [prow("a1"), prow("a2"), prow("a3")];
  const values = [{ nw: 10000, lh: null }, { nw: 30000, lh: null }, { nw: null, lh: null }];
  const axe = hero(buildProfileHeroes({ rows, digests: digestsOf(rows, (_r, i) => values[i]) }), AXE);
  assert.deepEqual({ mean: axe.metrics.netWorth.mean, n: axe.metrics.netWorth.n, unknown: axe.metrics.netWorth.unknown }, { mean: 20000, n: 2, unknown: 1 });
  assert.deepEqual({ mean: axe.metrics.lastHits.mean, n: axe.metrics.lastHits.n, unknown: axe.metrics.lastHits.unknown }, { mean: null, n: 0, unknown: 3 });
});

test("Heroes: a hero with one match is shown as one match with no spread", () => {
  const rows = [prow("l1", { hero: LION })];
  const lion = hero(buildProfileHeroes({ rows, digests: digestsOf(rows) }), LION);
  assert.equal(lion.matches, 1);
  assert.equal(lion.metrics.netWorth.n, 1);
  assert.equal(JSON.stringify(lion).includes("spread"), false);
  assert.equal(JSON.stringify(lion).includes("stdev"), false);
});

test("Heroes: an unknown own hero, a replay that is not ready and a digest that cannot be read are left out with a reason each", () => {
  const rows = [prow("ok"), prow("nohero", { hero: null }), prow("parsing", { state: "parsing" }), prow("broken")];
  const digests = { ...digestsOf([rows[0]]), broken: null };
  const model = buildProfileHeroes({ rows, digests });
  assert.equal(hero(model, AXE).matches, 1);
  assert.deepEqual(model.leftOut.map((item: any) => item.matchId).sort(), ["broken", "nohero", "parsing"]);
  for (const item of model.leftOut) { assert.equal(typeof item.reasonTh, "string"); assert.equal(typeof item.reasonEn, "string"); }
});

test("Heroes: while digests are still being read the view says so and shows how many were read", () => {
  const rows = [prow("a"), prow("b"), prow("c")];
  const model = buildProfileHeroes({ rows, digests: { a: digestFor(rows[0]) } });
  assert.equal(model.state, "loading");
  assert.deepEqual(model.progress, { read: 1, total: 3 });
});

test("Heroes: the view carries no score, grade, rank, win probability or other player's data", () => {
  const rows = [prow("a"), prow("b", { result: "loss" })];
  const text = JSON.stringify(buildProfileHeroes({ rows, digests: digestsOf(rows) })).toLowerCase();
  for (const word of ["score", "grade", "rank", "probability", "opponent", "enemy"]) assert.equal(text.includes(word), false, word);
});

test("Heroes: heroes are ordered by their number of matches, then by id, and a hero filter keeps one hero", () => {
  const rows = [prow("l1", { hero: LION }), prow("a1"), prow("a2")];
  const model = buildProfileHeroes({ rows, digests: digestsOf(rows) });
  assert.deepEqual(model.heroes.map((item: any) => item.heroId), [AXE, LION]);
  const only = buildProfileHeroes({ rows, digests: digestsOf(rows), heroId: LION });
  assert.deepEqual(only.heroes.map((item: any) => item.heroId), [LION]);
  assert.equal(only.scope.filteredOut, 2);
});

test("digest candidates are only the ready rows of a known hero in the scope, so nothing else is read", () => {
  const rows = [prow("ok"), prow("nohero", { hero: null }), prow("parsing", { state: "parsing" }), prow("other", { patch: P_D }), prow("nopatch", { patch: null })];
  assert.deepEqual(profileDigestCandidates({ rows, patch: P_E }), ["ok"]);
  assert.deepEqual(profileDigestCandidates({ rows: [prow("e", { patch: P_E }), prow("d", { patch: P_D })] }), []);
});

// ---------------------------------------------------------------- UI-043 Records

test("Records: best and worst of each of the six values equal the digest values, with hero, date, match and the number compared", () => {
  const rows = [prow("a1", { date: "2026-12-01T10:00:00Z" }), prow("a2", { date: "2026-12-02T10:00:00Z", hero: LION }), prow("a3", { date: "2026-12-03T10:00:00Z" })];
  const values = [{ nw: 10000, lh: 120, k: 3, d: 5, a: 7, hd: 9000 }, { nw: 31000, lh: 90, k: 12, d: 1, a: 4, hd: 40000 }, { nw: 20000, lh: 300, k: 6, d: 9, a: 15, hd: 20000 }];
  const model = buildProfileRecords({ rows, digests: digestsOf(rows, (_r, i) => values[i]) });
  assert.equal(model.state, "ready");
  assert.deepEqual(model.records.map((item: any) => item.id), ["netWorth", "lastHits", "kills", "deaths", "assists", "heroDamage"]);
  const nw = record(model, "netWorth");
  assert.deepEqual({ value: nw.best.value, matchId: nw.best.matchId, heroId: nw.best.heroId, dateMs: nw.best.dateMs }, { value: 31000, matchId: "a2", heroId: LION, dateMs: Date.parse("2026-12-02T10:00:00Z") });
  assert.deepEqual({ value: nw.worst.value, matchId: nw.worst.matchId }, { value: 10000, matchId: "a1" });
  assert.equal(nw.compared, 3);
  assert.equal(record(model, "lastHits").best.value, 300);
  assert.equal(record(model, "kills").best.value, 12);
  assert.equal(record(model, "assists").best.value, 15);
  assert.equal(record(model, "heroDamage").best.value, 40000);
});

test("Records: for deaths the best is the lowest and the direction is carried so the view can say so", () => {
  const rows = [prow("a1"), prow("a2")];
  const model = buildProfileRecords({ rows, digests: digestsOf(rows, (_r, i) => [{ d: 2 }, { d: 11 }][i]) });
  const deaths = record(model, "deaths");
  assert.equal(deaths.direction, "lower");
  assert.equal(deaths.best.value, 2);
  assert.equal(deaths.worst.value, 11);
  assert.equal(record(model, "kills").direction, "higher");
});

test("Records: tied values show the newest match and say how many tie", () => {
  const rows = [prow("old", { date: "2026-12-01T10:00:00Z" }), prow("new", { date: "2026-12-05T10:00:00Z" }), prow("mid", { date: "2026-12-03T10:00:00Z" }), prow("low", { date: "2026-12-04T10:00:00Z" })];
  const values: Record<string, any> = { old: { k: 10 }, new: { k: 10 }, mid: { k: 10 }, low: { k: 2 } };
  const model = buildProfileRecords({ rows, digests: digestsOf(rows, row => values[row.matchId]) });
  const kills = record(model, "kills");
  assert.equal(kills.best.matchId, "new");
  assert.equal(kills.best.tied, 3);
  assert.equal(kills.worst.matchId, "low");
  assert.equal(kills.worst.tied, 1);
});

test("Records: a value missing from a digest is left out of that record and counted as unknown, never zero", () => {
  const rows = [prow("a1"), prow("a2")];
  const model = buildProfileRecords({ rows, digests: digestsOf(rows, (_r, i) => [{ hd: 5000 }, { hd: null }][i]) });
  const damage = record(model, "heroDamage");
  assert.equal(damage.compared, 1);
  assert.equal(damage.unknown, 1);
  assert.equal(damage.best.value, 5000);
  assert.equal(damage.worst.value, 5000);
  const none = buildProfileRecords({ rows, digests: digestsOf(rows, () => ({ hd: null })) });
  assert.equal(record(none, "heroDamage").best, null);
  assert.equal(record(none, "heroDamage").worst, null);
  assert.equal(record(none, "heroDamage").unknown, 2);
});

test("Records: with no ready digest the view says so and shows no record", () => {
  const rows = [prow("p", { state: "parsing" })];
  const model = buildProfileRecords({ rows, digests: {} });
  assert.equal(model.state, "no_digest");
  assert.deepEqual(model.records, []);
  assert.equal(model.leftOut.length, 1);
});

test("Records: a match whose own hero is unknown does not count", () => {
  const rows = [prow("known"), prow("nohero", { hero: null })];
  const model = buildProfileRecords({ rows, digests: { known: digestFor(rows[0]) } });
  assert.equal(record(model, "kills").compared, 1);
  assert.equal(model.leftOut[0].matchId, "nohero");
});

test("Records: mixed patches are refused by naming them, and a chosen patch opens the view", () => {
  const rows = [prow("e", { patch: P_E }), prow("d", { patch: P_D })];
  const refused = buildProfileRecords({ rows, digests: digestsOf(rows) });
  assert.equal(refused.state, "mixed_patch");
  assert.deepEqual(refused.patches, [P_D, P_E]);
  assert.deepEqual(refused.records, []);
  assert.equal(buildProfileRecords({ rows, digests: digestsOf(rows), patch: P_D }).state, "ready");
});

test("Records: pending digests give the loading state with progress", () => {
  const rows = [prow("a"), prow("b")];
  const model = buildProfileRecords({ rows, digests: {} });
  assert.equal(model.state, "loading");
  assert.deepEqual(model.progress, { read: 0, total: 2 });
});

// ---------------------------------------------------------------- UI-044 Activity

test("Activity: counts per day, matches on the same day together, and the totals", () => {
  const rows = [prow("a", { date: "2026-12-01T03:00:00Z" }), prow("b", { date: "2026-12-01T09:00:00Z" }), prow("c", { date: "2026-12-04T09:00:00Z" })];
  const model = buildProfileActivity({ rows, offsetMinutes: ZONE });
  assert.equal(model.state, "ready");
  assert.equal(model.total, 3);
  assert.equal(model.daysPlayed, 2);
  assert.equal(model.day("2026-12-01").count, 2);
  assert.equal(model.day("2026-12-04").count, 1);
  assert.deepEqual(activityDayMatches(model, "2026-12-01"), ["b", "a"]);
});

test("Activity: two matches either side of local midnight fall on different days in the PC's zone", () => {
  const rows = [prow("before", { date: "2026-12-01T16:59:00Z" }), prow("after", { date: "2026-12-01T17:01:00Z" })];
  const model = buildProfileActivity({ rows, offsetMinutes: ZONE });
  assert.equal(model.day("2026-12-01").count, 1);
  assert.equal(model.day("2026-12-02").count, 1);
  assert.equal(model.daysPlayed, 2);
  assert.equal(buildProfileActivity({ rows, offsetMinutes: () => 0 }).daysPlayed, 1);
});

test("Activity: a match without a date is counted as left out and never placed on a day", () => {
  const rows = [prow("dated", { date: "2026-12-01T12:00:00Z" }), prow("undated", { date: null })];
  const model = buildProfileActivity({ rows, offsetMinutes: ZONE });
  assert.equal(model.total, 1);
  assert.equal(model.leftOutNoDate, 1);
  assert.equal(model.cells.some((cell: any) => cell.matchIds.includes("undated")), false);
  assert.equal(model.chip.textEn.startsWith("2 matches"), true);
});

test("Activity: no match gives the empty state", () => {
  const model = buildProfileActivity({ rows: [], offsetMinutes: ZONE });
  assert.equal(model.state, "empty");
  assert.equal(model.total, 0);
  assert.deepEqual(model.weeks, []);
});

test("Activity: the grid is read by position and number; weeks start on Monday and every week has seven slots", () => {
  const rows = [prow("a", { date: "2026-12-02T05:00:00Z" }), prow("b", { date: "2026-12-02T06:00:00Z" }), prow("c", { date: "2026-12-04T05:00:00Z" }), prow("d", { date: "2026-12-09T05:00:00Z" })];
  const model = buildProfileActivity({ rows, offsetMinutes: ZONE });
  assert.equal(model.weeks.length, 2);
  for (const week of model.weeks) assert.equal(week.length, 7);
  // 2026-12-02 is a Wednesday: slot 2 of the first week. Monday 2026-11-30 is the first slot, before the first match day, so it is a blank slot.
  assert.equal(model.weeks[0][0], null);
  assert.equal(model.weeks[0][2].day, "2026-12-02");
  assert.equal(model.weeks[0][2].count, 2);
  assert.equal(model.weeks[0][4].day, "2026-12-04");
  assert.equal(model.weeks[1][2].day, "2026-12-09");
  assert.equal(model.maxCount, 2);
  assert.equal(model.weeks[0][2].level, 4);
  assert.equal(model.weeks[0][4].level, 2);
  assert.equal(model.weeks[0][3].count, 0);
  assert.equal(model.weeks[0][3].level, 0);
});

test("Activity: a long history shows the newest 53 weeks and counts the matches before them", () => {
  const rows = [prow("old", { date: "2024-01-03T05:00:00Z" }), prow("recent1", { date: "2026-11-30T05:00:00Z" }), prow("recent2", { date: "2026-12-09T05:00:00Z" })];
  const model = buildProfileActivity({ rows, offsetMinutes: ZONE });
  assert.equal(model.weeks.length, 53);
  assert.equal(model.outsideRange, 1);
  assert.equal(model.total, 3);
  assert.equal(model.cells.some((cell: any) => cell.matchIds.includes("old")), false);
});

test("Activity: a patch or hero scope narrows the days and the chip says how many matches it left out", () => {
  const rows = [prow("e", { patch: P_E, date: "2026-12-01T05:00:00Z" }), prow("d", { patch: P_D, date: "2026-12-02T05:00:00Z", hero: LION })];
  const byPatch = buildProfileActivity({ rows, patch: P_E, offsetMinutes: ZONE });
  assert.equal(byPatch.total, 1);
  assert.equal(byPatch.scope.filteredOut, 1);
  const byHero = buildProfileActivity({ rows, heroId: LION, offsetMinutes: ZONE });
  assert.equal(byHero.total, 1);
  assert.equal(byHero.scope.filteredOut, 1);
  assert.equal(buildProfileActivity({ rows, offsetMinutes: ZONE }).total, 2);
});
