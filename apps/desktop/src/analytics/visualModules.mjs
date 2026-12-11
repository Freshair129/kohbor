// UI-036: every Analytics visual is one module. A module declares its id, titles, scope, needed replay fields, source and
// minimum sample, and supplies a pure build (data + filters -> model), a draw (model -> primitives, reads no data), a legend
// and a table. A module without a legend or a table function is not registered.
import { binSamples, blurGrid, cellOf, worldToMapPixel } from "../replay/heatmapMerge.mjs";
import { buildLeadSeries } from "./matchPageModel.mjs";

export const NOT_IN_REPLAY = "ไม่มีในรีเพลย์รุ่นนี้ / not in this replay version";
export const SOURCE_REPLAY = "replay_file";
export const HEAT_GRID = 64;
const finite = value => typeof value === "number" && Number.isFinite(value);

export const DEFAULT_FILTERS = Object.freeze({
  scope: "match", // "match" or "multi"
  patch: null,
  perspective: "all",
  heroIds: null, // null = every hero the perspective allows
  range: null, // [fromSeconds, toSeconds] or null for the whole match
  flip: false, // side normalisation, off by default
});

const REQUIRED = ["id", "th", "en", "scope", "needs", "source", "minSample", "build", "draw", "legend", "table"];

export function validateModuleDefinition(def) {
  const problems = [];
  for (const key of REQUIRED) if (def?.[key] === undefined || def?.[key] === null) problems.push(`missing ${key}`);
  if (!["match", "multi", "both"].includes(def?.scope)) problems.push("scope must be match, multi or both");
  if (!Array.isArray(def?.needs)) problems.push("needs must be a list");
  if (!Number.isInteger(def?.minSample) || def.minSample < 0) problems.push("minSample must be a whole number set in the definition");
  for (const fn of ["build", "draw", "legend", "table"]) if (typeof def?.[fn] !== "function") problems.push(`${fn} must be a function`);
  return problems;
}

export function createModuleRegistry() {
  const modules = new Map();
  return {
    register(def) {
      const problems = validateModuleDefinition(def);
      if (problems.length > 0) return { ok: false, problems };
      if (modules.has(def.id)) return { ok: false, problems: ["duplicate id"] };
      modules.set(def.id, Object.freeze(def));
      return { ok: true };
    },
    get: id => modules.get(id) ?? null,
    list: () => [...modules.values()],
  };
}

/** Heroes that pass the shared filter (perspective already resolved by the caller into `heroIds` when it is not null). */
function selectedHeroes(data, filters) {
  const heroes = Array.isArray(data?.match?.heroes) ? data.match.heroes : [];
  const wanted = filters?.heroIds ? new Set(filters.heroIds) : null;
  return heroes.filter(hero => typeof hero?.id === "string" && (!wanted || wanted.has(hero.id)));
}

function inRange(time, range) {
  return !range || (time >= range[0] && time <= range[1]);
}

function ownSide(data) {
  const heroes = Array.isArray(data?.match?.heroes) ? data.match.heroes : [];
  const own = heroes.find(hero => hero?.id === data?.ownHeroId);
  return own && (own.team === 2 || own.team === 3) ? own.team : null;
}

/** ally = ring, enemy = diamond, unknown own side = square. Never colour alone. */
export function sideShape(team, own) {
  if (own === null || !(team === 2 || team === 3)) return "square";
  return team === own ? "ring" : "diamond";
}

/**
 * Check the shared preconditions. Returns the first reason a module cannot draw, or null.
 * `needs` entries are { field, present(data) } so the reason names the field the replay lacks.
 */
export function moduleBlock(def, data, filters) {
  for (const need of def.needs) if (!need.present(data, filters)) return { state: "missing_field", reason: need.reason ?? `${NOT_IN_REPLAY}: ${need.field}`, field: need.field };
  return null;
}

/** Run a module: missing field and too-small sample both draw nothing and say why. */
export function runModule(def, data, filters = DEFAULT_FILTERS) {
  const merged = { ...DEFAULT_FILTERS, ...filters };
  const block = moduleBlock(def, data, merged);
  if (block) return { id: def.id, state: block.state, reason: block.reason, model: null, source: def.source };
  const model = def.build(data, merged);
  if (!model || model.state === "missing_field") return { id: def.id, state: "missing_field", reason: model?.reason ?? NOT_IN_REPLAY, model: null, source: def.source };
  if ((model.sample ?? 0) < def.minSample) {
    return { id: def.id, state: "small_sample", reason: `ตัวอย่างน้อยเกินไป (${model.sample ?? 0} จาก ${def.minSample}) / sample too small (${model.sample ?? 0} of ${def.minSample})`, model: null, source: def.source };
  }
  return { id: def.id, state: "ok", reason: null, model, source: def.source };
}

const hasCalibration = { field: "map calibration", present: data => !!data?.calibration && worldToMapPixel(0, 0, data.calibration) !== null, reason: "ไม่ทราบค่าปรับแผนที่ของแพตช์นี้ / map calibration unknown for this patch" };
const hasPositions = { field: "heroes[].pos + alive", present: data => (data?.match?.heroes ?? []).some(hero => Array.isArray(hero?.pos) && Array.isArray(hero?.alive)) };

function positionSamples(data, filters) {
  const t0 = finite(data?.match?.t0) ? data.match.t0 : 0;
  const out = [];
  for (const hero of selectedHeroes(data, filters)) {
    if (!Array.isArray(hero.pos) || !Array.isArray(hero.alive)) continue;
    for (let i = 0; i < hero.pos.length; i++) {
      if (!hero.alive[i]) continue;
      const p = hero.pos[i];
      if (!Array.isArray(p) || !inRange(t0 + i, filters.range)) continue;
      out.push({ x: p[0], y: p[1], flip: filters.flip && hero.team === 3, t: t0 + i, heroId: hero.id });
    }
  }
  return out;
}

function heatModel(data, filters) {
  const samples = positionSamples(data, filters);
  const grid = binSamples(samples.map(s => ({ x: s.x, y: s.y, flip: s.flip })), data.calibration, HEAT_GRID, false);
  const blurred = blurGrid(grid.counts, HEAT_GRID);
  let max = 0;
  for (const v of blurred) if (v > max) max = v;
  const cells = [];
  for (let j = 0; j < blurred.length; j++) {
    const v = max > 0 ? blurred[j] / max : 0;
    if (v < 0.02) continue;
    cells.push({ x: j % HEAT_GRID, y: Math.floor(j / HEAT_GRID), level: v });
  }
  return { sample: grid.inside, outside: grid.outside, cells, range: filters.range, flip: filters.flip, heroCount: new Set(samples.map(s => s.heroId)).size };
}

const heatDraw = model => model.cells.map(cell => ({ shape: "rect", x: cell.x / HEAT_GRID, y: cell.y / HEAT_GRID, w: 1 / HEAT_GRID, h: 1 / HEAT_GRID, opacity: Math.round((0.15 + 0.8 * Math.sqrt(cell.level)) * 100) / 100, hue: "heat" }));
const heatLegend = model => [
  { id: "heat", th: "ยิ่งเข้ม ยิ่งอยู่นาน (ความหนาแน่นสัมพัทธ์ ไม่ใช่เวลาจริง)", en: "Darker = more time spent (relative density, not seconds)" },
  ...(model.flip ? [{ id: "flip", th: "หมุน 180° ให้ฐานอยู่มุมเดียวกัน (โดยประมาณ)", en: "Rotated 180° (approximate)" }] : []),
];
const heatTable = model => ({
  columns: ["x", "y", "ความหนาแน่นสัมพัทธ์ / relative density"],
  rows: [...model.cells].sort((a, b) => b.level - a.level).slice(0, 30).map(cell => [cell.x, cell.y, Math.round(cell.level * 100) / 100]),
});

export const MOVEMENT_HEATMAP = {
  id: "movement-heatmap", th: "ฮีทแมปการเคลื่อนที่", en: "Movement heatmap", scope: "both",
  needs: [hasPositions, hasCalibration], source: SOURCE_REPLAY, minSample: 30,
  build: heatModel, draw: heatDraw, legend: heatLegend, table: heatTable,
};

export const TIME_BRUSHED_HEATMAP = {
  id: "time-brushed-heatmap", th: "ฮีทแมปตามช่วงเวลา", en: "Time-brushed heatmap", scope: "match",
  needs: [hasPositions, hasCalibration, { field: "time range", present: (_data, filters) => Array.isArray(filters?.range), reason: "ยังไม่ได้เลือกช่วงเวลาที่แถบเวลา / no range brushed on the scrubber" }],
  source: SOURCE_REPLAY, minSample: 30,
  build: heatModel, draw: heatDraw, legend: heatLegend, table: heatTable,
};

export const DEATH_KILL_MAP = {
  id: "death-kill-map", th: "แผนที่การตายและการสังหาร", en: "Death and kill map", scope: "both",
  needs: [hasPositions, hasCalibration, { field: "deaths[]", present: data => Array.isArray(data?.match?.deaths) }],
  source: SOURCE_REPLAY, minSample: 1,
  build(data, filters) {
    const t0 = finite(data.match.t0) ? data.match.t0 : 0;
    const own = ownSide(data);
    const heroes = new Map((data.match.heroes ?? []).map(hero => [hero.id, hero]));
    const wanted = new Set(selectedHeroes(data, filters).map(hero => hero.id));
    const pins = [];
    let outside = 0;
    for (const death of data.match.deaths) {
      const hero = heroes.get(death?.hero);
      if (!hero || !wanted.has(hero.id) || !finite(death.t) || !inRange(death.t, filters.range) || !Array.isArray(hero.pos)) continue;
      const point = hero.pos[Math.max(0, Math.min(hero.pos.length - 1, Math.floor(death.t) - t0))];
      if (!Array.isArray(point)) continue;
      const cell = cellOf(point[0], point[1], data.calibration, 1000, filters.flip && hero.team === 3);
      if (!cell) { outside += 1; continue; }
      pins.push({ x: (cell[0] + 0.5) / 1000, y: (cell[1] + 0.5) / 1000, t: death.t, heroId: hero.id, killer: typeof death.killer === "string" ? death.killer : null, shape: sideShape(hero.team, own) });
    }
    return { sample: pins.length, outside, pins, sideKnown: own !== null };
  },
  draw: model => model.pins.map(pin => ({ shape: pin.shape, x: pin.x, y: pin.y, r: 0.012, hue: "death" })),
  legend: model => [
    { id: "ring", shape: "ring", th: "ฝั่งเดียวกับฉัน", en: "My side" },
    { id: "diamond", shape: "diamond", th: "ฝั่งศัตรู", en: "Enemy side" },
    ...(model.sideKnown ? [] : [{ id: "square", shape: "square", th: "ไม่ทราบฮีโร่ของฉัน จึงแยกฝั่งไม่ได้", en: "Own hero unknown, side not shown" }]),
  ],
  table: model => ({ columns: ["เวลา / time", "ฮีโร่ / hero", "ผู้ฆ่า / killer"], rows: [...model.pins].sort((a, b) => a.t - b.t).map(pin => [pin.t, pin.heroId, pin.killer ?? "—"]) }),
};

function wardTracks(data) {
  const world = data?.world;
  const tracks = Array.isArray(world?.tracks) ? world.tracks : null;
  if (!tracks || !finite(world?.qu)) return null;
  return tracks.filter(track => track?.k === "ward" && Array.isArray(track.p) && track.p.length >= 3 && Array.isArray(track.p[1]) && Array.isArray(track.p[2]) && finite(track.p[1][0]) && finite(track.p[2][0]));
}

export const VISION_MAP = {
  id: "vision-map", th: "แผนที่วิชั่น (วอร์ด)", en: "Vision map", scope: "match",
  needs: [hasCalibration, { field: "world.tracks (ward)", present: data => wardTracks(data) !== null }],
  source: SOURCE_REPLAY, minSample: 1,
  build(data, filters) {
    const own = ownSide(data);
    const wards = [];
    for (const track of wardTracks(data)) {
      const from = finite(track.t0) ? track.t0 : null;
      const to = finite(track.t1) ? track.t1 : null;
      if (from === null || to === null) continue;
      if (filters.range && (to < filters.range[0] || from > filters.range[1])) continue;
      const wx = track.p[1][0] * data.world.qu;
      const wy = track.p[2][0] * data.world.qu;
      const cell = cellOf(wx, wy, data.calibration, 1000, filters.flip && track.team === 3);
      if (!cell) continue;
      // No ward type is drawn: the type is not verified in the bundle (UI-034).
      wards.push({ x: (cell[0] + 0.5) / 1000, y: (cell[1] + 0.5) / 1000, team: track.team, from, to, lifetime: Math.round((to - from) * 10) / 10, shape: sideShape(track.team, own) });
    }
    return { sample: wards.length, wards, sideKnown: own !== null };
  },
  draw: model => model.wards.map(ward => ({ shape: ward.shape, x: ward.x, y: ward.y, r: 0.012, hue: "ward" })),
  legend: () => [
    { id: "ring", shape: "ring", th: "วอร์ดฝั่งเดียวกับฉัน", en: "My side ward" },
    { id: "diamond", shape: "diamond", th: "วอร์ดฝั่งศัตรู", en: "Enemy ward" },
    { id: "notype", th: "ยังไม่แสดงชนิดวอร์ด จนกว่าจะยืนยันชนิดในบันเดิล", en: "Ward type is not shown until verified in the bundle" },
  ],
  table: model => ({ columns: ["วางเมื่อ / placed", "หมดอายุ / ended", "อายุ s / lifetime", "ทีม / team"], rows: [...model.wards].sort((a, b) => a.from - b.from).map(ward => [ward.from, ward.to, ward.lifetime, ward.team === 2 ? "Radiant" : ward.team === 3 ? "Dire" : "—"]) }),
};

export const OBJECTIVE_STRIP = {
  id: "objective-strip", th: "แถบเป้าหมาย", en: "Objective strip", scope: "match",
  needs: [{ field: "digest.objectives", present: data => !!data?.digest?.objectives && typeof data.digest.objectives === "object" }],
  source: SOURCE_REPLAY, minSample: 1,
  build(data, filters) {
    const duration = finite(data?.durationSeconds) && data.durationSeconds > 0 ? data.durationSeconds : null;
    if (duration === null) return { state: "missing_field", reason: "ไม่ทราบความยาวแมตช์ / match duration unknown" };
    const objectives = data.digest.objectives;
    const marks = [];
    for (const building of Array.isArray(objectives.buildings) ? objectives.buildings : []) {
      if (building?.destroyed === true && finite(building.destroyed_at_s)) marks.push({ kind: "building", time: building.destroyed_at_s, team: building.team ?? null, label: building.name ?? "building" });
    }
    for (const track of Array.isArray(objectives.other_tracks) ? objectives.other_tracks : []) {
      const name = typeof track?.name === "string" ? track.name : "";
      const kind = /roshan/i.test(name) ? "roshan" : /tormentor/i.test(name) ? "tormentor" : null;
      if (kind && finite(track.t)) marks.push({ kind, time: track.t, team: track.team ?? null, label: name });
    }
    const shown = marks.filter(mark => inRange(mark.time, filters.range)).sort((a, b) => a.time - b.time);
    return { sample: shown.length, marks: shown, duration };
  },
  draw: model => model.marks.map(mark => ({ shape: mark.kind === "building" ? "square" : "diamond", x: Math.min(1, mark.time / model.duration), y: mark.kind === "building" ? 0.3 : mark.kind === "roshan" ? 0.55 : 0.8, r: 0.02, hue: mark.kind })),
  legend: () => [
    { id: "building", shape: "square", th: "อาคารถูกทำลาย", en: "Building destroyed" },
    { id: "roshan", shape: "diamond", th: "Roshan", en: "Roshan" },
    { id: "tormentor", shape: "diamond", th: "Tormentor", en: "Tormentor" },
  ],
  table: model => ({ columns: ["เวลา / time", "ชนิด / kind", "ชื่อ / name"], rows: model.marks.map(mark => [mark.time, mark.kind, mark.label]) }),
};

export const ADVANTAGE_RIVER = {
  id: "advantage-river", th: "แม่น้ำความได้เปรียบ", en: "Advantage river", scope: "match",
  needs: [{ field: "heroes[].series_per_min", present: data => (data?.digest?.heroes ?? []).some(hero => Array.isArray(hero?.series_per_min)) }],
  source: SOURCE_REPLAY, minSample: 3,
  build(data, filters) {
    const lead = buildLeadSeries(data.digest);
    if (lead.state !== "available") return { state: "missing_field", reason: lead.reason };
    const points = lead.nw.filter(row => row.lead !== null && inRange(row.minute * 60, filters.range));
    const max = points.reduce((m, row) => Math.max(m, Math.abs(row.lead)), 0);
    return { sample: points.length, points, max, kills: (data.digest.deaths ?? []).filter(d => finite(d?.time_s)).map(d => d.time_s) };
  },
  draw: model => {
    const span = Math.max(1, model.points[model.points.length - 1].minute - model.points[0].minute);
    const first = model.points[0].minute;
    return [{ shape: "poly", points: model.points.map(row => [(row.minute - first) / span, model.max === 0 ? 0.5 : 0.5 - 0.5 * (row.lead / model.max)]), hue: "river" }, { shape: "line", x1: 0, y1: 0.5, x2: 1, y2: 0.5, hue: "axis" }];
  },
  legend: () => [
    { id: "up", th: "เหนือเส้นกลาง = Radiant นำมูลค่าสุทธิ", en: "Above the line = Radiant leads net worth" },
    { id: "down", th: "ใต้เส้นกลาง = Dire นำมูลค่าสุทธิ", en: "Below the line = Dire leads net worth" },
    { id: "gap", th: "นาทีที่ฮีโร่ไม่ครบ 10 คนไม่ถูกวาด", en: "Minutes without all ten heroes are left out" },
  ],
  table: model => ({ columns: ["นาที / minute", "Radiant − Dire (net worth)"], rows: model.points.map(row => [row.minute, row.lead]) }),
};

export const ANALYTICS_MODULES = createModuleRegistry();
for (const def of [MOVEMENT_HEATMAP, DEATH_KILL_MAP, TIME_BRUSHED_HEATMAP, VISION_MAP, OBJECTIVE_STRIP, ADVANTAGE_RIVER]) {
  const result = ANALYTICS_MODULES.register(def);
  if (!result.ok) throw new Error(`visual module ${def.id}: ${result.problems.join(", ")}`);
}
