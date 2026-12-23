// Pure models of the Profile views Matches, Heroes, Records and Activity (UI-041 to UI-044).
// Local only: they read the library rows and the replay digests the host already serves. They show no score, grade,
// rank or win probability, carry no data about other players, and never turn an unknown value into zero.
// A row is { matchId, dateMs, ownHero, result, durationS, patch, state }: the adapter in profileRows.ts builds it from a library entry.
import { buildScopeChip } from "./matchPageModel.mjs";
import { PERF_METRICS, ownMetrics } from "./performanceModel.mjs";

const finite = value => typeof value === "number" && Number.isFinite(value);
const text = value => typeof value === "string" && value.length > 0;
const reason = (th, en) => ({ th, en, text: `${th} / ${en}` });

/** Heroes view: the five values of the Performance tab without hero damage (owner O-2, 2026-12-18). */
export const HEROES_METRICS = Object.freeze(PERF_METRICS.filter(def => def.id !== "heroDamage"));
/** Records view: all six values of the Performance tab. `direction` says which end is the best one; the view prints it. */
export const RECORD_METRICS = Object.freeze(PERF_METRICS.map(def => Object.freeze({ ...def, direction: def.id === "deaths" ? "lower" : "higher" })));

const WHY = Object.freeze({
  notReady: reason("รีเพลย์ยังไม่พร้อม (ไม่มีข้อมูลสรุปแมตช์)", "replay not ready (no digest)"),
  noHero: reason("ไม่ทราบฮีโร่ของฉันในแมตช์นี้", "own hero unknown in this match"),
  noPatch: reason("ไม่ทราบแพตช์", "unknown patch"),
  noDigest: reason("อ่านข้อมูลสรุปของแมตช์นี้ไม่ได้", "digest of this match could not be read"),
  noDate: reason("ไม่ทราบวันที่", "date unknown"),
  noResult: reason("ไม่ทราบผลแพ้ชนะ", "result unknown"),
  noDuration: reason("ไม่ทราบความยาวแมตช์", "duration unknown"),
});
const leftOutItem = (row, why) => ({ matchId: row.matchId, reason: why.text, reasonTh: why.th, reasonEn: why.en });
const heroName = heroId => (text(heroId) ? heroId.replace(/^npc_dota_hero_/, "") : null);
const ALL_PATCHES_TH = "ทุกแพตช์";
const ALL_PATCHES_EN = "all patches";

function dedupe(rows) {
  const seen = new Set();
  const out = [];
  for (const row of Array.isArray(rows) ? rows : []) {
    if (!row || !text(row.matchId) || seen.has(row.matchId)) continue;
    seen.add(row.matchId);
    out.push(row);
  }
  return out;
}

const newestFirst = (a, b) => {
  const left = finite(a.dateMs) ? a.dateMs : -Infinity;
  const right = finite(b.dateMs) ? b.dateMs : -Infinity;
  return right - left || (a.matchId < b.matchId ? -1 : a.matchId > b.matchId ? 1 : 0);
};

function chipOf({ count, filteredOut, patch, heroId }) {
  const patchLabel = patch ?? `${ALL_PATCHES_TH} / ${ALL_PATCHES_EN}`;
  return buildScopeChip({ matchCount: count, leftOut: filteredOut, patch: patchLabel, heroFilter: heroId ? heroName(heroId) : undefined });
}

/**
 * The scope shared by the four views. `singlePatch` (Heroes, Records) refuses a mixed or unknown patch by naming the patches found;
 * the lists and the calendar may show every patch when the chip says so. Other patches and other heroes are counted, never dropped silently.
 */
function scopeOf(rows, { patch = null, heroId = null, singlePatch = false } = {}) {
  const all = dedupe(rows);
  const patches = [...new Set(all.map(row => row.patch).filter(text))].sort();
  const hasUnknownPatch = all.some(row => !text(row.patch));
  let effective = text(patch) ? patch : null;
  if (singlePatch && effective === null && all.length > 0) {
    if (patches.length === 1) effective = patches[0];
    else if (patches.length === 0) return { state: "unknown_patch", patches, patch: null, rows: [], filteredOut: 0, unusable: [], total: all.length };
    else return { state: "mixed_patch", patches, patch: null, rows: [], filteredOut: 0, unusable: [], total: all.length };
  }
  const inScope = [];
  const unusable = [];
  let filteredOut = 0;
  for (const row of all) {
    if (effective !== null && text(row.patch) && row.patch !== effective) { filteredOut += 1; continue; }
    if (effective !== null && !text(row.patch)) { if (singlePatch) unusable.push(leftOutItem(row, WHY.noPatch)); else filteredOut += 1; continue; }
    if (text(heroId) && row.ownHero !== heroId) { filteredOut += 1; continue; }
    inScope.push(row);
  }
  return { state: "ok", patches, patch: effective, hasUnknownPatch, rows: inScope, filteredOut, unusable, total: all.length };
}

function refusalOf(scope, { heroId } = {}) {
  const base = { patch: null, patches: scope.patches, scope: { filteredOut: 0, total: scope.total }, chip: chipOf({ count: 0, filteredOut: 0, patch: null, heroId }), leftOut: [], progress: { read: 0, total: 0 }, counted: 0 };
  if (scope.state === "mixed_patch") {
    const names = scope.patches.join(", ");
    const why = reason(`ผสมแพตช์ไม่ได้: เลือกได้ครั้งละแพตช์เดียว (พบ ${names})`, `Cannot mix patches: choose one patch at a time (found ${names})`);
    return { ...base, state: "mixed_patch", reason: why.text, reasonTh: why.th, reasonEn: why.en };
  }
  const why = reason("ไม่ทราบแพตช์ของแมตช์ จึงบอกไม่ได้ว่ารวมแพตช์ใด", "The patch of these matches is unknown, so the patch scope cannot be named");
  return { ...base, state: "unknown_patch", reason: why.text, reasonTh: why.th, reasonEn: why.en };
}

// ---------------------------------------------------------------- UI-041 Matches

/** Profile › Matches: the owner's matches in the scope. The list itself is the library list; this gives its scope, order and facts. */
export function buildProfileMatches({ rows, patch = null, heroId = null } = {}) {
  const scope = scopeOf(rows, { patch, heroId });
  const sorted = [...scope.rows].sort(newestFirst);
  const facts = sorted.map(row => ({
    matchId: row.matchId, dateMs: finite(row.dateMs) ? row.dateMs : null, dateReason: finite(row.dateMs) ? null : WHY.noDate.text,
    ownHero: text(row.ownHero) ? row.ownHero : null, heroReason: text(row.ownHero) ? null : WHY.noHero.text,
    result: row.result === "win" || row.result === "loss" ? row.result : null, resultReason: row.result === "win" || row.result === "loss" ? null : WHY.noResult.text,
    durationS: finite(row.durationS) && row.durationS >= 0 ? row.durationS : null, durationReason: finite(row.durationS) && row.durationS >= 0 ? null : WHY.noDuration.text,
    patch: text(row.patch) ? row.patch : null, state: typeof row.state === "string" ? row.state : "unknown",
  }));
  return {
    state: facts.length === 0 ? "empty" : "ready", count: facts.length, matchIds: facts.map(item => item.matchId), rows: facts,
    patch: scope.patch, patches: scope.patches, scope: { filteredOut: scope.filteredOut, total: scope.total },
    chip: chipOf({ count: facts.length, filteredOut: scope.filteredOut, patch: scope.patch, heroId }),
  };
}

// ---------------------------------------------------------------- digests (UI-042, UI-043)

function usableRows(scope) {
  const usable = [];
  const leftOut = [...scope.unusable];
  for (const row of scope.rows) {
    if (row.state !== "ready") { leftOut.push(leftOutItem(row, WHY.notReady)); continue; }
    if (!text(row.ownHero)) { leftOut.push(leftOutItem(row, WHY.noHero)); continue; }
    usable.push(row);
  }
  return { usable, leftOut };
}

/** The ids whose digests a Heroes or Records view must read: ready, own hero known, in the scope. Nothing else is read. */
export function profileDigestCandidates({ rows, patch = null, heroId = null } = {}) {
  const scope = scopeOf(rows, { patch, heroId, singlePatch: true });
  if (scope.state !== "ok") return [];
  return usableRows(scope).usable.map(row => row.matchId);
}

/** Reads the digests of the usable rows. `digests[id]` absent = still being read, null = no digest. */
function readDigests(rows, leftOut, digests) {
  const counted = [];
  let read = 0;
  const left = [...leftOut];
  for (const row of rows) {
    const digest = digests?.[row.matchId];
    if (digest === undefined) continue;
    read += 1;
    const metrics = digest === null ? null : ownMetricsOf(digest, row.ownHero);
    if (!metrics) { left.push(leftOutItem(row, WHY.noDigest)); continue; }
    counted.push({ row, metrics });
  }
  return { counted, read, leftOut: left };
}

function shared(scope, { heroId, counted, read, total, leftOut, state }) {
  return {
    state, patch: scope.patch, patches: scope.patches, scope: { filteredOut: scope.filteredOut, total: scope.total },
    chip: chipOf({ count: counted, filteredOut: scope.filteredOut, patch: scope.patch, heroId }),
    leftOut, progress: { read, total }, counted, reason: null, reasonTh: null, reasonEn: null,
  };
}

// One digest is read for many renders (a Profile view re-renders as each digest arrives), so its own-hero values are kept by digest object.
const metricsCache = new WeakMap();
function ownMetricsOf(digest, heroId) {
  if (digest === null || typeof digest !== "object") return ownMetrics(digest, heroId);
  let byHero = metricsCache.get(digest);
  if (!byHero) { byHero = new Map(); metricsCache.set(digest, byHero); }
  if (!byHero.has(heroId)) byHero.set(heroId, ownMetrics(digest, heroId));
  return byHero.get(heroId);
}

const mean = values => (values.length === 0 ? null : values.reduce((sum, value) => sum + value, 0) / values.length);

// ---------------------------------------------------------------- UI-042 Heroes

/** Profile › Heroes: one row per hero the owner played, from the ready digests of the chosen scope. */
export function buildProfileHeroes({ rows, digests, patch = null, heroId = null } = {}) {
  const scope = scopeOf(rows, { patch, heroId, singlePatch: true });
  if (scope.state !== "ok") return { ...refusalOf(scope, { heroId }), heroes: [] };
  const { usable, leftOut: early } = usableRows(scope);
  const { counted, read, leftOut } = readDigests(usable, early, digests);
  const base = shared(scope, { heroId, counted: counted.length, read, total: usable.length, leftOut, state: "ready" });
  if (read < usable.length) {
    const why = reason("กำลังอ่านข้อมูลสรุปของแมตช์…", "Reading the digests of the matches…");
    return { ...base, state: "loading", reason: why.text, reasonTh: why.th, reasonEn: why.en, heroes: [] };
  }
  if (counted.length === 0) {
    const why = reason("ไม่มีแมตช์ที่มีข้อมูลสรุปพร้อมในขอบเขตนี้", "No match with a ready digest in this scope");
    return { ...base, state: "no_digest", reason: why.text, reasonTh: why.th, reasonEn: why.en, heroes: [] };
  }
  const byHero = new Map();
  for (const item of counted) byHero.set(item.row.ownHero, [...(byHero.get(item.row.ownHero) ?? []), item]);
  const heroes = [...byHero.entries()].map(([id, items]) => {
    const wins = items.filter(item => item.row.result === "win").length;
    const losses = items.filter(item => item.row.result === "loss").length;
    const knownResults = wins + losses;
    const metrics = Object.fromEntries(HEROES_METRICS.map(def => {
      const known = items.map(item => item.metrics[def.key]?.value).filter(finite);
      return [def.id, { mean: mean(known), n: known.length, unknown: items.length - known.length }];
    }));
    return {
      heroId: id, matches: items.length, wins, losses, unknownResult: items.length - knownResults, knownResults,
      winRate: knownResults === 0 ? null : wins / knownResults, metrics, matchIds: items.map(item => item.row).sort(newestFirst).map(row => row.matchId),
    };
  }).sort((a, b) => b.matches - a.matches || (a.heroId < b.heroId ? -1 : 1));
  return { ...base, heroes };
}

// ---------------------------------------------------------------- UI-043 Records

/** Profile › Records: the best and the worst of each value across the owner's ready matches in the scope. */
export function buildProfileRecords({ rows, digests, patch = null, heroId = null } = {}) {
  const scope = scopeOf(rows, { patch, heroId, singlePatch: true });
  if (scope.state !== "ok") return { ...refusalOf(scope, { heroId }), records: [] };
  const { usable, leftOut: early } = usableRows(scope);
  const { counted, read, leftOut } = readDigests(usable, early, digests);
  const base = shared(scope, { heroId, counted: counted.length, read, total: usable.length, leftOut, state: "ready" });
  if (read < usable.length) {
    const why = reason("กำลังอ่านข้อมูลสรุปของแมตช์…", "Reading the digests of the matches…");
    return { ...base, state: "loading", reason: why.text, reasonTh: why.th, reasonEn: why.en, records: [] };
  }
  if (counted.length === 0) {
    const why = reason("ไม่มีแมตช์ที่มีข้อมูลสรุปพร้อมในขอบเขตนี้ จึงไม่แสดงสถิติ", "No match with a ready digest in this scope, so no record is shown");
    return { ...base, state: "no_digest", reason: why.text, reasonTh: why.th, reasonEn: why.en, records: [] };
  }
  const records = RECORD_METRICS.map(def => {
    const known = counted.map(item => ({ row: item.row, value: item.metrics[def.key]?.value })).filter(item => finite(item.value));
    const pick = lowest => {
      if (known.length === 0) return null;
      const target = known.reduce((best, item) => (lowest ? Math.min(best, item.value) : Math.max(best, item.value)), known[0].value);
      const tied = known.filter(item => item.value === target).sort((a, b) => newestFirst(a.row, b.row));
      const shown = tied[0].row;
      return { value: target, matchId: shown.matchId, heroId: shown.ownHero, dateMs: finite(shown.dateMs) ? shown.dateMs : null, tied: tied.length };
    };
    const bestIsLowest = def.direction === "lower";
    return { id: def.id, th: def.th, en: def.en, direction: def.direction, compared: known.length, unknown: counted.length - known.length, best: pick(bestIsLowest), worst: pick(!bestIsLowest) };
  });
  return { ...base, records };
}

// ---------------------------------------------------------------- UI-044 Activity

const DAY_MS = 86400000;
const WEEKS_SHOWN = 53;
const localOffset = ms => -new Date(ms).getTimezoneOffset();
const dayKey = (ms, offsetMinutes) => new Date(ms + offsetMinutes(ms) * 60000).toISOString().slice(0, 10);
const dayNumber = key => Math.floor(Date.parse(`${key}T00:00:00Z`) / DAY_MS);
const keyOfNumber = number => new Date(number * DAY_MS).toISOString().slice(0, 10);
/** Monday = 0. 1970-01-01 (day 0) was a Thursday. */
const weekdayOf = number => (((number + 3) % 7) + 7) % 7;

/** Profile › Activity: a calendar heat grid of matches per day in the PC's zone. A match without a date is counted apart. */
export function buildProfileActivity({ rows, patch = null, heroId = null, offsetMinutes = localOffset } = {}) {
  const scope = scopeOf(rows, { patch, heroId });
  const offset = typeof offsetMinutes === "number" ? () => offsetMinutes : offsetMinutes;
  const chip = chipOf({ count: scope.rows.length, filteredOut: scope.filteredOut, patch: scope.patch, heroId });
  const dated = scope.rows.filter(row => finite(row.dateMs));
  const leftOutNoDate = scope.rows.length - dated.length;
  const empty = { state: "empty", chip, scope: { filteredOut: scope.filteredOut, total: scope.total }, patch: scope.patch, patches: scope.patches, total: 0, daysPlayed: 0, leftOutNoDate, outsideRange: 0, maxCount: 0, range: null, cells: [], weeks: [], day: () => null, matchesByDay: new Map() };
  if (dated.length === 0) return empty;
  const matchesByDay = new Map();
  for (const row of [...dated].sort(newestFirst)) {
    const key = dayKey(row.dateMs, offset);
    matchesByDay.set(key, [...(matchesByDay.get(key) ?? []), row.matchId]);
  }
  const keys = [...matchesByDay.keys()].sort();
  const newest = dayNumber(keys[keys.length - 1]);
  const newestWeekStart = newest - weekdayOf(newest);
  const firstWeekStart = Math.max(dayNumber(keys[0]) - weekdayOf(dayNumber(keys[0])), newestWeekStart - (WEEKS_SHOWN - 1) * 7);
  const from = Math.max(dayNumber(keys[0]), firstWeekStart);
  const inRange = key => dayNumber(key) >= from;
  const outsideRange = keys.filter(key => !inRange(key)).reduce((sum, key) => sum + matchesByDay.get(key).length, 0);
  const maxCount = Math.max(...keys.filter(inRange).map(key => matchesByDay.get(key).length));
  const levelOf = count => (count === 0 ? 0 : Math.min(4, Math.ceil((count / maxCount) * 4)));
  const cells = [];
  const weeks = [];
  for (let start = firstWeekStart; start <= newestWeekStart; start += 7) {
    const week = [];
    for (let slot = 0; slot < 7; slot += 1) {
      const number = start + slot;
      if (number < from || number > newest) { week.push(null); continue; }
      const key = keyOfNumber(number);
      const matchIds = matchesByDay.get(key) ?? [];
      const cell = { day: key, count: matchIds.length, level: levelOf(matchIds.length), matchIds };
      cells.push(cell);
      week.push(cell);
    }
    weeks.push(week);
  }
  return {
    state: "ready", chip, scope: { filteredOut: scope.filteredOut, total: scope.total }, patch: scope.patch, patches: scope.patches,
    total: dated.length, daysPlayed: keys.length, leftOutNoDate, outsideRange, maxCount, range: { from: keyOfNumber(from), to: keys[keys.length - 1] },
    cells, weeks, matchesByDay, day: key => cells.find(cell => cell.day === key) ?? null,
  };
}

/** The match ids of one day, newest first (the day list opened by choosing a cell). */
export function activityDayMatches(model, day) {
  return model?.matchesByDay?.get(day) ?? [];
}

/** The shared scope, digest and calendar helpers, for the Overview, Trends and Breakdown model (profileSummaryModel.mjs). Not a public API of the views. */
export const profileInternals = Object.freeze({
  WHY, reason, leftOutItem, dedupe, newestFirst, chipOf, scopeOf, refusalOf, usableRows, readDigests, shared, mean, localOffset, dayKey, dayNumber, weekdayOf,
});
