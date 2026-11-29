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

import { mergeGameData, neutralTierAt, routeTotals, zoneGoldTotals } from "../src/gamedata/gameDataModel.mjs";
import { campChanceSummary, campOverviewByZone, creepDisplayName, nearestCampInDirection, routeLegs } from "../src/gamedata/gameDataViewModel.mjs";

const jungleData = { ...rules, units: mergeGameData(null, rules).units };

test("overview_zone_totals_equal_zoneGoldTotals", () => {
  for (const seconds of [0, 450, 1800]) {
    const totals = zoneGoldTotals(rules.camps, jungleData, seconds);
    const overview = campOverviewByZone(rules.camps, jungleData, seconds);
    assert.deepEqual(overview.map(zone => zone.zone).sort(), Object.keys(totals).sort());
    for (const zone of overview) {
      assert.deepEqual(zone.total, totals[zone.zone]);
      assert.equal(zone.camps.length, totals[zone.zone].campCount);
      assert.equal(zone.side, zone.zone.startsWith("R") ? "radiant" : "dire");
      const sum = zone.camps.reduce((total, entry) => total + entry.gold.mean, 0);
      assert.ok(Math.abs(sum - totals[zone.zone].mean) < 1e-9);
    }
  }
});

test("route_legs_sum_to_route_distance", () => {
  const route = [0, 1, 11, 999, 3, 0];
  const legs = routeLegs(route, rules.camps);
  const sum = legs.reduce((total, leg) => total + leg.distance, 0);
  assert.ok(Math.abs(sum - routeTotals(route, rules.camps, jungleData, 0).distance) < 1e-9);
  assert.equal(legs.length, 3, "an unknown camp breaks the line like routeTotals does");
});

test("display_name_marks_unit_id_fallback", () => {
  assert.deepEqual(creepDisplayName({ name_th: "โคบอลด์", name_en: "Kobold" }, "npc_dota_neutral_kobold", "th"), { text: "โคบอลด์", source: "game" });
  assert.deepEqual(creepDisplayName({ name_th: null, name_en: "Kobold" }, "npc_dota_neutral_kobold", "th"), { text: "Kobold", source: "game" });
  assert.deepEqual(creepDisplayName(null, "npc_dota_neutral_centaur_outrunner", "en"), { text: "Centaur Outrunner", source: "unit_id" });
});

test("chance_summary_matches_group_count", () => {
  assert.deepEqual(campChanceSummary(3), { first: 1 / 3, later: 1 / 2, groups: 3 });
  assert.deepEqual(campChanceSummary(1), { first: 1, later: null, groups: 1 });
  assert.deepEqual(campChanceSummary(0), { first: null, later: null, groups: 0 });
});

test("nearest_camp_in_direction", () => {
  const camps = [
    { id: 1, x: 0, y: 0 }, { id: 2, x: 10, y: 0 }, { id: 3, x: 10, y: 10 }, { id: 4, x: -6, y: 0 }, { id: 5, x: 0, y: -20 },
  ];
  const project = camp => ({ x: camp.x, y: camp.y });
  assert.equal(nearestCampInDirection(1, "right", camps, project), 2);
  assert.equal(nearestCampInDirection(1, "left", camps, project), 4);
  assert.equal(nearestCampInDirection(1, "down", camps, project), 3);
  assert.equal(nearestCampInDirection(1, "up", camps, project), 5);
  assert.equal(nearestCampInDirection(5, "up", camps, project), null);
  assert.equal(nearestCampInDirection(99, "up", camps, project), null);
});

test("neutral_tier_boundaries", () => {
  assert.deepEqual(neutralTierAt(449, rules), { upgrades: 0, nextAtSeconds: 450 });
  assert.deepEqual(neutralTierAt(450, rules), { upgrades: 1, nextAtSeconds: 900 });
  assert.deepEqual(neutralTierAt(30 * 450 + 1000, rules), { upgrades: 30, nextAtSeconds: null });
});

import { campCode, campMarkerDiameter } from "../src/gamedata/gameDataViewModel.mjs";

test("camp markers are small with four distinct size steps", () => {
  for (const side of [540, 852]) {
    const sizes = ["small", "medium", "large", "ancient"].map(size => campMarkerDiameter(size, side));
    assert.deepEqual([...sizes].sort((a, b) => a - b), sizes);
    assert.equal(new Set(sizes).size, 4);
    assert.ok(sizes.at(-1) <= 20, `largest marker ${sizes.at(-1)} px at ${side}`);
  }
  assert.deepEqual(["small", "medium", "large", "ancient"].map(size => campMarkerDiameter(size, 540)), [10, 12, 14, 16]);
  assert.deepEqual(["small", "medium", "large", "ancient"].map(size => campMarkerDiameter(size, 852)), [13, 15, 18, 20]);
  const css = readFileSync(new URL("../src/gamedata/gameData.css", import.meta.url), "utf8");
  assert.match(css, /\.gamedata-marker \{[^}]*width: max\(24px, var\(--gamedata-marker/, "24 px hit target");
});

test("camp code is the display label, the id stays the key", () => {
  assert.equal(campCode({ id: 3, code: "R1-1" }), "R1-1");
  assert.equal(campCode(rules.camps.find(camp => camp.id === 4)), "R1-2");
  for (const file of ["JungleMap.tsx", "CampCard.tsx", "CampOverview.tsx", "RoutePanel.tsx", "CreepCard.tsx"]) {
    assert.match(readFileSync(new URL(`../src/gamedata/${file}`, import.meta.url), "utf8"), /campCode\(/, file);
  }
});
