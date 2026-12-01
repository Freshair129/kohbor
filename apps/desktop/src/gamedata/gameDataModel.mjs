import { datasetBuild, datasetUnit } from "./gameDataset.mjs";
export const JUNGLE_ROUTE_SPEED = 310;
export const SAVED_JUNGLE_ROUTE_LIMIT = 20;
const SAVED_ROUTE_KEY = "kohbor.analytics.jungle.routes.v1";

function finite(value) {
  return typeof value === "number" && Number.isFinite(value);
}

function nonNegativeSeconds(seconds) {
  return finite(seconds) ? Math.max(0, seconds) : 0;
}

function neutralUpgradeCount(seconds, rules) {
  const every = rules?.neutral_upgrade?.every_s;
  const max = rules?.neutral_upgrade?.max;
  if (!finite(every) || every <= 0 || !finite(max) || max < 0) return 0;
  return Math.min(max, Math.floor(nonNegativeSeconds(seconds) / every));
}

function bountyParts(unit) {
  if (Array.isArray(unit)) {
    return [unit[0], unit[1], unit[2]].map(value => finite(value) ? value : null);
  }
  const bounty = Array.isArray(unit?.bounty) ? unit.bounty : null;
  return [
    finite(unit?.bounty_gold_min) ? unit.bounty_gold_min : bounty?.[0],
    finite(unit?.bounty_gold_max) ? unit.bounty_gold_max : bounty?.[1],
    finite(unit?.bounty_xp) ? unit.bounty_xp : bounty?.[2],
  ].map(value => finite(value) ? value : null);
}

function withGrowth(value, amount, upgrades) {
  return finite(value) && finite(amount) ? value + amount * upgrades : null;
}

function fallbackBountyForId(fallbackUnits, id) {
  if (Array.isArray(fallbackUnits?.[id])) return fallbackUnits[id];
  for (const prefix of ["npc_dota_neutral_", "npc_dota_"]) {
    if (id.startsWith(prefix) && Array.isArray(fallbackUnits?.[id.slice(prefix.length)])) {
      return fallbackUnits[id.slice(prefix.length)];
    }
  }
  return null;
}

function liveUnitForId(snapshotUnits, id) {
  if (snapshotUnits?.[id]) return snapshotUnits[id];
  for (const prefix of ["npc_dota_neutral_", "npc_dota_"]) {
    if (!id.startsWith(prefix) && snapshotUnits?.[`${prefix}${id}`]) return snapshotUnits[`${prefix}${id}`];
  }
  return null;
}

const LIVE_FIELDS = [
  "level", "hp", "mana", "armor", "magic_resist", "damage_min", "damage_max", "attack_rate", "attack_range",
  "move_speed", "vision_day", "vision_night",
];

/**
 * Merges the game data sources into one unit map.
 * - `dataset` ({ numbers, text }) is the primary source: values with per-field status, names and abilities.
 * - The installed game (`snapshot`) is an optional extra source, used only when its build is newer than the
 *   dataset build (or when there is no dataset).
 * - The rules file's fallback bounty fills a bounty no other source provides, labelled with its build.
 */
export function mergeGameData(snapshot, rules, dataset = null) {
  const fallbackUnits = rules?.fallback_bounty?.units ?? {};
  const numbers = dataset?.numbers ?? null;
  const text = dataset?.text ?? null;
  const dataBuild = datasetBuild(numbers);
  const snapshotAvailable = snapshot?.available === true;
  const gameBuild = snapshotAvailable && finite(snapshot?.game_build) ? snapshot.game_build : null;
  const installedNewer = snapshotAvailable && (dataBuild === null || (gameBuild !== null && gameBuild > dataBuild));
  const snapshotUnits = installedNewer && snapshot?.units && typeof snapshot.units === "object" ? snapshot.units : {};
  const ids = new Set([...Object.keys(fallbackUnits), ...Object.keys(snapshotUnits), ...Object.keys(numbers?.units ?? {})]);
  const units = {};

  for (const id of ids) {
    const base = numbers ? datasetUnit(numbers, text, id) : null;
    const live = liveUnitForId(snapshotUnits, id);
    const fallback = fallbackBountyForId(fallbackUnits, id);
    const status = { ...(base?.field_status ?? {}) };
    const merged = { ...(base ?? {}) };
    if (live) {
      for (const key of LIVE_FIELDS) {
        if (finite(live[key])) { merged[key] = live[key]; status[key] = { status: "known", reason: null, source: "installed_game", alt: [] }; }
      }
      for (const key of ["name_th", "name_en"]) if (typeof live[key] === "string" && live[key]) merged[key] = live[key];
      if (Array.isArray(live.abilities) && live.abilities.length) { merged.abilities = live.abilities; delete merged.abilities_by_locale; }
    }
    const baseBounty = [base?.bounty_gold_min ?? null, base?.bounty_gold_max ?? null, base?.bounty_xp ?? null];
    const liveBounty = bountyParts(live);
    const values = [0, 1, 2].map(index => finite(liveBounty[index]) ? liveBounty[index]
      : finite(baseBounty[index]) ? baseBounty[index]
        : finite(fallback?.[index]) ? fallback[index] : null);
    const usedFallback = [0, 1, 2].some(index => !finite(liveBounty[index]) && !finite(baseBounty[index]) && finite(fallback?.[index]));
    const source = liveBounty.some(finite) ? "runtime"
      : usedFallback ? "fallback"
        : baseBounty.some(finite) ? "dataset" : "unknown";
    units[id] = {
      ...merged,
      bounty_gold_min: values[0],
      bounty_gold_max: values[1],
      bounty_xp: values[2],
      bounty: values,
      field_status: status,
      source,
      bounty_source: source,
    };
  }

  const fallbackBuild = finite(rules?.fallback_bounty?.build) ? rules.fallback_bounty.build : null;
  const describedBuilds = dataBuild !== null ? [dataBuild] : Array.isArray(rules?.builds) ? rules.builds : [];
  const buildMismatch = gameBuild !== null && !describedBuilds.includes(gameBuild)
    ? { patch: numbers?.patch ?? rules?.patch ?? null, fallbackBuild: dataBuild ?? fallbackBuild, installedBuild: gameBuild }
    : null;

  return {
    units,
    gameBuild,
    datasetBuild: dataBuild,
    fallbackBuild,
    installedNewer,
    textAvailable: Boolean(text && typeof text === "object" && text.units),
    buildMismatch,
  };
}

export function upgradeCount(timeSeconds) {
  if (!finite(timeSeconds) || timeSeconds <= 0) return 0;
  return Math.min(30, Math.floor(timeSeconds / 450));
}

export function groupGoldRange(group, units, timeSeconds) {
  if (!group || !Array.isArray(group.units) || group.units.length === 0) return null;
  const upgrades = upgradeCount(timeSeconds);
  let min = 0;
  let max = 0;
  for (const row of group.units) {
    if (!Array.isArray(row) || row.length !== 2) return null;
    const [unitId, count] = row;
    const [bountyMin, bountyMax] = bountyParts(units?.[unitId]);
    if (!finite(bountyMin) || !finite(bountyMax) || bountyMin < 0 || bountyMax < 0
      || !Number.isInteger(count) || count < 0) return null;
    min += (bountyMin + Math.ceil(upgrades / 2)) * count;
    max += (bountyMax + Math.floor(upgrades / 2)) * count;
  }
  return { min, max };
}

export function groupsForCamp(camp, data) {
  if (!camp || !data?.groups) return [];
  if (camp.size === "ancient") return Array.isArray(data.groups.ancient) ? data.groups.ancient : [];
  const side = typeof camp.zone === "string" && camp.zone.startsWith("R") ? "radiant"
    : typeof camp.zone === "string" && camp.zone.startsWith("D") ? "dire" : null;
  const groups = side ? data.groups[side]?.[camp.size] : null;
  return Array.isArray(groups) ? groups : [];
}

export function campExpectedGold(camp, data, _camps, timeSeconds) {
  const groups = groupsForCamp(camp, data);
  if (!groups.length) return { min: null, mean: null, max: null, groupGold: [], chance: null, reason: "camp_groups_unknown" };
  const ranges = groups.map(group => groupGoldRange(group, data.units, timeSeconds));
  if (ranges.some(range => !range)) return { min: null, mean: null, max: null, groupGold: ranges, chance: null, reason: "unit_bounty_unknown" };
  const mean = ranges.reduce((sum, range) => sum + (range.min + range.max) / 2, 0) / ranges.length;
  return {
    min: Math.min(...ranges.map(range => range.min)),
    mean,
    max: Math.max(...ranges.map(range => range.max)),
    groupGold: ranges,
    chance: {
      first: 1 / groups.length,
      later: groups.length > 1 ? 1 / (groups.length - 1) : null,
      laterAvailableGroups: Math.max(0, groups.length - 1),
    },
    reason: null,
  };
}

export function zoneGoldTotals(camps, data, timeSeconds) {
  const totals = {};
  for (const camp of camps ?? []) {
    if (typeof camp.zone !== "string") continue;
    const entry = totals[camp.zone] ??= { min: 0, mean: 0, max: 0, campCount: 0, reason: null };
    const value = campExpectedGold(camp, data, camps, timeSeconds);
    entry.campCount += 1;
    if (value.reason) {
      entry.min = null; entry.mean = null; entry.max = null;
      entry.reason ??= value.reason;
    } else if (entry.reason === null) {
      entry.min += value.min;
      entry.mean += value.mean;
      entry.max += value.max;
    }
  }
  return totals;
}

export function routeTotals(campIds, camps, data, timeSeconds) {
  const byId = new Map((camps ?? []).map(camp => [camp.id, camp]));
  let expectedGold = 0;
  let distance = 0;
  let reason = null;
  let previous = null;
  for (const id of campIds ?? []) {
    const camp = byId.get(id);
    if (!camp) { reason ??= "camp_position_unknown"; previous = null; continue; }
    const value = campExpectedGold(camp, data, camps, timeSeconds);
    if (value.reason) reason ??= value.reason;
    else if (reason === null) expectedGold += value.mean;
    if (previous) distance += Math.hypot(camp.x - previous.x, camp.y - previous.y);
    previous = camp;
  }
  if (reason) expectedGold = null;
  return { expectedGold, distance, walkSeconds: distance / JUNGLE_ROUTE_SPEED, ...(reason ? { reason } : {}) };
}

export function readSavedJungleRoutes(storage) {
  try {
    const parsed = JSON.parse(storage.getItem(SAVED_ROUTE_KEY) ?? "[]");
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(route => route && typeof route.name === "string" && route.name.trim()
      && Array.isArray(route.campIds) && route.campIds.every(id => Number.isInteger(id) && id >= 0))
      .slice(0, SAVED_JUNGLE_ROUTE_LIMIT)
      .map(route => ({ name: route.name.trim(), campIds: route.campIds.slice() }));
  } catch {
    return [];
  }
}

export function writeSavedJungleRoutes(storage, routes) {
  try {
    storage.setItem(SAVED_ROUTE_KEY, JSON.stringify((routes ?? []).slice(0, SAVED_JUNGLE_ROUTE_LIMIT)));
    return true;
  } catch {
    return false;
  }
}

export function upsertSavedJungleRoute(routes, name, campIds) {
  const cleanName = typeof name === "string" ? name.trim() : "";
  if (!cleanName) return { ok: false, reason: "name_required", routes };
  const current = Array.isArray(routes) ? routes : [];
  const found = current.findIndex(route => route.name.toLocaleLowerCase() === cleanName.toLocaleLowerCase());
  if (found < 0 && current.length >= SAVED_JUNGLE_ROUTE_LIMIT) return { ok: false, reason: "route_limit", routes: current };
  const next = current.slice();
  const saved = { name: cleanName, campIds: (campIds ?? []).filter(id => Number.isInteger(id) && id >= 0) };
  if (found >= 0) next[found] = saved;
  else next.push(saved);
  return { ok: true, routes: next };
}

function latestAt(schedule, seconds) {
  if (!schedule || typeof schedule !== "object") return null;
  const entries = Object.entries(schedule)
    .map(([time, value]) => [Number(time), value])
    .filter(([time]) => finite(time) && time <= seconds)
    .sort((left, right) => left[0] - right[0]);
  return entries.at(-1)?.[1] ?? null;
}

function periodicCount(schedule, seconds, waveNumber) {
  const entry = latestAt(schedule, seconds);
  if (!entry || !finite(entry.first_wave) || !finite(entry.every_n_waves) || entry.every_n_waves <= 0
    || !finite(entry.count ?? 1) || waveNumber < entry.first_wave) return 0;
  return (waveNumber - entry.first_wave) % entry.every_n_waves === 0 ? (entry.count ?? 1) : 0;
}

export function laneWaveAt(seconds, rules) {
  const safeSeconds = nonNegativeSeconds(seconds);
  const every = rules?.lane?.wave_every_s;
  if (!finite(every) || every <= 0) return { waveNumber: null, melee: null, ranged: null, flagbearer: null, siege: null };
  const waveNumber = Math.floor(safeSeconds / every) + 1;
  const meleeTotal = latestAt(rules.lane.melee, safeSeconds);
  const ranged = latestAt(rules.lane.ranged, safeSeconds);
  const flagbearer = periodicCount(rules.lane.flagbearer, safeSeconds, waveNumber);
  const siege = periodicCount(rules.lane.siege, safeSeconds, waveNumber);
  if (!finite(meleeTotal) || !finite(ranged)) return { waveNumber, melee: null, ranged: null, flagbearer, siege };
  return {
    waveNumber,
    melee: Math.max(0, meleeTotal - flagbearer),
    ranged,
    flagbearer,
    siege,
  };
}

function laneBountyForType(type, units, rules) {
  const direct = units?.[type];
  if (direct !== undefined) return bountyParts(direct);
  const mapping = rules?.lane?.unit_ids?.[type];
  const ids = typeof mapping === "string" ? [mapping]
    : Array.isArray(mapping) ? mapping
      : mapping && typeof mapping === "object" ? Object.values(mapping) : [];
  for (const id of ids) {
    if (units?.[id] !== undefined) return bountyParts(units[id]);
    const fallback = rules?.fallback_bounty?.units?.[id];
    if (Array.isArray(fallback)) return bountyParts(fallback);
  }
  const fallback = rules?.fallback_bounty?.units?.[type];
  return Array.isArray(fallback) ? bountyParts(fallback) : [null, null, null];
}

function addNullable(current, value) {
  return current === null || value === null ? null : current + value;
}

export function laneUnitBountyAt(type, seconds, units, rules) {
  const upgrades = Math.floor(nonNegativeSeconds(seconds) / (rules?.lane?.creep_upgrade_every_s ?? 450));
  const [baseMin, baseMax, baseXp] = laneBountyForType(type, units, rules);
  const goldGrowth = rules?.lane?.gold_growth?.[type];
  const xpGrowth = rules?.lane?.xp_growth?.[type] ?? 0;
  return {
    goldMin: finite(baseMin) && finite(goldGrowth) ? baseMin + goldGrowth * upgrades : null,
    goldMax: finite(baseMax) && finite(goldGrowth) ? baseMax + goldGrowth * upgrades : null,
    xp: finite(baseXp) && finite(xpGrowth) ? baseXp + xpGrowth * upgrades : null,
  };
}

export function laneWaveGold(wave, seconds, units, rules) {
  const composition = typeof wave === "number" ? laneWaveAt((wave - 1) * (rules?.lane?.wave_every_s ?? 30), rules) : wave;
  let goldMin = 0;
  let goldMax = 0;
  let xp = 0;
  let flagbearerBonusMean = 0;
  const counts = { melee: composition?.melee, ranged: composition?.ranged, flagbearer: composition?.flagbearer, siege: composition?.siege };
  for (const [type, rawCount] of Object.entries(counts)) {
    if (!finite(rawCount) || rawCount < 0) {
      if (rawCount !== 0) { goldMin = null; goldMax = null; xp = null; }
      continue;
    }
    if (rawCount === 0) continue;
    const { goldMin: unitMin, goldMax: unitMax, xp: unitXp } = laneUnitBountyAt(type, seconds, units, rules);
    goldMin = addNullable(goldMin, unitMin === null ? null : unitMin * rawCount);
    goldMax = addNullable(goldMax, unitMax === null ? null : unitMax * rawCount);
    xp = addNullable(xp, unitXp === null ? null : unitXp * rawCount);
    if (type === "flagbearer") {
      const bonus = rules?.lane?.flagbearer_bonus;
      const bonusPct = bonus?.bounty_pct;
      const extra = finite(unitMin) && finite(unitMax) && finite(bonus?.flat) && finite(bonusPct)
        ? (bonus.flat + ((unitMin + unitMax) / 2) * (bonusPct / 100)) * rawCount
        : null;
      flagbearerBonusMean = addNullable(flagbearerBonusMean, extra);
      if (finite(unitMin) && finite(unitMax) && finite(bonus?.flat) && finite(bonusPct)) {
        goldMin = addNullable(goldMin, (bonus.flat + unitMin * (bonusPct / 100)) * rawCount);
        goldMax = addNullable(goldMax, (bonus.flat + unitMax * (bonusPct / 100)) * rawCount);
      } else {
        goldMin = null;
        goldMax = null;
      }
    }
  }
  return {
    goldMin,
    goldMax,
    goldMean: goldMin === null || goldMax === null ? null : (goldMin + goldMax) / 2,
    xp,
    flagbearerBonusMean,
  };
}

export function laneGoldPerMinute(minute, units, rules) {
  if (!finite(minute) || minute < 0) return { goldMin: null, goldMax: null, goldMean: null, xp: null, flagbearerBonusMean: null };
  const start = minute * 60;
  const results = [start, start + 30].map(seconds => laneWaveGold(laneWaveAt(seconds, rules), seconds, units, rules));
  const sums = key => results.reduce((sum, result) => addNullable(sum, result[key]), 0);
  const goldMin = sums("goldMin");
  const goldMax = sums("goldMax");
  return {
    goldMin,
    goldMax,
    goldMean: goldMin === null || goldMax === null ? null : (goldMin + goldMax) / 2,
    xp: sums("xp"),
    flagbearerBonusMean: sums("flagbearerBonusMean"),
  };
}

export function neutralStatsAt(unit, seconds, rules) {
  const upgrades = neutralUpgradeCount(seconds, rules);
  const growth = rules?.neutral_upgrade?.per_upgrade ?? {};
  const [baseMin, baseMax, baseXp] = bountyParts(unit);
  const bonusMin = Math.ceil(upgrades / 2);
  const bonusMax = Math.floor(upgrades / 2);
  return {
    hp: withGrowth(unit?.hp, growth.hp, upgrades),
    armor: withGrowth(unit?.armor, growth.armor, upgrades),
    damage_min: withGrowth(unit?.damage_min, growth.damage, upgrades),
    damage_max: withGrowth(unit?.damage_max, growth.damage, upgrades),
    attack_speed_bonus: finite(growth.attack_speed) ? growth.attack_speed * upgrades : null,
    xp: withGrowth(baseXp, growth.xp, upgrades),
    gold_min: finite(baseMin) ? baseMin + bonusMin : null,
    gold_max: finite(baseMax) ? baseMax + bonusMax : null,
    grown: upgrades > 0,
  };
}

export function laneRuleChangeTimes(rules) {
  const times = new Set();
  for (const key of ["melee", "ranged", "flagbearer", "siege"]) {
    for (const time of Object.keys(rules?.lane?.[key] ?? {})) {
      const value = Number(time);
      if (finite(value) && value >= 0) times.add(value);
    }
  }
  return [...times].sort((left, right) => left - right);
}

export function neutralTierAt(seconds, rules) {
  const every = rules?.neutral_upgrade?.every_s;
  const max = rules?.neutral_upgrade?.max;
  if (!finite(every) || every <= 0 || !finite(max) || max < 0) return { upgrades: null, nextAtSeconds: null };
  const upgrades = neutralUpgradeCount(seconds, rules);
  return { upgrades, nextAtSeconds: upgrades >= max ? null : (upgrades + 1) * every };
}

const LANE_IDS = ["top", "mid", "bot"];
const LANE_SIDES = ["radiant", "dire"];

/**
 * A move-speed data source for lane arrival: { source, build, melee: { radiant, dire } }.
 * The installed game is one possible source; a central game database can supply the same block later.
 */
export function laneMoveSpeedFromUnits(units, rules, label) {
  const ids = rules?.lane?.unit_ids?.melee;
  const speed = side => {
    const id = ids && typeof ids === "object" && !Array.isArray(ids) ? ids[side] : null;
    const value = typeof id === "string" ? units?.[id]?.move_speed : null;
    return finite(value) && value > 0 ? value : null;
  };
  return { source: label?.source ?? null, build: finite(label?.build) ? label.build : null, melee: { radiant: speed("radiant"), dire: speed("dire") } };
}

/**
 * Seconds from a wave's spawn until its lead creep reaches the river midpoint of its lane, per side.
 * Pure; no default speed or distance: a missing input is an unknown with a reason.
 */
export function laneWaveArrivalSeconds({ waveNumber, lane, side }, speedSource, rules) {
  const unknown = reason => ({ spawnSeconds, travelSeconds: null, arrivalSeconds: null, basis: null, clashSeconds: null, speed: null, pathLength: null,
    speedSource: null, needsCheck: false, reason });
  const every = rules?.lane?.wave_every_s;
  const spawnSeconds = finite(every) && every > 0 && Number.isInteger(waveNumber) && waveNumber >= 1 ? (waveNumber - 1) * every : null;
  if (spawnSeconds === null) return unknown("wave_schedule_unknown");
  if (!LANE_IDS.includes(lane) || !LANE_SIDES.includes(side)) return unknown("lane_path_unknown");
  const path = rules?.lane?.paths?.[lane]?.[side];
  const modifiersUnverified = rules?.lane?.speed_modifiers?.status !== "verified";
  const sideLaneCheck = modifiersUnverified && lane !== "mid";
  const speed = speedSource?.melee?.[side];
  const knownSpeed = finite(speed) && speed > 0 ? speed : null;
  const length = finite(path?.length_to_river) && path.length_to_river > 0 ? path.length_to_river : null;
  const computed = length !== null && knownSpeed !== null ? length / knownSpeed : null;
  const label = knownSpeed === null ? null : { source: speedSource?.source ?? null, build: speedSource?.build ?? null };
  if (finite(path?.observed_travel_s) && path.observed_travel_s >= 0) {
    const travelSeconds = path.observed_travel_s;
    return {
      spawnSeconds, travelSeconds, arrivalSeconds: spawnSeconds + travelSeconds, basis: "observed", clashSeconds: null, speed: knownSpeed, pathLength: length,
      speedSource: label, needsCheck: sideLaneCheck || (computed !== null && Math.abs(computed - travelSeconds) > 1), reason: null,
    };
  }
  // An off-lane wave that meets the enemy before the river never reaches it: report the clash instead of length / speed.
  const clash = rules?.lane?.paths?.[lane]?.clash?.observed_s;
  if (finite(clash) && clash >= 0 && (computed === null || clash < computed)) {
    return {
      spawnSeconds, travelSeconds: null, arrivalSeconds: null, basis: "clash", clashSeconds: clash, speed: knownSpeed, pathLength: length,
      speedSource: label, needsCheck: sideLaneCheck, reason: null,
    };
  }
  if (length === null) return unknown("lane_path_unknown");
  if (knownSpeed === null) return unknown("move_speed_unknown");
  return {
    spawnSeconds, travelSeconds: computed, arrivalSeconds: spawnSeconds + computed, basis: "computed", clashSeconds: null, speed: knownSpeed, pathLength: length,
    speedSource: label, needsCheck: sideLaneCheck, reason: null,
  };
}
