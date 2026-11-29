import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
  campExpectedGold,
  groupGoldRange,
  readSavedJungleRoutes,
  routeTotals,
  upsertSavedJungleRoute,
  writeSavedJungleRoutes,
  upgradeCount,
  zoneGoldTotals,
} from "../src/gamedata/gameDataModel.mjs";
import {
  markerDiameter,
  observedCampGold,
  ownJungleRoute,
  squareMapGeometry,
} from "../src/analytics/jungleMapModel.mjs";

const rules = JSON.parse(readFileSync(new URL("../src/assets/game-data/7.42/rules.json", import.meta.url), "utf8"));
const data = { ...rules, units: rules.fallback_bounty.units };
const allGroups = [
  ...Object.values(data.groups.radiant).flat(),
  ...Object.values(data.groups.dire).flat(),
  ...data.groups.ancient,
];

const tinyData = {
  units: { a: [10, 20, 0], b: [30, 30, 0] },
  groups: {
    radiant: { small: [{ name: "A", units: [["a", 1]] }, { name: "B", units: [["b", 1]] }], medium: [], large: [] },
    dire: { small: [], medium: [], large: [] },
    ancient: [],
  },
};
const tinyCamps = [
  { id: 1, x: 0, y: 0, size: "small", zone: "R1" },
  { id: 2, x: 3, y: 4, size: "small", zone: "R1" },
  { id: 3, x: 3, y: 8, size: "small", zone: "R2" },
];

function groupNamed(name) {
  return allGroups.find(group => group.name === name);
}

test("map geometry keeps the canvas, image, and marker layer on the same square", () => {
  const at1366 = squareMapGeometry(548, 504);
  assert.equal(at1366.size, 504);
  assert.deepEqual(at1366.canvas, { width: 504, height: 504 });
  assert.deepEqual(at1366.image, at1366.canvas);
  assert.deepEqual(at1366.markerLayer, at1366.image);

  const widerPanel = squareMapGeometry(1080, 820);
  assert.equal(widerPanel.size, 820);
  assert.deepEqual(widerPanel.canvas, { width: 820, height: 820 });
  assert.deepEqual(widerPanel.image, widerPanel.canvas);
  assert.deepEqual(widerPanel.markerLayer, widerPanel.image);
});

test("marker sizes scale with the map while preserving size order and a 20px hit target", () => {
  const at504 = ["small", "medium", "large", "ancient"].map(size => markerDiameter(size, 504));
  const at820 = ["small", "medium", "large", "ancient"].map(size => markerDiameter(size, 820));
  assert.deepEqual(at504, [20, 23, 25, 28]);
  assert.ok(at504.every(value => value >= 20));
  assert.ok(at504.every((value, index) => index === 0 || at504[index - 1] < value));
  assert.ok(at820.every((value, index) => index === 0 || at820[index - 1] < value));
  assert.ok(at820.every((value, index) => value > at504[index]));
  for (let mapSize = 0; mapSize <= 2000; mapSize += 1) {
    const sizes = ["small", "medium", "large", "ancient"].map(size => markerDiameter(size, mapSize));
    assert.ok(sizes.every(value => value >= 20));
    assert.ok(sizes.every((value, index) => index === 0 || sizes[index - 1] < value));
  }
});

test("7.42 gold scaling follows the 450-second boundary and the 60-minute limit", () => {
  assert.equal(upgradeCount(0), 0);
  assert.deepEqual(groupGoldRange(groupNamed("Eimermole"), data.units, 0), { min: 92, max: 104 });
  assert.deepEqual(groupGoldRange(groupNamed("Eimermole"), data.units, 449), { min: 92, max: 104 });
  assert.deepEqual(groupGoldRange(groupNamed("Eimermole"), data.units, 450), { min: 94, max: 104 });
  assert.deepEqual(groupGoldRange(groupNamed("Eimermole"), data.units, 900), { min: 94, max: 106 });
  assert.equal(upgradeCount(3600), 8);
  assert.equal(upgradeCount(99999), 30);
  assert.deepEqual(groupGoldRange(groupNamed("Eimermole"), data.units, 3600), { min: 100, max: 112 });
});

test("group chances distinguish first spawn and later spawns", () => {
  const camp = { id: 1, x: 0, y: 0, size: "small", zone: "R1" };
  const result = campExpectedGold(camp, tinyData, tinyCamps, 0);
  assert.deepEqual(result.chance, { first: 0.5, later: 1, laterAvailableGroups: 1 });
  assert.deepEqual(campExpectedGold({ ...camp, id: 3 }, { ...tinyData, groups: { ...tinyData.groups, radiant: { ...tinyData.groups.radiant, small: [{ name: "A", units: [["a", 1]] }] } } }, tinyCamps, 0).chance,
    { first: 1, later: null, laterAvailableGroups: 0 });
});

test("zone totals sum the minimum, group-mean and maximum for its camps", () => {
  const totals = zoneGoldTotals(tinyCamps, tinyData, 0);
  assert.deepEqual(totals.R1, { min: 20, mean: 45, max: 60, campCount: 2, reason: null });
  assert.deepEqual(totals.R2, { min: 10, mean: 22.5, max: 30, campCount: 1, reason: null });
});

test("routes handle empty, single-camp and multi-camp distances", () => {
  assert.deepEqual(routeTotals([], tinyCamps, tinyData, 0), { expectedGold: 0, distance: 0, walkSeconds: 0 });
  assert.deepEqual(routeTotals([1], tinyCamps, tinyData, 0), { expectedGold: 22.5, distance: 0, walkSeconds: 0 });
  assert.deepEqual(routeTotals([1, 2, 3], tinyCamps, tinyData, 0), {
    expectedGold: 67.5,
    distance: 9,
    walkSeconds: 9 / 310,
  });
});

test("own route collapses visits and counts incomplete rows without placing them", () => {
  const first = data.camps.find(camp => camp.id === 0);
  const second = data.camps.find(camp => camp.id === 1);
  const bundle = {
    manifest: { schema: "3.3" },
    match: {
      meta: { schema: "3.3", camps: [{ id: 88, x: first.x, y: first.y }, { id: 89, x: second.x, y: second.y }] },
      heroes: [{
        id: "npc_dota_hero_axe",
         neut_gold: [[5, 88, 30], [15, 88, 20], [25, null, 15], [26, 88, 7], [35, 999, 2], [45, 89, null], [605, 89, 10]],
      }],
    },
  };
  const route = ownJungleRoute({ bundle, ownHeroId: "npc_dota_hero_axe", hashLinked: true, beforeSeconds: 600, referenceCamps: data.camps });
  assert.equal(route.available, true);
  assert.equal(route.unplacedRows, 2);
  assert.equal(route.unresolvedRows, 1);
  assert.equal(route.totalGold, 57);
  assert.deepEqual(route.visits, [
    { campId: 0, zone: "R2", atSeconds: 5, gold: 50 },
    { campId: 0, zone: "R2", atSeconds: 26, gold: 7 },
  ]);
});

test("own route is unavailable for unlinked bundles and schemas below 3.3", () => {
  const bundle = { manifest: { schema: "3.2" }, match: { meta: { camps: [] }, heroes: [] } };
  assert.equal(ownJungleRoute({ bundle, ownHeroId: "npc_dota_hero_axe", hashLinked: true, beforeSeconds: 600, referenceCamps: data.camps }).reason,
    "requires_schema_3_3");
  assert.equal(ownJungleRoute({ bundle: { ...bundle, manifest: { schema: "3.3" } }, ownHeroId: null, hashLinked: false, beforeSeconds: 600, referenceCamps: data.camps }).reason,
    "replay_not_linked_to_own_match");
});

test("observed camp gold is aggregated by position-matched camp", () => {
  const camp = data.camps.find(row => row.id === 3);
  const bundle = {
    manifest: { schema: "3.3" },
    match: {
      meta: { camps: [{ id: 700, x: camp.x, y: camp.y }] },
      heroes: [{ id: "npc_dota_hero_axe", neut_gold: [[30, 700, 88], [35, 700, 14], [605, 700, 10]] }],
    },
  };
  assert.deepEqual(observedCampGold({ bundle, ownHeroId: "npc_dota_hero_axe", hashLinked: true, referenceCamps: data.camps }), {
    available: true,
    goldByCamp: { 3: 112 },
    unplacedRows: 0,
    unresolvedRows: 0,
  });
});

test("jungle data has all sourced units and all 28 positioned, sized and zoned camps", () => {
  const source = rules;
  const groups = [
    ...Object.values(source.groups.radiant).flat(),
    ...Object.values(source.groups.dire).flat(),
    ...source.groups.ancient,
  ];
  for (const group of groups) {
    for (const [unitId] of group.units) assert.ok(Object.hasOwn(source.fallback_bounty.units, unitId), `${group.name} references missing ${unitId}`);
  }
  assert.equal(source.camps.length, 28);
  assert.ok(source.camps.every(camp => ["small", "medium", "large", "ancient"].includes(camp.size) && /^([RD][1-6])$/.test(camp.zone)));
  assert.equal(groupGoldRange(groups.find(group => group.name === "Eimermole"), source.fallback_bounty.units, 0).min, 92);
  assert.equal(groupGoldRange(groups.find(group => group.name === "Eimermole"), source.fallback_bounty.units, 0).max, 104);
  assert.equal(groupGoldRange(groups.find(group => group.name === "Ogre Seal"), source.fallback_bounty.units, 0).min, 144);
  assert.equal(groupGoldRange(groups.find(group => group.name === "Ogre Seal"), source.fallback_bounty.units, 0).max, 160);
  assert.ok(source.sources.chance.rule.startsWith("ASSUMPTION:"));
  assert.ok(groups.filter(group => ["Hill Troll", "Centaur", "Vhoul", "Harpy", "Satyr"].includes(group.name)).every(group => group.needs_check));
  assert.match(groups.find(group => group.name === "Dark Troll").note, /skeleton gold is excluded/i);
});


test("saved routes are bounded to 20 valid named entries and local-storage failures stay contained", () => {
  const entries = Array.from({ length: 21 }, (_, index) => ({ name: `Route ${index}`, campIds: [index] }));
  const storage = { getItem: () => JSON.stringify(entries) };
  assert.equal(readSavedJungleRoutes(storage).length, 20);
  assert.deepEqual(readSavedJungleRoutes({ getItem: () => "broken" }), []);
  assert.equal(writeSavedJungleRoutes({ setItem: () => { throw new Error("quota"); } }, entries), false);
});

test("saved routes replace a matching name and refuse a twenty-first distinct name", () => {
  const existing = Array.from({ length: 20 }, (_, index) => ({ name: `Route ${index}`, campIds: [index] }));
  const replaced = upsertSavedJungleRoute(existing, "route 0", [7, 8]);
  assert.equal(replaced.ok, true);
  if (replaced.ok) assert.deepEqual(replaced.routes[0], { name: "route 0", campIds: [7, 8] });
  assert.deepEqual(upsertSavedJungleRoute(existing, "Route 20", [2]), { ok: false, reason: "route_limit", routes: existing });
});
