import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const rules = JSON.parse(readFileSync(new URL("../src/assets/game-data/7.42/rules.json", import.meta.url), "utf8"));

function groupNamed(name) {
  return [
    ...Object.values(rules.groups.radiant).flat(),
    ...Object.values(rules.groups.dire).flat(),
    ...rules.groups.ancient,
  ].find(group => group.name === name);
}

function groupGoldAtTimeZero(group) {
  return group.units.reduce((total, [unit, count]) => {
    const [min, max] = rules.fallback_bounty.units[unit];
    return { min: total.min + min * count, max: total.max + max * count };
  }, { min: 0, max: 0 });
}

test("every_group_unit_has_fallback_bounty", () => {
  const groups = [
    ...Object.values(rules.groups.radiant).flat(),
    ...Object.values(rules.groups.dire).flat(),
    ...rules.groups.ancient,
  ];
  for (const group of groups) {
    for (const [unitId] of group.units) {
      assert.ok(Object.hasOwn(rules.fallback_bounty.units, unitId), `${group.name} references missing fallback bounty ${unitId}`);
    }
  }
});

test("all_28_camps_have_size_and_zone", () => {
  assert.equal(rules.camps.length, 28);
  assert.ok(rules.camps.every(camp => ["small", "medium", "large", "ancient"].includes(camp.size)));
  assert.ok(rules.camps.every(camp => /^([RD][1-6])$/.test(camp.zone)));
});

test("spot_checks_at_t0", () => {
  assert.deepEqual(groupGoldAtTimeZero(groupNamed("Eimermole")), { min: 92, max: 104 });
  assert.deepEqual(groupGoldAtTimeZero(groupNamed("Ogre Seal")), { min: 144, max: 160 });
});

test("lane_schedule_matches_lane_rules", () => {
  assert.equal(rules.lane.wave_every_s, 30);
  assert.deepEqual(rules.lane.melee, { "0": 3, "900": 4, "2700": 5 });
  assert.deepEqual(rules.lane.ranged, { "0": 1, "2100": 2 });
  assert.deepEqual(rules.lane.flagbearer, {
    "120": { first_wave: 5, every_n_waves: 2 },
    "1800": { first_wave: 61, every_n_waves: 1 },
  });
  assert.deepEqual(rules.lane.siege, {
    "300": { first_wave: 11, every_n_waves: 10, count: 1 },
    "1800": { first_wave: 61, every_n_waves: 5, count: 1 },
    "3600": { first_wave: 121, every_n_waves: 5, count: 2 },
  });
});

test("every_block_has_a_source", () => {
  for (const block of Object.keys(rules).filter(key => key !== "sources")) {
    assert.ok(rules.sources[block], `missing source for ${block}`);
  }
});

test("flooded_frogs_remain_unknown_when_the_approved_notes_have_no_unit_list", () => {
  assert.ok(rules.flooded.length > 0);
  assert.ok(rules.flooded.every(group => group.position_known === false));
  assert.ok(rules.flooded.every(group => group.units === null && typeof group.reason === "string" && group.reason.length > 0));
});

test("conflict_labels_are_the_thai_needs_check_mark", () => {
  assert.ok(rules.needs_check.length > 0);
  for (const entry of rules.needs_check) {
    assert.equal(entry.label, "ต้องตรวจ");
  }
});

import { sourceLabelId } from "../src/gamedata/gameDataViewModel.mjs";
import { GAME_DATA_COPY } from "../src/copy.ts";

test("lane_paths_are_sourced_or_explicitly_unknown", () => {
  for (const lane of ["top", "mid", "bot"]) for (const side of ["radiant", "dire"]) {
    const path = rules.lane.paths[lane][side];
    assert.ok(path, `${lane}.${side} exists`);
    const hasValue = typeof path.length_to_river === "number" || typeof path.observed_travel_s === "number";
    if (hasValue) {
      assert.ok(rules.sources.lane_paths?.source, `${lane}.${side} has a value, so it needs a named source`);
    } else {
      assert.equal(path.length_to_river, null);
      assert.equal(path.observed_travel_s, null);
      assert.equal(typeof path.reason, "string");
      assert.ok(path.reason.length > 0);
    }
  }
  assert.ok(["verified", "unverified"].includes(rules.lane.speed_modifiers.status));
  assert.ok("source" in rules.sources.lane_paths);
});

test("every_needs_check_source_has_a_copy_key", () => {
  const raw = rules.needs_check.flatMap(row => row.kind === "camp_group_total"
    ? [row.game_file_total.source, row.liquipedia_total.source]
    : [row.game_source, row.conflicting_source]);
  for (const source of raw) {
    const id = sourceLabelId(source);
    assert.notEqual(id, "unknown_source", source);
    assert.ok(GAME_DATA_COPY.th.sourceLabels[id], `th ${id}`);
    assert.ok(GAME_DATA_COPY.en.sourceLabels[id], `en ${id}`);
  }
});

test("camp_codes_are_unique_zone_ordinals", () => {
  const codes = rules.camps.map(camp => camp.code);
  assert.equal(new Set(codes).size, codes.length, "codes are unique");
  assert.equal(new Set(rules.camps.map(camp => camp.id)).size, rules.camps.length, "numeric ids stay unique");
  for (const camp of rules.camps) {
    assert.match(camp.code, /^[RD]\d+-\d+$/, `camp ${camp.id}`);
    assert.match(camp.zone, /^[RD]\d+$/);
    const inZone = rules.camps.filter(other => other.zone === camp.zone).map(other => other.id).sort((a, b) => a - b);
    assert.equal(camp.code, `${camp.zone}-${inZone.indexOf(camp.id) + 1}`, `camp ${camp.id} follows zone order by id`);
  }
  assert.deepEqual(rules.camps.filter(camp => camp.zone === "R1").map(camp => camp.code).sort(), ["R1-1", "R1-2", "R1-3"]);
});
