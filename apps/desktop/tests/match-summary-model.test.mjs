import assert from "node:assert/strict";
import test from "node:test";
import { buildHeroSeriesViewModel, buildKillMatrixViewModel, buildingMapPoint, buildMatchSummaryViewModel } from "../src/analytics/knowledge/matchSummaryModel.mjs";
import { syntheticMatchSummaryDigest } from "../src/mock/debriefFixture.mjs";

// Synthetic fixture only; it does not represent a live match or acceptance evidence.

test("builds the complete summary header, hero cards, scoreboards, totals, item timings and draft groups", () => {
  const view = buildMatchSummaryViewModel(syntheticMatchSummaryDigest());

  assert.deepEqual(view.header, {
    winner: "radiant",
    winnerText: "Radiant ชนะ",
    winnerSource: "Replay engine",
    warning: null,
    kills: {
      radiant: { value: 41, reason: null },
      dire: { value: 39, reason: null },
    },
    durationSeconds: 2401,
    gameMode: 23,
    gameModeReason: null,
    patch: "7.40",
    patchReason: null,
  });
  assert.equal(view.cards.radiant[0].heroId, "npc_dota_hero_axe");
  assert.equal(view.cards.radiant[0].laneResult, "ชนะเลน · เกณฑ์ชั่วคราว");
  assert.equal(view.cards.radiant[0].economyLabel, "มูลค่าสุทธิ");
  assert.equal(view.cards.radiant[0].economy.value, 1000);
  assert.equal(view.cards.radiant[2].laneResult, null);
  assert.equal(view.cards.radiant[2].laneResultReason, "match ended before 10:00");

  const radiant = view.scoreboard.radiant;
  assert.equal(radiant.rows.length, 5);
  assert.deepEqual(radiant.rows[0].metrics.k, { value: 1, reason: null });
  assert.deepEqual(radiant.rows[0].metrics.lh, { value: 10, reason: null });
  assert.deepEqual(radiant.rows[0].metrics.dn, { value: 1, reason: null });
  assert.equal(radiant.rows[0].metrics.gpm.value, 10);
  assert.equal(radiant.rows[0].metrics.xpm.value, 20);
  assert.equal(radiant.rows[0].metrics.heroDamage.value, 3000);
  assert.deepEqual(radiant.rows[0].items[0], {
    id: "item_blink",
    iconName: "blink",
    purchaseTimeSeconds: 900,
    purchaseMinute: 15,
  });
  assert.equal(radiant.totals.metrics.k.value, 15);
  assert.equal(radiant.totals.metrics.d.value, 20);
  assert.equal(radiant.totals.metrics.nw.value, 15000);
  assert.equal(radiant.totals.metrics.gpm.value, 150);
  assert.equal(radiant.totals.metrics.xpm.value, 300);
  assert.equal(radiant.totals.metrics.heroDamage.value, 45000);
  assert.deepEqual(view.draft.groups.radiant.map((entry) => [entry.order, entry.kind, entry.heroId]), [
    [1, "Pick", "npc_dota_hero_axe"],
    [3, "Ban", "npc_dota_hero_earthshaker"],
  ]);
  assert.deepEqual(view.draft.groups.dire.map((entry) => [entry.order, entry.kind]), [[2, "Ban"]]);
});

test("keeps missing assists unknown with their reason and refuses an incomplete team total", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].final.a = null;
  digest.heroes[0].final.a_reason = "exact assists are not in the bundle";

  const view = buildMatchSummaryViewModel(digest);

  assert.deepEqual(view.scoreboard.radiant.rows[0].metrics.a, {
    value: null,
    reason: "exact assists are not in the bundle",
  });
  assert.equal(view.scoreboard.radiant.totals.metrics.a.value, null);
  assert.equal(view.scoreboard.radiant.totals.metrics.a.reason, "one or more hero values are unknown");
});

test("does not invent a zero purchase minute when a final item has no matching timing", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].items = [];
  digest.heroes[0].final_items = ["item_shadow_blade", null, null, null, null, null];

  const item = buildMatchSummaryViewModel(digest).scoreboard.radiant.rows[0].items[0];

  assert.equal(item.id, "item_shadow_blade");
  assert.equal(item.iconName, "shadow_blade");
  assert.equal(item.purchaseTimeSeconds, null);
  assert.equal(item.purchaseMinute, null);
});

test("keeps an explicitly empty draft distinct from an unknown draft", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.meta.draft = [];

  const draft = buildMatchSummaryViewModel(digest).draft;

  assert.equal(draft.state, "empty");
  assert.deepEqual(draft.groups, { radiant: [], dire: [], unknown: [] });
  assert.equal(draft.reason, null);
});

test("shows an unknown winner without turning it into a loss", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.meta.result = { winner: null, source: null, conflict: false, reason: "winner not in replay" };

  const header = buildMatchSummaryViewModel(digest).header;

  assert.equal(header.winner, null);
  assert.equal(header.winnerText, "— ไม่ทราบ");
  assert.equal(header.warning, null);
});

test("keeps exactly the ten observed heroes in their two five-player card and scoreboard groups", () => {
  const view = buildMatchSummaryViewModel(syntheticMatchSummaryDigest());

  assert.equal(view.cards.radiant.length, 5);
  assert.equal(view.cards.dire.length, 5);
  assert.equal(view.scoreboard.radiant.rows.length, 5);
  assert.equal(view.scoreboard.dire.rows.length, 5);
  assert.equal([...view.cards.radiant, ...view.cards.dire].length, 10);
  assert.deepEqual(view.cards.dire.map((hero) => hero.slot), [0, 1, 2, 3, 4]);
});

test("labels earned gold accurately when net worth is unavailable", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].final.nw = null;
  digest.heroes[0].final.nw_reason = "net-worth samples are missing";

  const view = buildMatchSummaryViewModel(digest);

  assert.equal(view.cards.radiant[0].economyLabel, "ทองที่หาได้");
  assert.equal(view.cards.radiant[0].economy.value, 2000);
  assert.deepEqual(view.scoreboard.radiant.rows[0].metrics.nw, {
    value: null,
    reason: "net-worth samples are missing",
  });
});

test("projects local building positions only when the supplied replay calibration maps inside the minimap", () => {
  assert.deepEqual(buildingMapPoint([25, 75], { size: 100, a: 1, b: 0, c: 1, d: 0 }), { x: 25, y: 75 });
  assert.equal(buildingMapPoint([120, 75], { size: 100, a: 1, b: 0, c: 1, d: 0 }), null);
  assert.equal(buildingMapPoint([25, 75], null), null);
});

// UI-023 phase 1 (synthetic fixtures; no real replay digest).
const seriesRows = (nw, lvl) => nw.map((value, minute) => ({
  minute,
  nw: value,
  nw_reason: value === null ? "net-worth sample is missing at this minute" : null,
  lvl: lvl[minute],
  lvl_reason: lvl[minute] === null ? "level sample is missing at this minute" : null,
}));

test("builds per-hero net-worth and level lines for the ten heroes and keeps a missing sample unknown, not zero", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].series_per_min = seriesRows([600, null, 1500], [1, 2, null]);
  digest.heroes[1].series_per_min = null;
  digest.heroes[1].series_per_min_reason = "match end time is missing";

  const series = buildHeroSeriesViewModel(digest);

  assert.equal(series.heroes.length, 10);
  assert.equal(series.state, "available");
  const first = series.heroes[0];
  assert.deepEqual(first.points.map((point) => point.nw.value), [600, null, 1500]);
  assert.equal(first.points[1].nw.reason, "net-worth sample is missing at this minute");
  assert.deepEqual(first.points.map((point) => point.lvl.value), [1, 2, null]);
  assert.equal(first.points[2].lvl.reason, "level sample is missing at this minute");
  assert.deepEqual(first.knownCount, { nw: 2, lvl: 2, xp: 0, lh: 0, dn: 0, k: 0, d: 0 });
  assert.equal(first.known, true);
  const noSeries = series.heroes[1];
  assert.equal(noSeries.known, false);
  assert.equal(noSeries.points.length, 0);
  assert.equal(noSeries.reason, "match end time is missing");
  assert.equal(series.heroes[2].reason, "per-hero minute samples are not in the digest");
});

test("rejects negative, non-finite and malformed series values instead of plotting them", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].series_per_min = [
    { minute: 0, nw: -5, lvl: Number.NaN },
    { minute: "1", nw: 100, lvl: 2 },
    { minute: 2, nw: "900", lvl: 3 },
  ];

  const first = buildHeroSeriesViewModel(digest).heroes[0];

  assert.equal(first.points.length, 2);
  assert.equal(first.points[0].nw.value, null);
  assert.equal(first.points[0].lvl.value, null);
  assert.equal(first.points[1].nw.value, null);
  assert.equal(first.points[1].lvl.value, 3);
});

test("reports unknown hero series when the digest has no roster", () => {
  const series = buildHeroSeriesViewModel({ heroes: [] });
  assert.equal(series.state, "unknown");
  assert.equal(series.heroes.length, 0);
  assert.ok(series.reason);
});

test("counts killer hero by victim hero and groups non-hero killers under อื่น ๆ without guessing unknown killers", () => {
  const digest = syntheticMatchSummaryDigest();
  const axe = "npc_dota_hero_axe";
  const pudge = "npc_dota_hero_pudge";
  const zeus = "npc_dota_hero_zeus";
  digest.deaths = [
    { hero: pudge, killer: axe, killer_kind: "hero", time_s: 100 },
    { hero: pudge, killer: axe, killer_kind: "hero", time_s: 200 },
    { hero: axe, killer: pudge, killer_kind: "hero", time_s: 300 },
    { hero: axe, killer: "npc_dota_goodguys_tower1_mid", killer_kind: "other", time_s: 400 },
    { hero: zeus, killer: null, killer_kind: "unknown", time_s: 500 },
    { hero: zeus, killer: "npc_dota_hero_not_in_roster", killer_kind: "unknown", time_s: 510 },
    { hero: "npc_dota_hero_not_in_roster", killer: axe, killer_kind: "hero", time_s: 600 },
  ];

  const matrix = buildKillMatrixViewModel(digest);

  assert.equal(matrix.state, "available");
  assert.equal(matrix.columns.length, 10);
  assert.equal(matrix.rows.length, 10);
  const row = (key) => matrix.rows.find((entry) => entry.key === key);
  assert.equal(row(axe).cells[pudge], 2);
  assert.equal(row(axe).total, 2);
  assert.equal(row(pudge).cells[axe], 1);
  assert.equal(row(pudge).cells[zeus], 0);
  assert.equal(matrix.other.cells[axe], 1);
  assert.equal(matrix.other.total, 1);
  assert.equal(matrix.unknown.cells[zeus], 2);
  assert.equal(row(axe).cells[zeus], 0);
  assert.equal(matrix.skippedDeaths, 1);
  assert.equal(matrix.victimTotals[pudge], 2);
  assert.equal(matrix.victimTotals[axe], 2);
  assert.equal(matrix.victimTotals[zeus], 2);
});

test("kill matrix accepts the legacy fixture shape and treats absent killer_kind by roster membership", () => {
  const matrix = buildKillMatrixViewModel(syntheticMatchSummaryDigest());

  const row = (key) => matrix.rows.find((entry) => entry.key === key);
  assert.equal(row("npc_dota_hero_axe").cells.npc_dota_hero_lion, 1);
  assert.equal(row("npc_dota_hero_pudge").cells.npc_dota_hero_zeus, 1);
  assert.equal(row("npc_dota_hero_drow_ranger").cells.npc_dota_hero_luna, 1);
  assert.equal(matrix.other.total + matrix.unknown.total + matrix.skippedDeaths, 0);
});

test("kill matrix is unknown, not empty, when deaths are absent from the digest", () => {
  const digest = syntheticMatchSummaryDigest();
  delete digest.deaths;
  digest.deaths_reason = "death events are missing from the bundle";

  const matrix = buildKillMatrixViewModel(digest);

  assert.equal(matrix.state, "unknown");
  assert.equal(matrix.reason, "death events are missing from the bundle");
});

test("an explicitly empty death list gives an available matrix with all-zero counts", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.deaths = [];

  const matrix = buildKillMatrixViewModel(digest);

  assert.equal(matrix.state, "available");
  assert.equal(matrix.other.total, 0);
  assert.equal(matrix.unknown.total, 0);
});

// UI-023 phase 2a (synthetic fixtures; no real replay digest).
test("per-hero experience line keeps a missing xp sample unknown with its reason, never zero", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].series_per_min = [
    { minute: 0, nw: 600, lvl: 1, xp: 0 },
    { minute: 1, nw: 700, lvl: 2, xp: null, xp_reason: "experience sample is missing at this minute" },
    { minute: 2, nw: 800, lvl: 2 },
    { minute: 3, nw: 900, lvl: 3, xp: 1200 },
  ];

  const first = buildHeroSeriesViewModel(digest).heroes[0];

  assert.deepEqual(first.points.map((point) => point.xp.value), [0, null, null, 1200]);
  assert.equal(first.points[1].xp.reason, "experience sample is missing at this minute");
  assert.equal(first.points[2].xp.reason, "xp sample is unavailable in the digest");
  assert.deepEqual(first.knownCount, { nw: 4, lvl: 4, xp: 2, lh: 0, dn: 0, k: 0, d: 0 });
});

const lossDigest = () => {
  const digest = syntheticMatchSummaryDigest();
  digest.deaths = [
    { hero: "npc_dota_hero_axe", killer: "npc_dota_hero_pudge", killer_kind: "hero", time_s: 100, gold_lost: 300 },
    { hero: "npc_dota_hero_axe", killer: "npc_dota_hero_pudge", killer_kind: "hero", time_s: 200, gold_lost: 410 },
    { hero: "npc_dota_hero_lich", killer: null, killer_kind: "unknown", time_s: 300, gold_lost: 150 },
    { hero: "npc_dota_hero_lich", killer: null, killer_kind: "unknown", time_s: 400, gold_lost: null, gold_lost_reason: "gold lost is not recorded on this death (needs schema 3.3 or newer)" },
    { hero: "npc_dota_hero_lion", killer: null, killer_kind: "unknown", time_s: 500 },
  ];
  return digest;
};

test("death loss sums gold lost per hero and is unknown, not zero, when any death lacks gold_lost", () => {
  const radiant = buildMatchSummaryViewModel(lossDigest()).scoreboard.radiant;
  const row = (id) => radiant.rows.find((entry) => entry.heroId === id);

  assert.deepEqual(row("npc_dota_hero_axe").deathLoss, { value: 710, reason: null });
  assert.deepEqual(row("npc_dota_hero_lich").deathLoss, {
    value: null,
    reason: "gold lost is not recorded on this death (needs schema 3.3 or newer)",
  });
  assert.equal(row("npc_dota_hero_crystal_maiden").deathLoss.value, 0);
  assert.equal(radiant.totals.deathLoss.value, null);
  assert.equal(radiant.totals.deathLoss.reason, "one or more hero values are unknown");
});

test("death loss falls back to a default reason for a death with no gold_lost field and is unknown without a death list", () => {
  const view = buildMatchSummaryViewModel(lossDigest());
  const lion = view.scoreboard.dire.rows.find((entry) => entry.heroId === "npc_dota_hero_lion");
  assert.equal(lion.deathLoss.value, null);
  assert.equal(lion.deathLoss.reason, "gold lost is not recorded on one or more deaths");

  const digest = syntheticMatchSummaryDigest();
  delete digest.deaths;
  digest.deaths_reason = "death events are missing from the bundle";
  const unknown = buildMatchSummaryViewModel(digest).scoreboard.radiant.rows[0].deathLoss;
  assert.deepEqual(unknown, { value: null, reason: "death events are missing from the bundle" });
});

test("death loss rejects negative and non-numeric gold_lost values instead of summing them", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.deaths = [
    { hero: "npc_dota_hero_axe", time_s: 1, gold_lost: -5 },
    { hero: "npc_dota_hero_lich", time_s: 2, gold_lost: "300" },
  ];
  const rows = buildMatchSummaryViewModel(digest).scoreboard.radiant.rows;
  assert.equal(rows.find((entry) => entry.heroId === "npc_dota_hero_axe").deathLoss.value, null);
  assert.equal(rows.find((entry) => entry.heroId === "npc_dota_hero_lich").deathLoss.value, null);
});

test("team death-loss total appears only when all five heroes have a known value", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.deaths = [{ hero: "npc_dota_hero_axe", time_s: 1, gold_lost: 100 }, { hero: "npc_dota_hero_lion", time_s: 2, gold_lost: 50 }];
  const view = buildMatchSummaryViewModel(digest);
  assert.deepEqual(view.scoreboard.radiant.totals.deathLoss, { value: 100, reason: null });
  assert.deepEqual(view.scoreboard.dire.totals.deathLoss, { value: 50, reason: null });
});

// UI-023 phase 3a (synthetic fixtures; no real replay digest).
test("support purchases show recorded counts, a real zero for a known list, and unknown for a missing list", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].support_purchases = { observer: 3, sentry: 2, dust: 1, smoke: 0 };
  digest.heroes[0].support_purchases_reason = null;
  digest.heroes[1].support_purchases = { observer: 0, sentry: 0, dust: 0, smoke: 0 };
  digest.heroes[2].support_purchases = null;
  digest.heroes[2].support_purchases_reason = "purchase list is missing";

  const rows = buildMatchSummaryViewModel(digest).scoreboard.radiant.rows;

  assert.equal(rows[0].support.known, true);
  assert.deepEqual(rows[0].support.counts.observer, { value: 3, reason: null });
  assert.deepEqual(rows[0].support.counts.smoke, { value: 0, reason: null });
  assert.equal(rows[1].support.known, true);
  assert.equal(rows[1].support.counts.sentry.value, 0);
  assert.equal(rows[2].support.known, false);
  for (const metric of Object.values(rows[2].support.counts)) {
    assert.deepEqual(metric, { value: null, reason: "purchase list is missing" });
  }
  assert.equal(rows[3].support.counts.dust.reason, "purchase list is not in the digest");
});

test("support purchases reject malformed counts instead of showing them", () => {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes[0].support_purchases = { observer: -1, sentry: 2, dust: 1, smoke: 0 };
  digest.heroes[1].support_purchases = { observer: 1, sentry: "2", dust: 1, smoke: 0 };
  digest.heroes[2].support_purchases = { observer: 1, sentry: 2, dust: 1 };

  const rows = buildMatchSummaryViewModel(digest).scoreboard.radiant.rows;

  for (const row of rows.slice(0, 3)) {
    assert.equal(row.support.known, false);
    assert.equal(row.support.counts.observer.value, null);
  }
});
