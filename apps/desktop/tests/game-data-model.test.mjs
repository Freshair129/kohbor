import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
  laneGoldPerMinute,
  laneWaveAt,
  laneWaveGold,
  mergeGameData,
  neutralStatsAt,
} from "../src/gamedata/gameDataModel.mjs";

const rules = JSON.parse(readFileSync(new URL("../src/assets/game-data/7.42/rules.json", import.meta.url), "utf8"));

const units = {
  melee: { bounty_gold_min: 34, bounty_gold_max: 39, bounty_xp: 57 },
  ranged: { bounty_gold_min: 43, bounty_gold_max: 52, bounty_xp: 69 },
  siege: { bounty_gold_min: 59, bounty_gold_max: 72, bounty_xp: 88 },
  flagbearer: { bounty_gold_min: 34, bounty_gold_max: 39, bounty_xp: 57 },
};

test("merge_without_snapshot_uses_fallback_bounty_with_label", () => {
  const merged = mergeGameData(null, rules);
  const kobold = merged.units.kobold;
  assert.equal(kobold.bounty_gold_min, 6);
  assert.equal(kobold.bounty_gold_max, 8);
  assert.equal(kobold.bounty_xp, 18);
  assert.equal(kobold.source, "fallback");
  assert.equal(merged.fallbackBuild, 6997);
  assert.equal(merged.gameBuild, null);
});

test("build_mismatch_sets_warning", () => {
  const merged = mergeGameData({ available: true, game_build: 7001, units: {} }, rules);
  assert.deepEqual(merged.buildMismatch, { patch: "7.42", fallbackBuild: 6997, installedBuild: 7001 });
});

test("neutral_stats_scale_and_cap", () => {
  const base = {
    hp: 1100,
    armor: 1,
    damage_min: 10,
    damage_max: 15,
    bounty_gold_min: 49,
    bounty_gold_max: 51,
    bounty_xp: 40,
  };
  assert.deepEqual(neutralStatsAt(base, 450, rules), {
    hp: 1130,
    armor: 1.5,
    damage_min: 13,
    damage_max: 18,
    attack_speed_bonus: 5,
    xp: 44,
    gold_min: 50,
    gold_max: 51,
    grown: true,
  });
  const capped = neutralStatsAt(base, 300 * 60, rules);
  assert.equal(capped.hp, 2000);
  assert.equal(capped.armor, 16);
  assert.equal(capped.damage_min, 100);
  assert.equal(capped.attack_speed_bonus, 150);
  assert.equal(capped.xp, 160);
  assert.equal(capped.gold_min, 64);
  assert.equal(capped.gold_max, 66);
});

test("lane_wave_composition_by_minute", () => {
  assert.deepEqual(laneWaveAt(0, rules), { waveNumber: 1, melee: 3, ranged: 1, flagbearer: 0, siege: 0 });
  assert.deepEqual(laneWaveAt(120, rules), { waveNumber: 5, melee: 2, ranged: 1, flagbearer: 1, siege: 0 });
  assert.equal(laneWaveAt(150, rules).flagbearer, 0);
  assert.equal(laneWaveAt(300, rules).siege, 1);
  assert.equal(laneWaveAt(330, rules).siege, 0);
  assert.equal(laneWaveAt(900, rules).melee, 3);
  assert.equal(laneWaveAt(1800, rules).flagbearer, 1);
  assert.equal(laneWaveAt(2100, rules).ranged, 2);
  assert.equal(laneWaveAt(2700, rules).melee, 4);
  assert.equal(laneWaveAt(3600, rules).siege, 2);
});

test("lane_gold_growth", () => {
  const oneMelee = { waveNumber: 1, melee: 1, ranged: 0, flagbearer: 0, siege: 0 };
  const oneRanged = { waveNumber: 1, melee: 0, ranged: 1, flagbearer: 0, siege: 0 };
  const melee = laneWaveGold(oneMelee, 450, units, rules);
  const ranged = laneWaveGold(oneRanged, 450, units, rules);
  const siege = laneWaveGold({ waveNumber: 1, melee: 0, ranged: 0, flagbearer: 0, siege: 1 }, 450, units, rules);
  assert.deepEqual([melee.goldMin, melee.goldMax], [35, 40]);
  assert.deepEqual([ranged.goldMin, ranged.goldMax], [46, 55]);
  assert.deepEqual([siege.goldMin, siege.goldMax], [59, 72]);
});

test("flagbearer_bonus", () => {
  const result = laneWaveGold({ waveNumber: 5, melee: 0, ranged: 0, flagbearer: 1, siege: 0 }, 120, units, rules);
  assert.equal(result.flagbearerBonusMean, 46.5);
  assert.equal(result.goldMean, 2 * ((34 + 39) / 2) + 10);
});

test("lane_gold_per_minute_sums_the_two_spawn_windows", () => {
  assert.deepEqual(laneGoldPerMinute(0, units, rules), {
    goldMin: 290,
    goldMax: 338,
    goldMean: 314,
    xp: 480,
    flagbearerBonusMean: 0,
  });
});

test("flagbearer_bonus_uses_the_grown_bounty", () => {
  // 15:00 = 2 upgrades, so flagbearer gold is 36-41 (+1 per upgrade).
  const result = laneWaveGold({ waveNumber: 31, melee: 0, ranged: 0, flagbearer: 1, siege: 0 }, 900, units, rules);
  assert.equal(result.flagbearerBonusMean, 10 + (36 + 41) / 2);
  assert.equal(result.goldMean, 2 * ((36 + 41) / 2) + 10);
});
