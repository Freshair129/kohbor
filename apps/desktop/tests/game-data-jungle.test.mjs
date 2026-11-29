import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  campTooltipRows,
  creepCardRows,
  filterCreepUnits,
  gameDataUnitIds,
} from "../src/gamedata/gameDataViewModel.mjs";

const rules = JSON.parse(readFileSync(new URL("../src/assets/game-data/7.42/rules.json", import.meta.url), "utf8"));

test("creep_card_rows_use_unknown_dash", () => {
  const rows = creepCardRows(null, 0, rules, false);
  assert.ok(rows.length >= 12);
  assert.ok(rows.every(row => row.value === null && row.reason === "game_unavailable"));
});

test("tooltip_groups_list_portrait_ids_and_counts", () => {
  const groups = [{ name: "Mixed", units: [["alpha", 2], ["beta", 1]], chance: 0.5 }];
  const rows = campTooltipRows(groups, { alpha: [10, 20, 3], beta: [7, 7, 2] }, 0);
  assert.deepEqual(rows[0].units, [{ id: "alpha", count: 2 }, { id: "beta", count: 1 }]);
  assert.deepEqual(rows[0].gold, { min: 27, max: 47 });
  assert.equal(rows[0].chance, 0.5);
});

test("panel_search_matches_thai_and_english", () => {
  const units = [
    { id: "kobold", name_th: "โคบอลด์", name_en: "Kobold" },
    { id: "centaur", name_th: "เซนทอร์", name_en: "Centaur" },
  ];
  assert.deepEqual(filterCreepUnits(units, "โคบอลด์").map(unit => unit.id), ["kobold"]);
  assert.deepEqual(filterCreepUnits(units, "Centaur").map(unit => unit.id), ["centaur"]);
});

test("snapshot request ids include grouped units, summons and every lane side", () => {
  const ids = gameDataUnitIds(rules);
  for (const group of [...Object.values(rules.groups.radiant).flat(), ...Object.values(rules.groups.dire).flat(), ...rules.groups.ancient]) {
    for (const [id] of group.units) assert.ok(ids.includes(id), id);
  }
  for (const [parent, children] of Object.entries(rules.summons)) {
    assert.ok(ids.includes(parent));
    for (const id of children) assert.ok(ids.includes(id));
  }
  for (const mapping of Object.values(rules.lane.unit_ids)) {
    for (const id of Object.values(mapping)) assert.ok(ids.includes(id));
  }
});
