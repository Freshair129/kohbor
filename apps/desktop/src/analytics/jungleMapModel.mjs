export const JUNGLE_MAP_PATCH = "7.42";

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

export function replayJungleSectionVisible(bundle) {
  const schema = bundle?.manifest?.schema ?? bundle?.match?.meta?.schema;
  return schemaAtLeast33(schema);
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
