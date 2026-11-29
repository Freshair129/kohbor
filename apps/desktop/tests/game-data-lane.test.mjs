import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { laneConflictRows, laneUnitAtTime, laneViewRows, laneWaveGoldForView } from "../src/gamedata/gameDataViewModel.mjs";

const rules = JSON.parse(readFileSync(new URL("../src/assets/game-data/7.42/rules.json", import.meta.url), "utf8"));

test("lane_view_rows_match_model", () => {
  const laneRules = { lane: { unit_ids: { melee: { radiant: "r", dire: "d" } } }, needs_check: [] };
  const same = { r: { hp: 100, bounty_gold_min: 1 }, d: { hp: 100, bounty_gold_min: 1 } };
  assert.deepEqual(laneViewRows("melee", laneRules, same, true).map(row => row.side), ["both"]);
  const different = { ...same, d: { hp: 100, bounty_gold_min: 0 } };
  assert.deepEqual(laneViewRows("melee", laneRules, different, true).map(row => row.side), ["radiant", "dire"]);
});

test("needs_check_marks_flagbearer_xp", () => {
  const rows = laneConflictRows(rules, "flagbearer");
  const conflict = rows.find(row => row.field === "flagbearer_xp");
  assert.ok(conflict);
  assert.equal(conflict.label, "ต้องตรวจ");
  assert.equal(conflict.gameValue, 57);
  assert.equal(conflict.conflictingValue, 60);
  assert.ok(conflict.gameSource);
  assert.ok(conflict.conflictingSource);
});

test("Dire mega siege bounty conflict keeps zero and the rules source together", () => {
  const rows = laneConflictRows(rules, "mega_siege");
  const conflict = rows.find(row => row.field === "dire_mega_siege_bounty");
  assert.ok(conflict);
  assert.equal(conflict.label, "ต้องตรวจ");
  assert.deepEqual(conflict.gameValue, [0, 0, 0]);
  assert.deepEqual(conflict.conflictingValue, [59, 72, 88]);
  assert.ok(conflict.gameSource);
  assert.ok(conflict.conflictingSource);
});

test("lane creep card bounties apply the selected growth interval", () => {
  const unit = { bounty_gold_min: 10, bounty_gold_max: 12, bounty_xp: 50 };
  const modelRules = { lane: { creep_upgrade_every_s: 450, gold_growth: { melee: 1 }, xp_growth: { melee: 0 } } };
  assert.deepEqual(laneUnitAtTime("melee", unit, 900, modelRules), {
    bounty_gold_min: 12, bounty_gold_max: 14, bounty_xp: 50, bounty: [12, 14, 50],
  });
});

test("60:00 wave gold uses mega siege bounty and preserves the Dire zero conflict", () => {
  const laneRules = {
    lane: {
      creep_upgrade_every_s: 450,
      gold_growth: { siege: 0 }, xp_growth: {}, flagbearer_bonus: { flat: 10, bounty_pct: 100 },
      unit_ids: { mega_siege: { radiant: "radiant-mega", dire: "dire-mega" } },
    },
    fallback_bounty: { units: {} },
  };
  const units = {
    "radiant-mega": [59, 72, 88],
    "dire-mega": [0, 0, 0],
  };
  const wave = { waveNumber: 121, melee: 0, ranged: 0, flagbearer: 0, siege: 2 };
  const radiant = laneWaveGoldForView(wave, 3600, units, { ...laneRules, lane: { ...laneRules.lane, unit_ids: { mega_siege: "radiant-mega" } } });
  const dire = laneWaveGoldForView(wave, 3600, units, { ...laneRules, lane: { ...laneRules.lane, unit_ids: { mega_siege: "dire-mega" } } });
  assert.deepEqual([radiant.goldMin, radiant.goldMax, radiant.xp], [118, 144, 176]);
  assert.deepEqual([dire.goldMin, dire.goldMax, dire.xp], [0, 0, 0]);
});

import { laneWaveAt as modelWaveAt, laneRuleChangeTimes, mergeGameData } from "../src/gamedata/gameDataModel.mjs";
import { laneRulesForSide, laneWaveBreakdown, laneWaveCards, sourceLabelId } from "../src/gamedata/gameDataViewModel.mjs";

const merged = mergeGameData(null, rules);

test("wave_cards_return_eleven_from_first_wave", () => {
  for (const side of ["radiant", "dire"]) {
    const sideRules = laneRulesForSide(rules, side);
    // Waves 10..20 cross the 7:30 upgrade (wave 16 spawns at 7:30).
    const cards = laneWaveCards(10, 11, merged.units, sideRules);
    assert.equal(cards.length, 11);
    assert.deepEqual(cards.map(card => card.number), [10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]);
    for (const card of cards) {
      const spawn = (card.number - 1) * rules.lane.wave_every_s;
      assert.equal(card.spawnSeconds, spawn);
      const expected = laneWaveGoldForView(modelWaveAt(spawn, sideRules), spawn, merged.units, sideRules);
      assert.deepEqual(card.gold, { min: expected.goldMin, max: expected.goldMax, mean: expected.goldMean });
      assert.equal(card.xp, expected.xp);
    }
    const before = cards.find(card => card.number === 14);
    const after = cards.find(card => card.number === 16);
    assert.notDeepEqual(before.gold, after.gold, "gold must be computed at each wave's own spawn time");
  }
});

test("breakdown_rows_sum_to_wave_total", () => {
  const times = [0, 120, 300, 900, 1800, 2100, 2700, 3600];
  for (const side of ["radiant", "dire"]) {
    const sideRules = laneRulesForSide(rules, side);
    for (const seconds of times) {
      const wave = seconds / rules.lane.wave_every_s + 1;
      const breakdown = laneWaveBreakdown(wave, merged.units, sideRules);
      const parts = [...breakdown.rows.map(row => row.gold), ...(breakdown.bonus ? [breakdown.bonus.gold] : [])];
      const min = parts.reduce((sum, part) => sum + part[0], 0);
      const max = parts.reduce((sum, part) => sum + part[1], 0);
      const xp = breakdown.rows.reduce((sum, row) => sum + row.xp, 0);
      assert.equal(min, breakdown.total.goldMin, `${side} ${seconds} min`);
      assert.equal(max, breakdown.total.goldMax, `${side} ${seconds} max`);
      assert.equal(xp, breakdown.total.xp, `${side} ${seconds} xp`);
      const expected = laneWaveGoldForView(modelWaveAt(seconds, sideRules), seconds, merged.units, sideRules);
      assert.deepEqual(breakdown.total, expected);
    }
  }
  const sixty = laneWaveBreakdown(121, merged.units, laneRulesForSide(rules, "dire"));
  const siege = sixty.rows.find(row => row.type === "siege");
  assert.equal(siege.unitType, "mega_siege");
  assert.equal(siege.count, 2);
  assert.equal(siege.unitId, rules.lane.unit_ids.mega_siege.dire);
  assert.deepEqual(siege.needsCheck, ["dire_mega_siege_bounty"]);
  const flag = laneWaveBreakdown(5, merged.units, laneRulesForSide(rules, "radiant"));
  assert.ok(flag.bonus && flag.bonus.count === 1);
  assert.deepEqual(flag.rows.find(row => row.type === "flagbearer").needsCheck, ["flagbearer_xp"]);
});

test("rule_change_times_match_schedule", () => {
  assert.deepEqual(laneRuleChangeTimes(rules), [0, 120, 300, 900, 1800, 2100, 2700, 3600]);
});

test("lane needs-check sources map to source ids, not raw strings", () => {
  for (const row of rules.needs_check.filter(entry => entry.kind !== "camp_group_total")) {
    assert.notEqual(sourceLabelId(row.game_source), "unknown_source", row.game_source);
    assert.notEqual(sourceLabelId(row.conflicting_source), "unknown_source", row.conflicting_source);
  }
  assert.equal(sourceLabelId("something else"), "unknown_source");
});

import { laneMoveSpeedFromUnits, laneWaveArrivalSeconds } from "../src/gamedata/gameDataModel.mjs";

function fixtureRules({ length = 3000, observed = null, status = "unverified" } = {}) {
  const path = { length_to_river: length, observed_travel_s: observed, reason: length === null && observed === null ? "not_sourced" : null };
  return {
    ...rules,
    lane: { ...rules.lane, paths: { top: { radiant: path, dire: path }, mid: { radiant: path, dire: path }, bot: { radiant: path, dire: path } }, speed_modifiers: { status } },
  };
}
const speed300 = { source: "fixture", build: 1, melee: { radiant: 300, dire: 300 } };

test("arrival_unknown_without_path", () => {
  const unsourced = fixtureRules({ length: null });
  for (const lane of ["top", "mid", "bot"]) for (const side of ["radiant", "dire"]) {
    const arrival = laneWaveArrivalSeconds({ waveNumber: 11, lane, side }, speed300, unsourced);
    assert.equal(arrival.reason, "lane_path_unknown");
    assert.equal(arrival.arrivalSeconds, null);
    assert.equal(arrival.spawnSeconds, 300);
  }
});

test("arrival_uses_the_replay_measurement_in_rules", () => {
  // rules.json lane.paths holds replay-derived values: observed travel where a wave reached the river midpoint
  // before meeting the enemy, the measured length only where it never did.
  assert.equal(rules.sources.lane_paths.source, "replay.measurement");
  for (const lane of ["top", "mid", "bot"]) for (const side of ["radiant", "dire"]) {
    const path = rules.lane.paths[lane][side];
    assert.equal(typeof path.length_to_river, "number", `${lane}.${side} length`);
    const arrival = laneWaveArrivalSeconds({ waveNumber: 2, lane, side }, speed300, rules);
    assert.equal(arrival.spawnSeconds, 30);
    if (typeof path.observed_travel_s === "number") {
      assert.equal(arrival.basis, "observed");
      assert.equal(arrival.arrivalSeconds, 30 + path.observed_travel_s);
    } else {
      // Off-lane side: the wave meets the enemy before the river, so the clash is shown, never length / speed.
      assert.equal(path.reason, "wave_meets_enemy_before_river");
      assert.equal(arrival.basis, "clash");
      assert.equal(arrival.clashSeconds, rules.lane.paths[lane].clash.observed_s);
      assert.equal(arrival.arrivalSeconds, null);
      assert.equal(arrival.needsCheck, true, "side lanes stay needs-check while speed modifiers are unverified");
    }
  }
});

test("arrival_unknown_without_speed", () => {
  const fixture = fixtureRules();
  assert.equal(laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side: "radiant" }, null, fixture).reason, "move_speed_unknown");
  const missing = { source: "fixture", build: 1, melee: { radiant: null, dire: 300 } };
  assert.equal(laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side: "radiant" }, missing, fixture).reason, "move_speed_unknown");
  assert.equal(laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side: "dire" }, missing, fixture).reason, null);
});

test("arrival_computed_from_fixture_path_and_speed", () => {
  const arrival = laneWaveArrivalSeconds({ waveNumber: 11, lane: "mid", side: "dire" }, speed300, fixtureRules({ length: 3000 }));
  assert.deepEqual(arrival, {
    spawnSeconds: 300, travelSeconds: 10, arrivalSeconds: 310, basis: "computed", clashSeconds: null, speed: 300, pathLength: 3000,
    speedSource: { source: "fixture", build: 1 }, needsCheck: false, reason: null,
  });
});

test("arrival_prefers_observed", () => {
  const arrival = laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side: "radiant" }, null, fixtureRules({ length: null, observed: 24 }));
  assert.equal(arrival.basis, "observed");
  assert.equal(arrival.arrivalSeconds, 24);
  assert.equal(arrival.needsCheck, false);
  const disagree = laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side: "radiant" }, speed300, fixtureRules({ length: 3000, observed: 24 }));
  assert.equal(disagree.basis, "observed");
  assert.equal(disagree.needsCheck, true, "observed 24 s and computed 10 s differ by more than 1 s");
});

test("arrival_flags_unverified_modifiers", () => {
  const fixture = fixtureRules();
  assert.equal(laneWaveArrivalSeconds({ waveNumber: 1, lane: "top", side: "radiant" }, speed300, fixture).needsCheck, true);
  assert.equal(laneWaveArrivalSeconds({ waveNumber: 1, lane: "bot", side: "dire" }, speed300, fixture).needsCheck, true);
  assert.equal(laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side: "radiant" }, speed300, fixture).needsCheck, false);
  assert.equal(laneWaveArrivalSeconds({ waveNumber: 1, lane: "top", side: "radiant" }, speed300, fixtureRules({ status: "verified" })).needsCheck, false);
});

test("arrival_never_uses_a_default_speed", () => {
  const fixture = fixtureRules();
  const ids = rules.lane.unit_ids.melee;
  const noSpeed = laneMoveSpeedFromUnits({ [ids.radiant]: { hp: 550 }, [ids.dire]: { move_speed: 0 } }, fixture, { source: "fixture", build: 1 });
  assert.deepEqual(noSpeed.melee, { radiant: null, dire: null });
  for (const side of ["radiant", "dire"]) {
    const arrival = laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side }, noSpeed, fixture);
    assert.equal(arrival.reason, "move_speed_unknown");
    assert.equal(arrival.speed, null);
    assert.equal(arrival.arrivalSeconds, null);
  }
  const fromUnits = laneMoveSpeedFromUnits({ [ids.radiant]: { move_speed: 325 } }, fixture, { source: "installed_game", build: 6997 });
  assert.deepEqual(fromUnits, { source: "installed_game", build: 6997, melee: { radiant: 325, dire: null } });
  const model = readFileSync(new URL("../src/gamedata/gameDataModel.mjs", import.meta.url), "utf8");
  const body = model.slice(model.indexOf("export function laneWaveArrivalSeconds"));
  assert.doesNotMatch(body, /\?\?\s*\d|\|\|\s*\d/, "no numeric default in the arrival function");
});

test("wave cards carry the arrival of their own wave", () => {
  const fixture = fixtureRules();
  const cards = laneWaveCards(1, 11, merged.units, laneRulesForSide(fixture, "radiant"), {
    arrival: waveNumber => laneWaveArrivalSeconds({ waveNumber, lane: "mid", side: "radiant" }, speed300, fixture),
  });
  assert.deepEqual(cards.map(card => card.arrival.arrivalSeconds), cards.map(card => card.spawnSeconds + 10));
});
