import { groupGoldRange, laneWaveAt, laneWaveGold, neutralStatsAt } from "./gameDataModel.mjs";

const CREEP_STAT_KEYS = [
  "hp", "mana", "armor", "magic_resist", "damage", "attack_rate", "attack_range",
  "move_speed", "vision_day", "vision_night", "bounty_gold", "bounty_xp", "attack_speed_bonus",
];

function finite(value) {
  return typeof value === "number" && Number.isFinite(value);
}

function bountyParts(unit) {
  if (Array.isArray(unit)) return unit.slice(0, 3).map(value => finite(value) ? value : null);
  if (!unit || typeof unit !== "object") return [null, null, null];
  const bounty = Array.isArray(unit.bounty) ? unit.bounty : [];
  return [
    finite(unit.bounty_gold_min) ? unit.bounty_gold_min : finite(bounty[0]) ? bounty[0] : null,
    finite(unit.bounty_gold_max) ? unit.bounty_gold_max : finite(bounty[1]) ? bounty[1] : null,
    finite(unit.bounty_xp) ? unit.bounty_xp : finite(bounty[2]) ? bounty[2] : null,
  ];
}

function laneUnitIds(mapping) {
  if (typeof mapping === "string") return [mapping];
  if (Array.isArray(mapping)) return mapping.filter(id => typeof id === "string");
  if (mapping && typeof mapping === "object") return Object.values(mapping).filter(id => typeof id === "string");
  return [];
}

function displaySignature(unit) {
  if (!unit || typeof unit !== "object") return null;
  const fields = [
    "level", "hp", "mana", "armor", "magic_resist", "damage_min", "damage_max", "attack_rate",
    "attack_range", "move_speed", "vision_day", "vision_night", "bounty_gold_min", "bounty_gold_max", "bounty_xp",
  ];
  const values = Object.fromEntries(fields.map(key => [key, finite(unit[key]) ? unit[key] : null]));
  values.abilities = Array.isArray(unit.abilities) ? unit.abilities.map(ability => ({
    id: ability?.id ?? null,
    name: ability?.name ?? null,
    description: ability?.description ?? null,
    notes: Array.isArray(ability?.notes) ? ability.notes : [],
    values: Array.isArray(ability?.values) ? ability.values : [],
  })) : [];
  return JSON.stringify(values);
}

export function gameDataUnitIds(rules) {
  const ids = new Set(Object.keys(rules?.fallback_bounty?.units ?? {}));
  const addGroup = group => {
    for (const pair of group?.units ?? []) if (typeof pair?.[0] === "string") ids.add(pair[0]);
  };
  for (const side of [rules?.groups?.radiant, rules?.groups?.dire]) {
    for (const groups of Object.values(side ?? {})) for (const group of groups ?? []) addGroup(group);
  }
  for (const group of rules?.groups?.ancient ?? []) addGroup(group);
  for (const [parent, children] of Object.entries(rules?.summons ?? {})) {
    ids.add(parent);
    for (const child of children ?? []) if (typeof child === "string") ids.add(child);
  }
  for (const mapping of Object.values(rules?.lane?.unit_ids ?? {})) {
    for (const id of laneUnitIds(mapping)) ids.add(id);
  }
  return [...ids].sort();
}

export function creepCardRows(unit, timeSeconds, rules, gameAvailable = true, growth = "neutral") {
  const stats = gameAvailable && unit && growth === "neutral" ? neutralStatsAt(unit, timeSeconds, rules) : null;
  const values = gameAvailable && unit ? {
    hp: stats?.hp ?? unit.hp ?? null,
    mana: unit.mana ?? null,
    armor: stats?.armor ?? unit.armor ?? null,
    magic_resist: unit.magic_resist ?? null,
    damage: [stats?.damage_min ?? unit.damage_min ?? null, stats?.damage_max ?? unit.damage_max ?? null],
    attack_rate: unit.attack_rate ?? null,
    attack_range: unit.attack_range ?? null,
    move_speed: unit.move_speed ?? null,
    vision_day: unit.vision_day ?? null,
    vision_night: unit.vision_night ?? null,
    bounty_gold: [stats?.gold_min ?? bountyParts(unit)[0], stats?.gold_max ?? bountyParts(unit)[1]],
    bounty_xp: stats?.xp ?? bountyParts(unit)[2],
    attack_speed_bonus: stats?.attack_speed_bonus ?? null,
  } : {};
  return CREEP_STAT_KEYS.map(key => ({
    key,
    value: values[key] ?? null,
    reason: values[key] == null ? gameAvailable ? "value_unknown" : "game_unavailable" : null,
    grown: Boolean(stats?.grown && ["hp", "armor", "damage", "bounty_gold", "bounty_xp", "attack_speed_bonus"].includes(key)),
  }));
}

export function campTooltipRows(groups, units, timeSeconds, chance = null) {
  return (groups ?? []).map((group, index) => {
    const gold = groupGoldRange(group, units, timeSeconds);
    return {
      name: group.name,
      units: (group.units ?? []).map(([id, count]) => ({ id, count })),
      chance: finite(group.chance) ? group.chance : chance?.first ?? null,
      laterChance: chance?.later ?? null,
      gold,
      needsCheck: group.needs_check ?? null,
      note: group.note ?? null,
      index,
    };
  });
}

export function filterCreepUnits(units, query) {
  const needle = String(query ?? "").trim().normalize("NFKC").toLocaleLowerCase();
  if (!needle) return [...(units ?? [])];
  return (units ?? []).filter(unit => [unit.name_th, unit.name_en, unit.id]
    .some(value => typeof value === "string" && value.normalize("NFKC").toLocaleLowerCase().includes(needle)));
}

export function creepPanelGroups(rules) {
  const groups = ["small", "medium", "large", "ancient"].map(size => ({ size, units: [] }));
  const groupBySize = new Map(groups.map(group => [group.size, group]));
  const seen = new Set();
  const record = (group, size) => {
    for (const [id] of group?.units ?? []) {
      if (seen.has(id)) continue;
      seen.add(id);
      groupBySize.get(size)?.units.push(id);
    }
  };
  for (const side of [rules?.groups?.radiant, rules?.groups?.dire]) {
    for (const [size, entries] of Object.entries(side ?? {})) for (const group of entries ?? []) record(group, size);
  }
  for (const group of rules?.groups?.ancient ?? []) record(group, "ancient");
  const summons = rules?.summons ?? {};
  for (const group of groups) {
    group.units = group.units.map(id => ({ id, summons: summons[id] ?? [] }));
  }
  return [
    ...groups,
    { size: "river", units: [], reason: "position_unknown" },
  ];
}

export function campIdsForUnit(unitId, rules) {
  const matches = [];
  const add = (side, size, group) => {
    if (!(group?.units ?? []).some(([id]) => id === unitId)) return;
    for (const camp of rules?.camps ?? []) {
      if (camp.size !== size) continue;
      if (size === "ancient" || (side === "radiant" && camp.zone?.startsWith("R")) || (side === "dire" && camp.zone?.startsWith("D"))) {
        matches.push(camp.id);
      }
    }
  };
  for (const side of ["radiant", "dire"]) {
    for (const [size, groups] of Object.entries(rules?.groups?.[side] ?? {})) for (const group of groups) add(side, size, group);
  }
  for (const group of rules?.groups?.ancient ?? []) add("both", "ancient", group);
  return [...new Set(matches)].sort((a, b) => a - b);
}

export function laneViewRows(type, rules, units, gameAvailable = true) {
  const mapping = rules?.lane?.unit_ids?.[type];
  const ids = mapping && !Array.isArray(mapping) && typeof mapping === "object"
    ? mapping
    : { radiant: laneUnitIds(mapping)[0], dire: laneUnitIds(mapping)[1] };
  const sides = ["radiant", "dire"].flatMap(side => {
    const id = ids?.[side];
    if (typeof id !== "string") return [];
    const unit = units?.[id] ?? null;
    return [{ side, id, unit, available: gameAvailable, signature: displaySignature(unit) }];
  });
  if (sides.length === 2 && sides[0].signature === sides[1].signature) {
    return [{ ...sides[0], side: "both", sideIds: sides.map(row => row.id) }];
  }
  return sides;
}

export function laneUnitAtTime(type, unit, timeSeconds, rules) {
  if (!unit || typeof unit !== "object") return unit;
  const seconds = finite(timeSeconds) ? Math.max(0, timeSeconds) : 0;
  const upgrades = Math.floor(seconds / (rules?.lane?.creep_upgrade_every_s ?? 450));
  const goldGrowth = rules?.lane?.gold_growth?.[type];
  const xpGrowth = rules?.lane?.xp_growth?.[type] ?? 0;
  const [min, max, xp] = bountyParts(unit);
  const grownMin = finite(min) && finite(goldGrowth) ? min + goldGrowth * upgrades : min;
  const grownMax = finite(max) && finite(goldGrowth) ? max + goldGrowth * upgrades : max;
  const grownXp = finite(xp) && finite(xpGrowth) ? xp + xpGrowth * upgrades : xp;
  return {
    ...unit,
    bounty_gold_min: grownMin,
    bounty_gold_max: grownMax,
    bounty_xp: grownXp,
    bounty: [grownMin, grownMax, grownXp],
  };
}

export function laneWaveGoldForView(wave, timeSeconds, units, rules) {
  const megaSiege = timeSeconds >= 3600 && wave?.siege > 0 ? rules?.lane?.unit_ids?.mega_siege : null;
  if (!megaSiege) return laneWaveGold(wave, timeSeconds, units, rules);
  const megaRules = {
    ...rules,
    lane: { ...rules.lane, unit_ids: { ...rules.lane.unit_ids, siege: megaSiege } },
  };
  return laneWaveGold(wave, timeSeconds, units, megaRules);
}

export function laneGoldPerMinuteForView(minute, units, rules) {
  if (!finite(minute) || minute < 0) return { goldMin: null, goldMax: null, goldMean: null, xp: null, flagbearerBonusMean: null };
  const start = minute * 60;
  const results = [start, start + 30].map(seconds => laneWaveGoldForView(laneWaveAt(seconds, rules), seconds, units, rules));
  const sum = key => results.reduce((total, result) => total === null || result[key] === null ? null : total + result[key], 0);
  const goldMin = sum("goldMin");
  const goldMax = sum("goldMax");
  return {
    goldMin,
    goldMax,
    goldMean: goldMin === null || goldMax === null ? null : (goldMin + goldMax) / 2,
    xp: sum("xp"),
    flagbearerBonusMean: sum("flagbearerBonusMean"),
  };
}

export function laneConflictRows(rules, type) {
  const needs = rules?.needs_check ?? [];
  const rows = needs.filter(row => {
    if (type?.endsWith("flagbearer")) return row.field === "flagbearer_xp";
    if (type?.startsWith("super_")) return row.kind === "lane_growth" && row.field.endsWith(`_${type.slice("super_".length)}_gold_per_upgrade`);
    if (type === "mega_siege") return row.field === "dire_mega_siege_bounty";
    return false;
  });
  return rows.map(row => ({
    field: row.field,
    kind: row.kind,
    label: row.label ?? "ต้องตรวจ",
    gameValue: row.game_value,
    conflictingValue: row.conflicting_value,
    gameSource: row.game_source,
    conflictingSource: row.conflicting_source,
  }));
}
