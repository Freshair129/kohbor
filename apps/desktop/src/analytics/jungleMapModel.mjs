export const JUNGLE_MAP_PATCH = "7.42";
export const JUNGLE_ROUTE_SPEED = 310;
export const SAVED_JUNGLE_ROUTE_LIMIT = 20;
const SAVED_ROUTE_KEY = "kohbor.analytics.jungle.routes.v1";

export function squareMapGeometry(containerWidth, containerHeight) {
  const width = Number.isFinite(containerWidth) && containerWidth > 0 ? containerWidth : 0;
  const height = Number.isFinite(containerHeight) && containerHeight > 0 ? containerHeight : 0;
  const size = Math.floor(Math.min(width, height));
  return {
    size,
    canvas: { width: size, height: size },
    image: { width: size, height: size },
    markerLayer: { width: size, height: size },
  };
}

export function markerDiameter(size, mapSize) {
  const ratio = { small: 0.04, medium: 0.045, large: 0.05, ancient: 0.055 }[size];
  const minimum = { small: 20, medium: 21, large: 22, ancient: 23 }[size];
  if (ratio === undefined || minimum === undefined) return 20;
  const safeMapSize = Number.isFinite(mapSize) ? Math.max(0, mapSize) : 0;
  return Math.max(minimum, Math.round(safeMapSize * ratio));
}

export function upgradeCount(timeSeconds) {
  if (!Number.isFinite(timeSeconds) || timeSeconds <= 0) return 0;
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
    const bountyRecord = units?.[unitId];
    const bounty = Array.isArray(bountyRecord) ? bountyRecord : bountyRecord?.bounty;
    if (!Array.isArray(bounty) || bounty.length < 2 || !bounty.slice(0, 2).every(value => Number.isFinite(value) && value >= 0)
      || !Number.isInteger(count) || count < 0) return null;
    min += (bounty[0] + Math.ceil(upgrades / 2)) * count;
    max += (bounty[1] + Math.floor(upgrades / 2)) * count;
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
  const groupGold = ranges;
  const mean = ranges.reduce((sum, range) => sum + (range.min + range.max) / 2, 0) / ranges.length;
  return {
    min: Math.min(...ranges.map(range => range.min)),
    mean,
    max: Math.max(...ranges.map(range => range.max)),
    groupGold,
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

export function campMapPoint(camp, calibration) {
  if (!camp || !calibration || !Number.isFinite(calibration.size) || calibration.size <= 0
    || ![calibration.a, calibration.b, calibration.c, calibration.d, camp.x, camp.y].every(Number.isFinite)) return null;
  return {
    x: ((calibration.a * camp.x + calibration.b) / calibration.size) * 100,
    y: ((calibration.c * camp.y + calibration.d) / calibration.size) * 100,
  };
}

export function schemaAtLeast33(schema) {
  if (typeof schema !== "string") return false;
  const match = /^(\d+)\.(\d+)$/.exec(schema);
  if (!match) return false;
  const major = Number(match[1]);
  const minor = Number(match[2]);
  return major > 3 || (major === 3 && minor >= 3);
}

function referenceForBundleCamp(campId, bundleCamps, referenceCamps) {
  const source = bundleCamps?.find(camp => camp?.id === campId);
  if (!source || !Number.isFinite(source.x) || !Number.isFinite(source.y)) return null;
  const nearest = (referenceCamps ?? []).map(camp => ({
    camp,
    distance: Math.hypot(source.x - camp.x, source.y - camp.y),
  })).sort((left, right) => left.distance - right.distance);
  const best = nearest[0];
  const next = nearest[1];
  if (!best || !next || best.distance > 600 || next.distance - best.distance <= 600) return null;
  return best.camp;
}

function neutralGoldRows(bundle, ownHeroId) {
  const heroes = bundle?.match?.heroes;
  if (!Array.isArray(heroes)) return { reason: "own_hero_missing" };
  const hero = heroes.find(candidate => candidate?.id === ownHeroId);
  if (!hero) return { reason: "own_hero_missing" };
  if (!Array.isArray(hero.neut_gold)) return { reason: typeof hero.neut_gold_reason === "string" && hero.neut_gold_reason ? hero.neut_gold_reason : "neutral_gold_unavailable" };
  return { rows: hero.neut_gold };
}

export function ownJungleRoute({ bundle, ownHeroId, hashLinked, beforeSeconds = 600, referenceCamps = [] }) {
  const schema = bundle?.manifest?.schema ?? bundle?.match?.meta?.schema;
  if (!schemaAtLeast33(schema)) return { available: false, reason: "requires_schema_3_3" };
  if (!hashLinked) return { available: false, reason: "replay_not_linked_to_own_match" };
  if (typeof ownHeroId !== "string" || !ownHeroId) return { available: false, reason: "own_hero_unknown" };
  const selected = neutralGoldRows(bundle, ownHeroId);
  if (!selected.rows) return { available: false, reason: selected.reason };
  const bundleCamps = bundle?.match?.meta?.camps;
  if (!Array.isArray(bundleCamps)) return { available: false, reason: "camp_positions_unknown" };
  const limit = Number.isFinite(beforeSeconds) ? Math.max(0, beforeSeconds) : Number.POSITIVE_INFINITY;
  let unplacedRows = 0;
  let unresolvedRows = 0;
  const timeline = [];
  selected.rows.forEach((row, index) => {
    if (!Array.isArray(row) || row.length < 3 || !Number.isFinite(row[0])) { unplacedRows += 1; return; }
    const [seconds, campId, gold] = row;
    if (seconds >= limit) return;
    if (campId == null || gold == null || !Number.isInteger(campId) || campId < 0 || !Number.isFinite(gold) || gold < 0) {
      unplacedRows += 1;
      timeline.push({ seconds, index, separator: true });
      return;
    }
    const camp = referenceForBundleCamp(campId, bundleCamps, referenceCamps);
    if (!camp) { unresolvedRows += 1; timeline.push({ seconds, index, separator: true }); return; }
    timeline.push({ seconds, index, camp, gold, separator: false });
  });
  timeline.sort((left, right) => left.seconds - right.seconds || left.index - right.index);
  const visits = [];
  let previousCampId = null;
  for (const row of timeline) {
    if (row.separator) { previousCampId = null; continue; }
    const last = visits[visits.length - 1];
    if (previousCampId === row.camp.id && last?.campId === row.camp.id) last.gold += row.gold;
    else visits.push({ campId: row.camp.id, zone: row.camp.zone, atSeconds: row.seconds, gold: row.gold });
    previousCampId = row.camp.id;
  }
  return {
    available: true,
    visits,
    totalGold: visits.reduce((sum, visit) => sum + visit.gold, 0),
    unplacedRows,
    unresolvedRows,
  };
}

export function observedCampGold({ bundle, ownHeroId, hashLinked, referenceCamps = [] }) {
  const route = ownJungleRoute({ bundle, ownHeroId, hashLinked, beforeSeconds: Number.POSITIVE_INFINITY, referenceCamps });
  if (!route.available) return { available: false, reason: route.reason };
  const goldByCamp = {};
  for (const visit of route.visits) goldByCamp[visit.campId] = (goldByCamp[visit.campId] ?? 0) + visit.gold;
  return {
    available: true,
    goldByCamp,
    unplacedRows: route.unplacedRows,
    unresolvedRows: route.unresolvedRows,
  };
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
