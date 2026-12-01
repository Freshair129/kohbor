import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { laneMoveSpeedFromUnits, laneWaveArrivalSeconds, mergeGameData } from "../src/gamedata/gameDataModel.mjs";
import { creepCardRows, creepDisplayName, gameDataUnitIds } from "../src/gamedata/gameDataViewModel.mjs";
import {
  datasetBuild, datasetLanePaths, datasetPortraitPath, datasetUnit, datasetUnitId, renderAbilityText, rulesWithDatasetLanePaths,
} from "../src/gamedata/gameDataset.mjs";

const read = path => JSON.parse(readFileSync(new URL(path, import.meta.url), "utf8"));
const rules = read("../src/assets/game-data/7.42/rules.json");
const numbers = read("../src/assets/game-data/7.42/gamedata-b6997.numbers.json");

// Synthetic text bundle in the dataset's shape (no game text in the repository).
const text = {
  build: 6997,
  units: {
    npc_dota_neutral_kobold: { name: { th: { st: "known", v: "ทดสอบโคบอลด์" }, en: { st: "known", v: "Test Kobold" } } },
    npc_dota_creep_goodguys_melee: { name: { th: { st: "unknown", v: null }, en: { st: "known", v: "Test Melee" } } },
  },
  abilities: {
    alpha_wolf_critical_strike: {
      name: { en: { st: "known", v: "Test Crit" }, th: { st: "known", v: "ทดสอบคริ" } },
      description: { en: { st: "known", v: "Deals %crit_mult%%% with <b>%missing%</b>." }, th: { st: "unknown", v: null } },
      labels: { crit_chance: { en: { st: "known", v: "%CHANCE:" }, th: { st: "known", v: "%โอกาส:" } } },
      notes: [],
    },
  },
  images: {
    npc_dota_neutral_alpha_wolf: { portrait_landscape: { st: "known", v: "images/npc_dota_neutral_alpha_wolf__portrait_landscape.png" } },
    npc_dota_badguys_siege: { any: { st: "unknown", v: null, reason: "NOT_IN_SOURCE" } },
  },
};

test("dataset_bundle_present_gives_values_names_and_abilities_without_an_install", () => {
  assert.equal(datasetBuild(numbers), 6997);
  const merged = mergeGameData(null, rules, { numbers, text });
  assert.equal(merged.datasetBuild, 6997);
  assert.equal(merged.textAvailable, true);
  assert.equal(merged.installedNewer, false);
  assert.equal(merged.buildMismatch, null);
  const kobold = merged.units.kobold;
  assert.equal(kobold.dataset_id, "npc_dota_neutral_kobold");
  assert.equal(kobold.name_th, "ทดสอบโคบอลด์");
  assert.equal(kobold.bounty_source, "dataset");
  assert.equal(kobold.move_speed, numbers.units.npc_dota_neutral_kobold.fields.move_speed.v);
  assert.deepEqual(creepDisplayName(kobold, "kobold", "th"), { text: "ทดสอบโคบอลด์", source: "game" });
  const rows = creepCardRows(kobold, 0, rules, true, "neutral");
  assert.ok(rows.filter(row => row.key !== "attack_speed_bonus").every(row => row.value !== null), "every stat has a value from the dataset");
  // Thai name missing for a unit falls back to English, not to the unit id.
  assert.equal(creepDisplayName(merged.units.npc_dota_creep_goodguys_melee, "npc_dota_creep_goodguys_melee", "th").text, "Test Melee");
  const wolf = datasetUnit(numbers, text, "alpha_wolf", "en");
  const crit = wolf.abilities.find(ability => ability.id === "alpha_wolf_critical_strike");
  assert.equal(crit.name, "Test Crit");
  assert.equal(crit.description, "Deals 200 / 225 / 250 / 300% with —.", "tokens substituted, unresolved token is a dash, markup is plain text");
  assert.equal(crit.values.find(value => value.key === "crit_chance").label, "CHANCE (%)");
  assert.equal(datasetPortraitPath(text, "npc_dota_neutral_alpha_wolf"), "images/npc_dota_neutral_alpha_wolf__portrait_landscape.png");
  assert.equal(datasetPortraitPath(text, "npc_dota_badguys_siege"), null);
});

test("dataset_text_bundle_missing_keeps_numbers_and_shows_unit_id_names", () => {
  const merged = mergeGameData(null, rules, { numbers, text: null });
  assert.equal(merged.textAvailable, false);
  const kobold = merged.units.kobold;
  assert.equal(kobold.name_th, null);
  assert.equal(kobold.hp, numbers.units.npc_dota_neutral_kobold.fields.hp.v);
  assert.deepEqual(creepDisplayName(kobold, "kobold", "th"), { text: "Kobold", source: "unit_id" });
  const ability = kobold.abilities[0];
  if (ability) assert.equal(ability.name, null, "ability names need the text bundle");
  assert.equal(datasetPortraitPath(null, "npc_dota_neutral_kobold"), null);
});

test("dataset_numbers_missing_falls_back_to_rules_bounty_and_unknown_stats", () => {
  const merged = mergeGameData(null, rules, null);
  assert.equal(merged.datasetBuild, null);
  assert.equal(merged.units.kobold.bounty_source, "fallback");
  const rows = creepCardRows(merged.units.kobold, 0, rules, true, "neutral");
  assert.equal(rows.find(row => row.key === "hp").value, null);
  assert.equal(rows.find(row => row.key === "hp").reason, "value_unknown");
  assert.equal(rows.find(row => row.key === "bounty_gold").status, "fallback");
});

test("dataset_needs_check_field_is_marked_with_both_sources", () => {
  const merged = mergeGameData(null, rules, { numbers, text: null });
  const flag = merged.units.npc_dota_creep_goodguys_flagbearer;
  const xp = creepCardRows(flag, 0, rules, true, "none").find(row => row.key === "bounty_xp");
  assert.equal(xp.status, "needs_check");
  assert.equal(xp.check.reason, "SOURCES_DISAGREE");
  assert.equal(xp.check.source, "npc_units");
  assert.deepEqual(xp.check.alt.map(alt => alt.value), [60]);
  const resist = creepCardRows(merged.units.kobold, 0, rules, true, "neutral").find(row => row.key === "magic_resist");
  assert.equal(resist.status, "needs_check");
  assert.equal(resist.check.reason, "INHERITED_FROM_UNITS_BASE");
  assert.deepEqual(resist.check.alt, []);
});

test("installed_game_is_used_only_when_newer_than_the_dataset", () => {
  const unit = { hp: 9999, move_speed: 400, bounty_gold_min: 1, bounty_gold_max: 2, bounty_xp: 3 };
  const same = mergeGameData({ available: true, game_build: 6997, units: { npc_dota_neutral_kobold: unit } }, rules, { numbers, text: null });
  assert.equal(same.installedNewer, false);
  assert.notEqual(same.units.kobold.hp, 9999);
  assert.equal(same.buildMismatch, null);
  const older = mergeGameData({ available: true, game_build: 6900, units: { npc_dota_neutral_kobold: unit } }, rules, { numbers, text: null });
  assert.equal(older.installedNewer, false);
  assert.notEqual(older.units.kobold.hp, 9999);
  assert.deepEqual(older.buildMismatch, { patch: "7.42", fallbackBuild: 6997, installedBuild: 6900 });
  const newer = mergeGameData({ available: true, game_build: 7001, units: { npc_dota_neutral_kobold: unit } }, rules, { numbers, text: null });
  assert.equal(newer.installedNewer, true);
  assert.equal(newer.units.kobold.hp, 9999);
  assert.equal(newer.units.kobold.field_status.hp.source, "installed_game");
  assert.equal(newer.units.kobold.bounty_source, "runtime");
  assert.deepEqual(newer.buildMismatch, { patch: "7.42", fallbackBuild: 6997, installedBuild: 7001 });
});

test("dataset_unit_ids_resolve_rules_ids_and_aliases", () => {
  assert.equal(datasetUnitId(numbers, "kobold"), "npc_dota_neutral_kobold");
  assert.equal(datasetUnitId(numbers, "npc_dota_creep_goodguys_melee"), "npc_dota_creep_goodguys_melee");
  assert.equal(datasetUnitId(numbers, "no_such_unit"), null);
  for (const id of gameDataUnitIds(rules).filter(unitId => rules.fallback_bounty.units[unitId])) {
    assert.ok(datasetUnitId(numbers, id), `${id} is in the dataset`);
  }
});

test("dataset_lane_speed_comes_from_the_dataset", () => {
  const merged = mergeGameData(null, rules, { numbers, text: null });
  const speed = laneMoveSpeedFromUnits(merged.units, rules, { source: "dataset", build: 6997 });
  assert.deepEqual(speed, { source: "dataset", build: 6997, melee: {
    radiant: numbers.units.npc_dota_creep_goodguys_melee.fields.move_speed.v,
    dire: numbers.units.npc_dota_creep_badguys_melee.fields.move_speed.v,
  } });
});

test("dataset_off_lane_clash_replaces_the_computed_river_time", () => {
  const paths = datasetLanePaths(numbers);
  const laneRules = rulesWithDatasetLanePaths(rules, numbers);
  const merged = mergeGameData(null, rules, { numbers, text: null });
  const speed = laneMoveSpeedFromUnits(merged.units, rules, { source: "dataset", build: 6997 });
  // Radiant top and Dire bot meet the enemy wave before the river in the 7.42 replays.
  for (const [lane, side] of [["top", "radiant"], ["bot", "dire"]]) {
    assert.equal(paths[lane][side].observed_travel_s, null);
    assert.equal(paths[lane][side].reason, "wave_meets_enemy_before_river");
    const arrival = laneWaveArrivalSeconds({ waveNumber: 1, lane, side }, speed, laneRules);
    assert.equal(arrival.basis, "clash");
    assert.equal(arrival.clashSeconds, paths[lane].clash.observed_s);
    assert.equal(arrival.arrivalSeconds, null);
    assert.equal(arrival.needsCheck, true);
  }
  const mid = laneWaveArrivalSeconds({ waveNumber: 1, lane: "mid", side: "radiant" }, speed, laneRules);
  assert.equal(mid.basis, "observed");
  assert.equal(mid.arrivalSeconds, numbers.lane_paths.mid.radiant.observed_travel_s.v);
  assert.equal(mid.needsCheck, false);
  const safe = laneWaveArrivalSeconds({ waveNumber: 3, lane: "top", side: "dire" }, speed, laneRules);
  assert.equal(safe.basis, "observed");
  assert.equal(safe.arrivalSeconds, 60 + numbers.lane_paths.top.dire.observed_travel_s.v);
  assert.equal(safe.needsCheck, true, "side lane while speed modifiers are unverified");
});

test("shipped text bundle, when present locally, matches the numbers build", { skip: !existsSync(new URL("../src-tauri/resources/gamedata/b6997/gamedata-b6997.text.json", import.meta.url)) }, () => {
  const shipped = read("../src-tauri/resources/gamedata/b6997/gamedata-b6997.text.json");
  assert.equal(shipped.build, numbers.build);
  const merged = mergeGameData(null, rules, { numbers, text: shipped });
  assert.equal(merged.textAvailable, true);
  assert.equal(creepDisplayName(merged.units.kobold, "kobold", "en").source, "game");
});

test("tauri bundles the dataset resources and the host reads them offline", () => {
  const conf = read("../src-tauri/tauri.conf.json");
  // Other features (built-in packs) add their own resource folders; this test owns only the dataset mapping.
  assert.equal(conf.bundle.resources["resources/gamedata/"], "gamedata/");
  assert.ok(existsSync(new URL("../src-tauri/resources/gamedata/README.md", import.meta.url)), "tracked placeholder keeps the resource path in a fresh clone");
  const host = readFileSync(new URL("../src-tauri/src/gamedata_bundle.rs", import.meta.url), "utf8");
  assert.match(host, /resource_dir\(\)/);
  assert.doesNotMatch(host, /reqwest|http::|TcpStream|https?:\/\//);
  const portrait = readFileSync(new URL("../src/gamedata/useCreepPortrait.ts", import.meta.url), "utf8");
  assert.match(portrait, /invoke<ImageResponse \| null>\("gamedata_image"/);
  assert.match(portrait, /if \(sources\.installedNewer\)/, "the installed game's portraits only when it is newer");
});
