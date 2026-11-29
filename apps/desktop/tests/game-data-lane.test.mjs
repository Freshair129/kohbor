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
