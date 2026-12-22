import assert from "node:assert/strict";
import test from "node:test";
import { MATCH_TABS, isTabOpen, matchPageKeyAction } from "../src/analytics/matchPageModel.mjs";
import { N_PERF_MIN, PERF_METRICS, buildPerformanceView, performanceCandidates } from "../src/analytics/performanceModel.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { CURRENT, HERO, OTHER_HERO, PATCH, entry, history, perfDigest } from "./fixtures/performanceFixture.mjs";

// Synthetic fixtures only (source evidence for AC-UI-037); nothing here reads a real replay, a log or a vault.
const view = (library: any[], digests: any, current: any = CURRENT) => buildPerformanceView({ current, library, digests });
const metric = (model: any, id: string) => model.metrics.find((item: any) => item.id === id);

test("N_perf_min is the owner's number 3 and the tab is open on key 9", () => {
  assert.equal(N_PERF_MIN, 3);
  assert.equal(isTabOpen("performance"), true);
  assert.deepEqual(MATCH_TABS.filter(tab => !tab.built).map(tab => tab.id), []);
  assert.deepEqual(matchPageKeyAction({ key: "9", target: null }), { type: "tab", id: "performance" });
});

test("the compared values are net worth, last hits, K/D/A and hero damage dealt, and nothing else", () => {
  assert.deepEqual(PERF_METRICS.map((item: any) => item.id), ["netWorth", "lastHits", "kills", "deaths", "assists", "heroDamage"]);
});

for (const count of [0, 2]) {
  test(`${count} earlier same-hero matches: not-enough state with the count and no comparison`, () => {
    const { library, digests } = history(count);
    const model = view(library, digests);
    assert.equal(model.state, "not_enough");
    assert.equal(model.counted, count);
    assert.equal(model.required, 3);
    assert.deepEqual(model.metrics, []);
    assert.match(model.reason, new RegExp(`${count}`));
    assert.equal("chart" in model, false);
  });
}

test("3 earlier matches open the comparison; this match, mean, median and count equal the digest values", () => {
  const { library, digests } = history(3);
  const model = view(library, digests);
  assert.equal(model.state, "ready");
  assert.equal(model.counted, 3);
  const nw = metric(model, "netWorth");
  assert.equal(nw.current.value, 25000);
  assert.equal(nw.mean, 11000); // 10000, 11000, 12000
  assert.equal(nw.median, 11000);
  assert.equal(nw.n, 3);
  assert.equal(nw.unknown, 0);
  const kills = metric(model, "kills");
  assert.equal(kills.current.value, 9);
  assert.equal(kills.mean, 2); // 1, 2, 3
  assert.equal(metric(model, "heroDamage").current.value, 30000);
  assert.equal(metric(model, "lastHits").median, 110);
});

test("5 earlier matches: mean and median differ and the count is 5", () => {
  const { library, digests } = history(5, { values: i => ({ nw: [10, 12, 14, 40, 100][i] * 1000, lh: 100, k: 1, d: 1, a: 1, hd: 1000 }) });
  const nw = metric(view(library, digests), "netWorth");
  assert.equal(nw.n, 5);
  assert.equal(nw.mean, 35200);
  assert.equal(nw.median, 14000);
});

test("an even count takes the middle pair for the median", () => {
  const { library, digests } = history(4, { values: i => ({ nw: [1000, 2000, 3000, 10000][i], lh: 1, k: 1, d: 1, a: 1, hd: 1 }) });
  assert.equal(metric(view(library, digests), "netWorth").median, 2500);
});

test("other heroes and newer or same-time matches are not counted and are not listed as left out", () => {
  const a = history(3);
  const other = history(4, { hero: OTHER_HERO });
  const newer = [entry("new-1", { date: "2026-12-11T12:00:00Z" }), entry("same-time", { date: "2026-12-10T12:00:00Z" })];
  const digests = { ...a.digests, ...other.digests, "new-1": perfDigest({ nw: 1 }), "same-time": perfDigest({ nw: 1 }) };
  const model = view([...a.library, ...other.library, ...newer], digests);
  assert.equal(model.counted, 3);
  assert.equal(metric(model, "netWorth").mean, 11000);
  assert.deepEqual(model.leftOut, []);
});

test("candidates are only older, ready, same-hero, same-patch matches, so the host loads no more than needed", () => {
  const a = history(3);
  const mixed = history(2, { patch: "7.38" });
  const notReady = entry("parsing-1", { date: "2026-12-03T00:00:00Z", state: "parsing" });
  const ids = performanceCandidates({ current: CURRENT, library: [...a.library, ...mixed.library, notReady] }).map((row: any) => row.match_id).sort();
  assert.deepEqual(ids, a.library.map((row: any) => row.match_id).sort());
});

test("an earlier match of another patch is left out with the patch named; the scope never mixes patches", () => {
  const same = history(2);
  const mixed = history(3, { patch: "7.38" });
  const model = view([...same.library, ...mixed.library], { ...same.digests, ...mixed.digests });
  assert.equal(model.state, "not_enough");
  assert.equal(model.counted, 2);
  assert.equal(model.leftOut.length, 3);
  assert.ok(model.leftOut.every((item: any) => /7\.38/.test(item.reason) && item.reason.includes(PATCH)));
  assert.deepEqual(model.patches.sort(), [PATCH, "7.38"].sort());
  assert.deepEqual(model.metrics, []);
});

test("an earlier match of unknown patch is left out as unknown, never counted", () => {
  const a = history(3);
  const unknown = entry("p-unknown", { patch: null as any, date: "2026-12-05T00:00:00Z" });
  const model = view([...a.library, unknown], { ...a.digests, "p-unknown": perfDigest() });
  assert.equal(model.counted, 3);
  assert.equal(model.leftOut.length, 1);
  assert.match(model.leftOut[0].reason, /unknown patch|ไม่ทราบแพตช์/);
});

test("a match whose own patch is unknown is refused with the reason and no comparison", () => {
  const a = history(5);
  const model = view(a.library, a.digests, { ...CURRENT, patch: null });
  assert.equal(model.state, "unknown_patch");
  assert.deepEqual(model.metrics, []);
  assert.ok(model.reason.length > 0);
});

test("an unknown own hero shows its reason and compares nothing", () => {
  const a = history(5);
  const model = view(a.library, a.digests, { ...CURRENT, ownHeroId: null });
  assert.equal(model.state, "unknown_hero");
  assert.deepEqual(model.metrics, []);
  assert.ok(model.reason.length > 0);
});

test("an unknown own date cannot establish 'older' and shows its reason", () => {
  const a = history(5);
  assert.equal(view(a.library, a.digests, { ...CURRENT, dateUtc: null }).state, "unknown_date");
});

test("an earlier match without a ready digest is left out with its reason and not counted", () => {
  const a = history(3);
  const lost = entry("evicted-1", { date: "2026-12-04T00:00:00Z", state: "evicted" });
  const noDigest = entry("no-digest", { date: "2026-12-05T00:00:00Z" });
  const model = view([...a.library, lost, noDigest], { ...a.digests, "no-digest": null });
  assert.equal(model.counted, 3);
  assert.equal(model.leftOut.length, 2);
  assert.ok(model.leftOut.every((item: any) => item.reason.length > 0));
});

test("an earlier match with unknown own hero or unknown date is left out, not guessed", () => {
  const a = history(3);
  const noHero = entry("no-hero", { hero: null as any, date: "2026-12-04T00:00:00Z" });
  const noDate = entry("no-date", { date: null as any });
  const model = view([...a.library, noHero, noDate], { ...a.digests, "no-hero": perfDigest(), "no-date": perfDigest() });
  assert.equal(model.counted, 3);
  assert.equal(model.leftOut.length, 2);
});

test("digests still being read show loading, not a verdict of not enough", () => {
  const a = history(3);
  const model = view(a.library, {});
  assert.equal(model.state, "loading");
  assert.deepEqual(model.metrics, []);
});

for (const missing of ["nw", "lh", "k", "d", "a", "hd"] as const) {
  const id = { nw: "netWorth", lh: "lastHits", k: "kills", d: "deaths", a: "assists", hd: "heroDamage" }[missing];
  const unit = { nw: 1000, lh: 10, k: 1, d: 1, a: 1, hd: 100 }[missing];
  const values = (i: number) => ({ nw: 1000 * (i + 1), lh: 10 * (i + 1), k: i + 1, d: i + 1, a: i + 1, hd: 100 * (i + 1) });

  test(`with 3 matches and ${missing} missing in one, that metric has only 2 known values: no mean or median, counted unknown, never zero`, () => {
    const a = history(3, { values });
    a.digests[a.library[0].match_id] = perfDigest({ ...values(0), [missing]: null });
    const model = view(a.library, a.digests);
    assert.equal(model.state, "ready");
    assert.equal(model.counted, 3);
    const row = metric(model, id);
    assert.equal(row.n, 2);
    assert.equal(row.unknown, 1);
    assert.equal(row.enough, false);
    assert.equal(row.mean, null);
    assert.equal(row.median, null);
    for (const other of model.metrics.filter((item: any) => item.id !== id)) {
      assert.equal(other.unknown, 0);
      assert.equal(other.enough, true);
      assert.notEqual(other.mean, null);
    }
  });

  test(`with 4 matches and ${missing} missing in one, 3 known values reach the minimum and the statistics show over those 3`, () => {
    const a = history(4, { values });
    a.digests[a.library[0].match_id] = perfDigest({ ...values(0), [missing]: null });
    const row = metric(view(a.library, a.digests), id);
    assert.equal(row.n, 3);
    assert.equal(row.unknown, 1);
    assert.equal(row.enough, true);
    assert.ok(row.mean !== null && row.median !== null);
    assert.equal(row.median, unit * 3);
  });
}

test("a value missing in this match shows unknown with a reason and never zero; the earlier statistics stay", () => {
  const a = history(3);
  const model = view(a.library, a.digests, { ...CURRENT, digest: perfDigest({ hd: null }) });
  const row = metric(model, "heroDamage");
  assert.equal(row.current.value, null);
  assert.ok(row.current.reason.length > 0);
  assert.equal(row.n, 3);
  assert.equal(row.enough, true);
});

test("when no earlier value is known the statistic is unknown, not zero", () => {
  const a = history(3, { values: () => ({ nw: 1, lh: 1, k: 1, d: 1, a: 1, hd: null }) });
  const row = metric(view(a.library, a.digests), "heroDamage");
  assert.equal(row.n, 0);
  assert.equal(row.unknown, 3);
  assert.equal(row.enough, false);
  assert.equal(row.mean, null);
  assert.equal(row.median, null);
});

test("the comparison uses only this player's own hero row, never another player's values", () => {
  const a = history(3);
  const model = view(a.library, a.digests);
  const all = JSON.stringify(model);
  assert.equal(all.includes("99999"), false);
  assert.equal(metric(model, "kills").current.value, 9);
});

test("no score, grade, rank, win probability or verdict anywhere in the model", () => {
  const { library, digests } = history(5);
  const text = JSON.stringify(view(library, digests)).toLowerCase();
  for (const word of ["score", "grade", "rank", "probability", "percentile", "better", "worse", "above average", "below average"]) assert.equal(text.includes(word), false, word);
});

test("the model is pure: the same input gives the same output and the input is not changed", () => {
  const { library, digests } = history(4);
  const before = JSON.stringify({ library, digests, CURRENT });
  const a = view(library, digests);
  const b = view(library, digests);
  assert.deepEqual(a, b);
  assert.equal(JSON.stringify({ library, digests, CURRENT }), before);
});
