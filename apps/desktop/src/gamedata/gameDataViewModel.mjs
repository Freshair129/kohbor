import { campExpectedGold, groupGoldRange, laneUnitBountyAt, laneWaveAt, laneWaveGold, neutralStatsAt, zoneGoldTotals } from "./gameDataModel.mjs";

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

const STAT_FIELDS = {
  damage: ["damage_min", "damage_max"],
  bounty_gold: ["bounty_gold_min", "bounty_gold_max"],
};
const STATUS_RANK = { unknown: 4, needs_check: 3, derived: 2, assumed: 2, known: 0 };

function statStatus(unit, key) {
  const fields = STAT_FIELDS[key] ?? [key];
  const statuses = fields.map(field => unit?.field_status?.[field]).filter(Boolean);
  if (!statuses.length) return null;
  return statuses.reduce((worst, entry) => (STATUS_RANK[entry.status] ?? 0) > (STATUS_RANK[worst.status] ?? 0) ? entry : worst);
}

/**
 * Card rows for one creep. `available` is false only when no source has this unit; values otherwise come
 * from the merged unit (dataset first). Each row carries its dataset status and reason.
 */
export function creepCardRows(unit, timeSeconds, rules, available = true, growth = "neutral") {
  const present = Boolean(available && unit);
  const stats = present && growth === "neutral" ? neutralStatsAt(unit, timeSeconds, rules) : null;
  const values = present ? {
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
  return CREEP_STAT_KEYS.map(key => {
    const value = values[key] ?? null;
    const missing = value === null || (Array.isArray(value) && value.includes(null));
    const status = present ? statStatus(unit, key) : null;
    const fallback = present && (key === "bounty_gold" || key === "bounty_xp") && unit.bounty_source === "fallback";
    return {
      key,
      value: missing && !Array.isArray(value) ? null : value,
      reason: missing ? present ? status?.reason ?? "value_unknown" : "unit_unknown" : null,
      status: missing ? "unknown" : fallback ? "fallback" : status?.status ?? null,
      check: !missing && status?.status === "needs_check" ? { reason: status.reason, source: status.source, alt: status.alt ?? [] } : null,
      grown: Boolean(stats?.grown && ["hp", "armor", "damage", "bounty_gold", "bounty_xp", "attack_speed_bonus"].includes(key)),
    };
  });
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
    label: row.label ?? null,
    gameValue: row.game_value,
    conflictingValue: row.conflicting_value,
    gameSource: row.game_source,
    conflictingSource: row.conflicting_source,
  }));
}

const SOURCE_LABEL_IDS = {
  "scripts/npc/npc_units.txt, build 6997": "game_file_npc_units_6997",
  "installed scripts/npc/npc_units.txt, build 6997": "installed_game_file_npc_units_6997",
  "Valve 7.41 patch notes": "valve_patch_notes_741",
  "Valve 7.33 patch notes": "valve_patch_notes_733",
  "Liquipedia Lane Creeps (appears stale)": "liquipedia_lane_creeps_stale",
  "LANE-RULES.md super/mega siege bounty": "lane_rules_super_mega_siege",
  unit_bounty: "game_file_unit_bounty_total",
  groups: "liquipedia_group_total",
};

export function sourceLabelId(rawSource) {
  return typeof rawSource === "string" && Object.hasOwn(SOURCE_LABEL_IDS, rawSource) ? SOURCE_LABEL_IDS[rawSource] : "unknown_source";
}

export function laneRulesForSide(rules, side) {
  const unitIds = Object.fromEntries(Object.entries(rules?.lane?.unit_ids ?? {}).map(([type, mapping]) => {
    if (mapping && !Array.isArray(mapping) && typeof mapping === "object") {
      const sideId = mapping[side];
      return [type, typeof sideId === "string" ? sideId : mapping];
    }
    return [type, mapping];
  }));
  return { ...rules, lane: { ...rules?.lane, unit_ids: unitIds } };
}

function firstLaneId(mapping) {
  return laneUnitIds(mapping)[0] ?? null;
}

function timesNullable(value, count) {
  return finite(value) ? value * count : null;
}

const LANE_BREAKDOWN_TYPES = ["melee", "ranged", "flagbearer", "siege"];

export function laneWaveBreakdown(waveNumber, units, rules) {
  const every = rules?.lane?.wave_every_s;
  const spawnSeconds = finite(every) && every > 0 && Number.isInteger(waveNumber) && waveNumber >= 1 ? (waveNumber - 1) * every : null;
  if (spawnSeconds === null) {
    return { waveNumber, spawnSeconds: null, composition: null, rows: [], bonus: null, upgrades: null,
      total: { goldMin: null, goldMax: null, goldMean: null, xp: null, flagbearerBonusMean: null } };
  }
  const composition = laneWaveAt(spawnSeconds, rules);
  const megaSiege = spawnSeconds >= 3600 && composition.siege > 0 ? rules?.lane?.unit_ids?.mega_siege : null;
  const effective = megaSiege ? { ...rules, lane: { ...rules.lane, unit_ids: { ...rules.lane.unit_ids, siege: megaSiege } } } : rules;
  const rows = [];
  let bonus = null;
  for (const type of LANE_BREAKDOWN_TYPES) {
    const count = composition[type];
    if (!finite(count) || count <= 0) continue;
    const each = laneUnitBountyAt(type, spawnSeconds, units, effective);
    const unitType = type === "siege" && megaSiege ? "mega_siege" : type;
    rows.push({
      type,
      unitType,
      unitId: firstLaneId(effective?.lane?.unit_ids?.[type]),
      count,
      goldEach: [each.goldMin, each.goldMax],
      xpEach: each.xp,
      gold: [timesNullable(each.goldMin, count), timesNullable(each.goldMax, count)],
      xp: timesNullable(each.xp, count),
      needsCheck: laneConflictRows(rules, unitType).map(row => row.field),
    });
    if (type === "flagbearer") {
      const rule = rules?.lane?.flagbearer_bonus;
      const ok = finite(each.goldMin) && finite(each.goldMax) && finite(rule?.flat) && finite(rule?.bounty_pct);
      bonus = {
        count,
        flat: finite(rule?.flat) ? rule.flat : null,
        bountyPct: finite(rule?.bounty_pct) ? rule.bounty_pct : null,
        gold: ok
          ? [(rule.flat + each.goldMin * rule.bounty_pct / 100) * count, (rule.flat + each.goldMax * rule.bounty_pct / 100) * count]
          : [null, null],
      };
    }
  }
  return {
    waveNumber,
    spawnSeconds,
    composition,
    rows,
    bonus,
    total: laneWaveGoldForView(composition, spawnSeconds, units, rules),
    upgrades: Math.floor(spawnSeconds / (rules?.lane?.creep_upgrade_every_s ?? 450)),
  };
}

export function laneWaveCards(firstWave, count, units, rules, options = {}) {
  const cards = [];
  for (let offset = 0; offset < count; offset += 1) {
    const number = firstWave + offset;
    const breakdown = laneWaveBreakdown(number, units, rules);
    cards.push({
      number,
      spawnSeconds: breakdown.spawnSeconds,
      composition: breakdown.composition,
      gold: { min: breakdown.total.goldMin, max: breakdown.total.goldMax, mean: breakdown.total.goldMean },
      xp: breakdown.total.xp,
      hasFlagbearer: (breakdown.composition?.flagbearer ?? 0) > 0,
      siegeCount: breakdown.composition?.siege ?? null,
      needsCheck: breakdown.rows.some(row => row.needsCheck.length > 0),
      arrival: typeof options.arrival === "function" ? options.arrival(number) : null,
    });
  }
  return cards;
}

export function creepDisplayName(unit, id, locale) {
  const thai = typeof unit?.name_th === "string" && unit.name_th.trim() ? unit.name_th : null;
  const english = typeof unit?.name_en === "string" && unit.name_en.trim() ? unit.name_en : null;
  const name = locale === "th" ? thai ?? english : english ?? thai;
  if (name) return { text: name, source: "game" };
  const raw = typeof id === "string" ? id.replace(/^npc_dota_neutral_/, "").replace(/^npc_dota_/, "") : "";
  const text = raw.split("_").filter(Boolean).map(part => part[0].toUpperCase() + part.slice(1)).join(" ");
  return { text: text || String(id ?? ""), source: "unit_id" };
}

export function campChanceSummary(groupCount) {
  if (!Number.isInteger(groupCount) || groupCount <= 0) return { first: null, later: null, groups: 0 };
  return { first: 1 / groupCount, later: groupCount > 1 ? 1 / (groupCount - 1) : null, groups: groupCount };
}

export function campOverviewByZone(camps, data, timeSeconds) {
  const totals = zoneGoldTotals(camps, data, timeSeconds);
  const zones = new Map();
  for (const camp of camps ?? []) {
    if (typeof camp?.zone !== "string") continue;
    const entry = zones.get(camp.zone) ?? { zone: camp.zone, side: camp.zone.startsWith("R") ? "radiant" : "dire", total: totals[camp.zone], camps: [] };
    entry.camps.push({ camp, gold: campExpectedGold(camp, data, camps, timeSeconds) });
    zones.set(camp.zone, entry);
  }
  return [...zones.values()]
    .map(entry => ({ ...entry, camps: entry.camps.sort((left, right) => left.camp.id - right.camp.id) }))
    .sort((left, right) => left.zone.localeCompare(right.zone, "en", { numeric: true }));
}

export function routeLegs(campIds, camps) {
  const byId = new Map((camps ?? []).map(camp => [camp.id, camp]));
  const legs = [];
  let previous = null;
  for (const id of campIds ?? []) {
    const camp = byId.get(id);
    if (!camp) { previous = null; continue; }
    if (previous) legs.push({ from: previous.id, to: camp.id, distance: Math.hypot(camp.x - previous.x, camp.y - previous.y) });
    previous = camp;
  }
  return legs;
}

const DIRECTIONS = { up: [0, -1], down: [0, 1], left: [-1, 0], right: [1, 0] };

/** Nearest camp in an arrow-key direction. `project` maps a camp to screen space (y grows downwards). */
export function nearestCampInDirection(campId, direction, camps, project = camp => ({ x: camp.x, y: -camp.y })) {
  const vector = DIRECTIONS[direction];
  const points = (camps ?? []).map(camp => ({ id: camp.id, point: project(camp) })).filter(entry => entry.point && finite(entry.point.x) && finite(entry.point.y));
  const origin = points.find(entry => entry.id === campId);
  if (!vector || !origin) return null;
  let best = null;
  for (const entry of points) {
    if (entry.id === campId) continue;
    const dx = entry.point.x - origin.point.x;
    const dy = entry.point.y - origin.point.y;
    const along = dx * vector[0] + dy * vector[1];
    if (along <= 0) continue;
    const across = Math.abs(dx * vector[1] - dy * vector[0]);
    const score = along + across * 2;
    if (!best || score < best.score) best = { id: entry.id, score };
  }
  return best?.id ?? null;
}

const MARKER_STEPS = {
  small: [10, 13], medium: [12, 15], large: [14, 18], ancient: [16, 20],
};

/** Four marker sizes: 10/12/14/16 px on a 540 px map, 13/15/18/20 px on an 852 px map. The hit target is padded to 24 px in CSS. */
export function campMarkerDiameter(size, mapSide) {
  const steps = MARKER_STEPS[size] ?? MARKER_STEPS.small;
  const side = finite(mapSide) ? mapSide : 0;
  if (side <= 540) return Math.max(8, Math.round(steps[0] * Math.max(side, 380) / 540));
  const t = Math.min(1, (side - 540) / (852 - 540));
  return Math.round(steps[0] + (steps[1] - steps[0]) * t);
}

export function campUsesFallbackGold(groups, units) {
  return (groups ?? []).some(group => (group?.units ?? []).some(([id]) => units?.[id]?.bounty_source === "fallback"));
}

/** Display code of a camp, e.g. "R1-1" (zone + order inside the zone). The numeric id stays the internal key. */
export function campCode(camp) {
  return typeof camp?.code === "string" && camp.code ? camp.code : String(camp?.id ?? "");
}
