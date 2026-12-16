import assert from "node:assert/strict";
import test from "node:test";
import {
  ABILITY_ORDER_NOTE, ASSISTS_REASON, UNKNOWN_MARK, abilityTable, buildAbilitySummary, buildItemSummary, buildLaneSummary, buildPurchaseTimeline,
  defaultLane, displayName, gameClock, itemSummaryTable, laneMembers, laneRange, laneSummaryTable, purchaseTimelineTable, towerStatus,
} from "../src/analytics/buildsLanesModel.mjs";
import { MATCH_TABS, isTabOpen } from "../src/analytics/matchPageModel.mjs";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { ALL, OWN, RADIANT, syntheticBundle, syntheticLaneDigest } from "./fixtures/analyticsBundleFixture.mjs";

// Synthetic fixtures only (source evidence): shapes follow bundle schema 3.2, every value is invented.

const LICH = "npc_dota_hero_lich";
const ZEUS = "npc_dota_hero_zeus";
const hero = (model: any, id: string) => model.heroes.find((item: any) => item.heroId === id);

test("both tabs are open and every tab of the match page is built (Focus opened with UI-040)", () => {
  assert.deepEqual(MATCH_TABS.filter(tab => !tab.built).map(tab => tab.id), []);
  assert.equal(isTabOpen("builds"), true);
  assert.equal(isTabOpen("lanes"), true);
});

test("the game clock shows a minus sign before the horn and a dash for a value it does not have", () => {
  assert.equal(gameClock(0), "0:00");
  assert.equal(gameClock(125), "2:05");
  assert.equal(gameClock(-85), "−1:25");
  assert.equal(gameClock(null), UNKNOWN_MARK);
  assert.equal(gameClock(Number.NaN), UNKNOWN_MARK);
});

test("display names come from the bundle name table and never from the per-hero name field", () => {
  const { match } = syntheticBundle();
  assert.equal(displayName(match, "item_blink"), "Blink Dagger");
  assert.equal(displayName(match, "item_never_seen_before"), "Never Seen Before");
  const everything = JSON.stringify([
    buildItemSummary(match, syntheticLaneDigest(), 800), buildPurchaseTimeline(match, syntheticLaneDigest(), null, 2401), buildAbilitySummary(match, syntheticLaneDigest(), 800),
  ]);
  assert.equal(everything.includes("PlayerNameMustNeverShow"), false);
});

test("items at a time carry the purchase time of the latest matching row, one row per copy held", () => {
  const { match } = syntheticBundle();
  const model = buildItemSummary(match, syntheticLaneDigest(), 800);
  assert.equal(model.state, "available");
  const axe = hero(model, OWN);
  assert.equal(axe.known, true);
  assert.deepEqual(axe.main.map((item: any) => [item.slot, item.id, item.boughtAt]), [
    [0, "item_blink", 500], [1, "item_branches", -85], [2, "item_branches", 200], [3, "item_ring_of_regen", null],
  ]);
  assert.match(axe.main[3].boughtReason, /no purchase row/);
  assert.deepEqual(axe.backpack.map((item: any) => [item.id, item.boughtAt]), [["item_boots", 650]]);
  assert.equal(axe.tp.id, "item_tpscroll");
  assert.equal(axe.tp.boughtAt, null, "the scroll has no purchase row for this hero, so its time stays unknown");
  assert.equal(axe.snapshotTime, 700);
});

test("the neutral item takes its enchantment, tier and find time from the finds rows, and only once found", () => {
  const { match } = syntheticBundle();
  const axe = hero(buildItemSummary(match, syntheticLaneDigest(), 800), OWN);
  assert.equal(axe.neutral.id, "item_mysterious_hat");
  assert.equal(axe.neutral.enchant, "Ironclad");
  assert.equal(axe.neutral.tier, 1);
  assert.equal(axe.neutral.foundAt, 420);
  assert.equal(hero(buildItemSummary(match, syntheticLaneDigest(), 400), OWN).neutral, null, "no neutral item before the 5:00 snapshot");
});

test("the snapshot is the latest one at or before the time and an earlier time says there is none", () => {
  const { match } = syntheticBundle();
  const early = hero(buildItemSummary(match, syntheticLaneDigest(), 400), OWN);
  assert.equal(early.snapshotTime, 300);
  assert.deepEqual(early.main.map((item: any) => [item.id, item.charges]), [["item_tango", 1], ["item_branches", 2], ["item_branches", 1], ["item_ring_of_regen", null]]);
  const before = hero(buildItemSummary(match, syntheticLaneDigest(), -85), OWN);
  assert.equal(before.known, false);
  assert.match(before.reason, /no inventory snapshot/);
});

test("a hero without inv is unknown with a reason, and a hero without buys keeps its items with unknown purchase times", () => {
  const { match } = syntheticBundle();
  const model = buildItemSummary(match, syntheticLaneDigest(), 800);
  const lich = hero(model, LICH);
  assert.equal(lich.known, false);
  assert.match(lich.reason, /inventory log is not in this replay/);
  assert.deepEqual([lich.main, lich.backpack, lich.tp, lich.neutral], [[], [], null, null]);
  const zeus = hero(model, ZEUS);
  assert.equal(zeus.known, true);
  assert.equal(zeus.main[0].boughtAt, null);
  assert.match(zeus.main[0].boughtReason, /purchase log is not in this replay/);
  const onlyLich = buildItemSummary(match, syntheticLaneDigest(), 800, [LICH]);
  assert.equal(onlyLich.state, "missing");
  assert.match(onlyLich.reason, /inventory log/);
});

test("a hero filter keeps only those heroes, in team order", () => {
  const { match } = syntheticBundle();
  const model = buildItemSummary(match, syntheticLaneDigest(), 800, [ZEUS, OWN]);
  assert.deepEqual(model.heroes.map((item: any) => item.heroId), [OWN, ZEUS]);
  assert.equal(buildItemSummary(match, syntheticLaneDigest(), 800, ["npc_dota_hero_nobody"]).state, "unknown");
});

test("the item table lists every item with its group, slot and a dash for an unknown purchase time", () => {
  const { match } = syntheticBundle();
  const table = itemSummaryTable(buildItemSummary(match, syntheticLaneDigest(), 800, [OWN, LICH]));
  assert.equal(table.columns.length, 5);
  const row = (item: string) => table.rows.find(cells => cells[2] === item);
  assert.deepEqual(row("Blink Dagger"), ["axe", "main", "Blink Dagger", 0, "8:20"]);
  assert.equal(row("Ring Of Regen") ?? row("Ring of Regeneration")?.[4], UNKNOWN_MARK);
  assert.deepEqual(table.rows.find(cells => cells[0] === "lich"), ["lich", UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK]);
});

test("the purchase timeline keeps every recorded row in five-minute bands with a pre-horn band and neutral finds", () => {
  const { match } = syntheticBundle();
  const model = buildPurchaseTimeline(match, syntheticLaneDigest(), [OWN, LICH], 2401);
  assert.equal(model.state, "available");
  assert.equal(model.bandSeconds, 300);
  assert.deepEqual(model.bands.slice(0, 3).map(band => band.id), ["pre", "0", "1"]);
  assert.equal(model.bands.length, 1 + 9);
  const axe = hero(model, OWN);
  assert.equal(axe.events.length, 8, "seven purchase rows and one neutral find");
  assert.deepEqual(axe.cells.pre.map((event: any) => event.id), ["item_tango", "item_branches"]);
  assert.deepEqual(axe.cells["0"].map((event: any) => event.id), ["item_branches"]);
  assert.deepEqual(axe.cells["1"].map((event: any) => [event.id, event.kind]), [["item_mysterious_hat", "neutral"], ["item_blink", "buy"]]);
  assert.deepEqual(axe.cells["3"].map((event: any) => event.id), ["item_black_king_bar", "item_recipe_black_king_bar"]);
  assert.equal(axe.cells["3"][1].kind, "recipe");
  assert.equal(axe.events.find((event: any) => event.kind === "neutral").tier, 1);
  const lich = hero(model, LICH);
  assert.equal(lich.known, false);
  assert.match(lich.reason, /purchase log is not in this replay/);
  assert.equal(model.sample, 8);
});

test("a long match widens the bands to ten minutes and a timeline with no purchase log at all says so", () => {
  const { match } = syntheticBundle();
  assert.equal(buildPurchaseTimeline(match, syntheticLaneDigest(), [OWN], 3300).bandSeconds, 600);
  const none = buildPurchaseTimeline(match, syntheticLaneDigest(), [LICH], 2401);
  assert.equal(none.state, "missing");
  assert.match(none.reason, /purchase log/);
});

test("the timeline table has one row per recorded event and a dash row for a hero without a log", () => {
  const { match } = syntheticBundle();
  const table = purchaseTimelineTable(buildPurchaseTimeline(match, syntheticLaneDigest(), [OWN, LICH], 2401));
  assert.equal(table.rows.filter(cells => cells[0] === "axe").length, 8);
  assert.deepEqual(table.rows.find(cells => cells[0] === "axe" && cells[3] === "neutral"), ["axe", "7:00", "Mysterious Hat (Ironclad · T1)", "neutral"]);
  assert.deepEqual(table.rows.find(cells => cells[0] === "lich"), ["lich", UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK]);
});

test("abilities show the level sample at the time and never an order; a missing list or sample is unknown", () => {
  const { match } = syntheticBundle();
  const at = (time: number) => buildAbilitySummary(match, syntheticLaneDigest(), time, [OWN, LICH]);
  const model = at(800);
  assert.equal(model.orderRecorded, false);
  assert.equal(model.note, ABILITY_ORDER_NOTE);
  assert.match(model.note.en, /does not record the order/);
  assert.equal(JSON.stringify(model).includes("order\":"), false, "no order field is built");
  const axe = hero(model, OWN);
  assert.deepEqual(axe.abilities.map((ability: any) => [ability.id, ability.level.value]), [
    ["axe_berserkers_call", 2], ["axe_battle_hunger", 1], ["axe_counter_helix", 0], ["axe_culling_blade", null],
  ]);
  assert.match(axe.abilities[3].level.reason, /no level samples/);
  assert.equal(hero(at(0), OWN).abilities[0].level.value, 1);
  assert.equal(hero(at(-85), OWN).abilities[0].level.value, 0);
  assert.match(hero(at(5000), OWN).abilities[0].level.reason, /outside the recorded span/);
  const lich = hero(model, LICH);
  assert.equal(lich.known, false);
  assert.match(lich.reason, /ability list is not in this replay/);
  assert.equal(buildAbilitySummary(match, syntheticLaneDigest(), 800, [LICH]).state, "missing");
  const table = abilityTable(model);
  assert.deepEqual(table.rows.find(cells => cells[1] === "Culling Blade"), ["axe", "Culling Blade", UNKNOWN_MARK]);
  assert.deepEqual(table.rows.find(cells => cells[1] === "Counter Helix"), ["axe", "Counter Helix", 0], "a real zero stays a zero");
});

test("lane members follow the digest's own lane assignment and list a hero without one with its reason", () => {
  const { members, unassigned } = laneMembers(syntheticLaneDigest());
  assert.deepEqual(members.top, { radiant: [OWN, "npc_dota_hero_earthshaker"], dire: ["npc_dota_hero_lion", "npc_dota_hero_pudge"] });
  assert.deepEqual(members.mid, { radiant: ["npc_dota_hero_drow_ranger"], dire: [ZEUS] });
  assert.deepEqual(members.bot, { radiant: ["npc_dota_hero_crystal_maiden"], dire: ["npc_dota_hero_luna", "npc_dota_hero_sniper"] });
  assert.equal(unassigned.length, 1);
  assert.equal(unassigned[0].heroId, LICH);
  assert.match(unassigned[0].reason, /roamed between lanes/);
  assert.deepEqual(laneMembers(null).unassigned, []);
});

test("the lane window is the first ten minutes, shorter for a match that ended sooner", () => {
  assert.deepEqual(laneRange(2401), [0, 600]);
  assert.deepEqual(laneRange(420), [0, 420]);
  assert.deepEqual(laneRange(null), [0, 600]);
  assert.equal(defaultLane(syntheticLaneDigest(), OWN), "top");
  assert.equal(defaultLane(syntheticLaneDigest(), "npc_dota_hero_luna"), "bot");
  assert.equal(defaultLane(syntheticLaneDigest(), LICH), "top", "an unassigned hero opens the top lane");
  assert.equal(defaultLane(null, null), "top");
});

test("tier-one towers give health only where a building track exists", () => {
  const { world } = syntheticBundle();
  const digest = syntheticLaneDigest();
  assert.deepEqual(towerStatus(world, digest, "radiant", "top"), { state: "hp", name: "dota_goodguys_tower1_top", pct: 70, destroyedAt: null, reason: null });
  assert.equal(towerStatus(world, digest, "radiant", "mid").pct, 40);
  assert.equal(towerStatus(world, digest, "dire", "top").pct, 85);
  const destroyed = towerStatus(world, digest, "dire", "mid");
  assert.equal(destroyed.state, "destroyed");
  assert.equal(destroyed.destroyedAt, 585);
  const none = towerStatus(world, digest, "dire", "bot");
  assert.equal(none.state, "unknown");
  assert.equal(none.pct, null);
  assert.match(none.reason, /no building track for this tower/);
  assert.match(towerStatus(null, digest, "radiant", "top").reason, /no building tracks/);
  assert.match(towerStatus({ tracks: [] }, digest, "radiant", "top").reason, /no building track/);
  assert.equal(towerStatus(world, digest, "radiant", "top", -5).state, "unknown", "before the first sample nothing is known");
});

test("lane figures at five and ten minutes come from the digest's per-minute rows and assists stay unknown", () => {
  const { match, world } = syntheticBundle();
  const model = buildLaneSummary(match, world, syntheticLaneDigest(), "radiant");
  assert.equal(model.state, "available");
  assert.deepEqual(model.lanes.map(lane => lane.lane), ["top", "mid", "bot"]);
  const top = model.lanes[0];
  const axe = top.radiant.rows.find((row: any) => row.heroId === OWN)!;
  assert.deepEqual([axe.m5.nw.value, axe.m5.lh.value, axe.m5.dn.value, axe.m5.k.value, axe.m5.d.value], [2500, 25, 5, 1, 0]);
  assert.deepEqual([axe.m10.nw.value, axe.m10.lh.value, axe.m10.dn.value, axe.m10.k.value, axe.m10.d.value], [4500, 50, 10, 2, 1]);
  assert.equal(axe.m10.a.value, null);
  assert.equal(axe.m10.a.reason, ASSISTS_REASON);
  assert.equal(top.radiant.totals.nw10.value, 4500 + 4530);
  assert.equal(top.radiant.tower.state, "hp");
  assert.equal(top.dire.tower.pct, 85);
  assert.equal(model.lanes[1].dire.tower.state, "destroyed");
  assert.equal(model.lanes[2].dire.tower.state, "unknown");
  assert.equal(model.lanes[2].radiant.rows.length, 1);
  assert.deepEqual(model.unassigned.map(item => item.heroId), [LICH]);
});

test("lane outcomes are experimental and unknown when the digest has none; the lead is the digest's own net-worth difference", () => {
  const { match, world } = syntheticBundle();
  const model = buildLaneSummary(match, world, syntheticLaneDigest(), null);
  const [top, mid, bot] = model.lanes;
  assert.equal(top.outcome.experimental, true);
  assert.equal(top.outcome.value, "radiant_won");
  assert.match(top.outcome.label, /เกณฑ์ชั่วคราว/);
  assert.match(mid.outcome.label, /สูสี/);
  assert.equal(bot.outcome.value, null);
  assert.equal(bot.outcome.experimental, true);
  assert.match(bot.outcome.reason, /lane boundary unknown/);
  assert.match(bot.outcome.label, /ไม่ทราบ/);
  assert.deepEqual([top.lead.value, top.lead.side], [1500, "radiant"]);
  assert.deepEqual([mid.lead.value, mid.lead.side], [-120, "dire"]);
  assert.equal(bot.lead.value, null);
  assert.match(bot.lead.reason, /lane boundary unknown/);
});

test("a match that ended before ten minutes keeps five-minute figures and marks ten-minute ones unknown", () => {
  const { match, world } = syntheticBundle();
  const digest = syntheticLaneDigest();
  digest.meta = { ...digest.meta, duration_s: 480 };
  const axe = buildLaneSummary(match, world, digest, "radiant").lanes[0].radiant.rows.find((row: any) => row.heroId === OWN)!;
  assert.equal(axe.m5.nw.value, 2500);
  assert.equal(axe.m10.nw.value, null);
  assert.match(axe.m10.nw.reason!, /ended before 10:00/);
  assert.equal(buildLaneSummary(match, world, digest, "radiant").lanes[0].radiant.totals.nw10.value, null);
});

test("a hero without per-minute rows is unknown with the digest's reason and its lane total is unknown, not a partial sum", () => {
  const { match, world } = syntheticBundle();
  const digest = syntheticLaneDigest();
  digest.heroes = digest.heroes.map((item: any) => (item.id === "npc_dota_hero_earthshaker" ? { ...item, series_per_min: null, series_per_min_reason: "no per-minute samples for this hero" } : item));
  const top = buildLaneSummary(match, world, digest, "radiant").lanes[0];
  const shaker = top.radiant.rows.find((row: any) => row.heroId === "npc_dota_hero_earthshaker")!;
  assert.equal(shaker.m10.nw.value, null);
  assert.match(shaker.m10.nw.reason!, /no per-minute samples/);
  assert.equal(top.radiant.totals.nw10.value, null);
  assert.equal(top.radiant.rows.find((row: any) => row.heroId === OWN)!.m10.nw.value, 4500, "the other hero stays known");
});

test("no digest means no lanes and a reason; no building tracks leave every tower unknown", () => {
  const { match, world } = syntheticBundle();
  const missing = buildLaneSummary(match, world, null, null);
  assert.equal(missing.state, "unknown");
  assert.match(missing.reason!, /no digest/);
  const noTracks = buildLaneSummary(match, {}, syntheticLaneDigest(), null);
  for (const lane of noTracks.lanes) for (const side of ["radiant", "dire"] as const) assert.equal(lane[side].tower.state, "unknown");
});

test("the lane table lists every hero with a dash for assists and can be limited to one lane", () => {
  const { match, world } = syntheticBundle();
  const model = buildLaneSummary(match, world, syntheticLaneDigest(), "radiant");
  const all = laneSummaryTable(model);
  assert.equal(all.columns.length, 12);
  assert.equal(all.rows.length, 2 + 2 + 1 + 1 + 1 + 2);
  const topOnly = laneSummaryTable(model, "top");
  assert.equal(topOnly.rows.length, 4);
  assert.equal(topOnly.rows.every(cells => cells[0] === "Top lane"), true);
  assert.equal(topOnly.rows.every(cells => cells[11] === UNKNOWN_MARK), true);
  assert.deepEqual(topOnly.rows[0].slice(2, 11), ["axe", 2500, 4500, 25, 5, 50, 10, 2, 1]);
});

test("the fixture's roster is the ten heroes the model sees", () => {
  assert.equal(syntheticBundle().match.heroes.length, ALL.length);
  assert.equal(RADIANT.includes(OWN), true);
});
