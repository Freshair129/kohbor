// Pure models of the Profile views Overview, Trends and Breakdown (UI-046 to UI-048).
// Local only: they read the library rows and the replay digests the host already serves. They show no score, grade, rank or
// win probability, carry no data about other players, set no minimum number of matches, and never turn an unknown value into zero.
// The scope, digest and left-out rules are the ones of the other Profile views (profileViewsModel.mjs); this file adds only what is new.
import { PERF_METRICS } from "./performanceModel.mjs";
import { profileDigestCandidates, profileInternals as I } from "./profileViewsModel.mjs";

const finite = value => typeof value === "number" && Number.isFinite(value);
const text = value => typeof value === "string" && value.length > 0;
const reason = I.reason;

/** Owner O-1 (2026-12-20): the recent form is the ten newest matches in the scope. */
export const RECENT_FORM_COUNT = 10;
/** Owner O-2: the favourite heroes are the three with most matches. */
export const FAVOURITE_HERO_COUNT = 3;
/** Owner O-3: the moving average is the mean of the last five matches, drawn from the fifth match on. */
export const MOVING_AVERAGE_WINDOW = 5;
/** Owner O-5: the duration rows are under 30 minutes, 30 to under 45, 45 or more. */
export const DURATION_EDGES_S = Object.freeze([30 * 60, 45 * 60]);
/** Owner O-6: the Trends values are the six values of the Heroes and Records views. */
export const TRENDS_METRICS = PERF_METRICS;

const WHY_SUMMARY = Object.freeze({
  noDate: I.WHY.noDate,
  noHero: I.WHY.noHero,
  noAverage: reason(`ค่าเฉลี่ยเคลื่อนที่ต้องมีอย่างน้อย ${MOVING_AVERAGE_WINDOW} แมตช์ จึงยังไม่วาด`, `The moving average needs at least ${MOVING_AVERAGE_WINDOW} matches, so it is not drawn yet`),
  noSide: reason("ไม่ทราบฝั่งของฉัน (ไม่มีฮีโร่ของฉันในข้อมูลสรุปแมตช์)", "own side unknown (own hero not in the digest)"),
  noMode: reason("ข้อมูลสรุปแมตช์ไม่บันทึกโหมดเกม", "the digest does not record the game mode"),
  noDuration: I.WHY.noDuration,
  noRoleLane: reason("ไฟล์รีเพลย์ไม่มีบทบาทและเลนของผู้เล่น จึงไม่คำนวณ", "the replay file does not carry role and lane, so nothing is computed"),
});

/** Wins, losses, unknown results and the win rate over known results only, for a list of rows. */
export function tally(items) {
  const wins = items.filter(row => row.result === "win").length;
  const losses = items.filter(row => row.result === "loss").length;
  const knownResults = wins + losses;
  return { matches: items.length, wins, losses, unknownResult: items.length - knownResults, knownResults, winRate: knownResults === 0 ? null : wins / knownResults };
}

const patchesOf = rows => [...new Set(rows.map(row => row.patch).filter(text))].sort();
const scopeBase = (scope, chip, heroId) => ({
  chip, scope: { filteredOut: scope.filteredOut, total: scope.total }, patch: scope.patch, patches: scope.patches,
  patchesInside: patchesOf(scope.rows), unknownPatch: scope.rows.filter(row => !text(row.patch)).length, heroId: heroId ?? null,
});

// ---------------------------------------------------------------- UI-046 Overview

/** Profile › Overview: totals, the favourite heroes and the recent form of the scope. It reads library rows only, so it needs no digest. */
export function buildProfileOverview({ rows, patch = null, heroId = null } = {}) {
  const scope = I.scopeOf(rows, { patch, heroId });
  const chip = I.chipOf({ count: scope.rows.length, filteredOut: scope.filteredOut, patch: scope.patch, heroId });
  const base = scopeBase(scope, chip, heroId);
  const inScope = scope.rows;

  const withHero = inScope.filter(row => text(row.ownHero));
  const byHero = new Map();
  for (const row of withHero) byHero.set(row.ownHero, [...(byHero.get(row.ownHero) ?? []), row]);
  const heroes = [...byHero.entries()].map(([id, items]) => {
    const dated = items.filter(row => finite(row.dateMs));
    const newest = [...items].sort(I.newestFirst)[0];
    return { heroId: id, ...tally(items), newestMs: dated.length === 0 ? null : Math.max(...dated.map(row => row.dateMs)), newestMatchId: newest.matchId, matchIds: [...items].sort(I.newestFirst).map(row => row.matchId) };
  }).sort((a, b) => b.matches - a.matches || (b.newestMs ?? -Infinity) - (a.newestMs ?? -Infinity) || (a.heroId < b.heroId ? -1 : a.heroId > b.heroId ? 1 : 0));

  const dated = inScope.filter(row => finite(row.dateMs)).sort(I.newestFirst);
  const shown = dated.slice(0, RECENT_FORM_COUNT);
  const formTally = tally(shown);
  const blocks = {
    totals: tally(inScope),
    favourites: { heroes: heroes.slice(0, FAVOURITE_HERO_COUNT), heroesTotal: heroes.length, leftOutNoHero: inScope.length - withHero.length, reason: inScope.length - withHero.length > 0 ? WHY_SUMMARY.noHero.text : null },
    form: {
      items: shown.map(row => ({ matchId: row.matchId, dateMs: row.dateMs, ownHero: text(row.ownHero) ? row.ownHero : null, result: row.result === "win" || row.result === "loss" ? row.result : null })),
      shown: shown.length, wins: formTally.wins, losses: formTally.losses, knownResults: formTally.knownResults, unknownResult: formTally.unknownResult,
      leftOutNoDate: inScope.length - dated.length, reason: inScope.length - dated.length > 0 ? WHY_SUMMARY.noDate.text : null, requested: RECENT_FORM_COUNT,
    },
  };
  return { ...base, state: inScope.length === 0 ? "empty" : "ready", ...blocks };
}

// ---------------------------------------------------------------- UI-047 Trends

/** The ids whose digests Trends must read: the same rule as Heroes and Records (ready, own hero known, one patch). */
export function trendsDigestCandidates(input) {
  return profileDigestCandidates(input);
}

/**
 * Profile › Trends: the six values over the matches of one patch in date order. Every match is a point; the moving average is the mean of the
 * last five drawn points, from the fifth point on. A match without a date or without the value is left out and counted, never drawn as zero.
 */
export function buildProfileTrends({ rows, digests, patch = null, heroId = null } = {}) {
  const scope = I.scopeOf(rows, { patch, heroId, singlePatch: true });
  if (scope.state !== "ok") return { ...I.refusalOf(scope, { heroId }), series: {} };
  const { usable, leftOut: early } = I.usableRows(scope);
  const { counted, read, leftOut } = I.readDigests(usable, early, digests);
  const base = I.shared(scope, { heroId, counted: counted.length, read, total: usable.length, leftOut, state: "ready" });
  if (read < usable.length) {
    const why = reason("กำลังอ่านข้อมูลสรุปของแมตช์…", "Reading the digests of the matches…");
    return { ...base, state: "loading", reason: why.text, reasonTh: why.th, reasonEn: why.en, series: {} };
  }
  if (counted.length === 0) {
    const why = reason("ไม่มีแมตช์ที่มีข้อมูลสรุปพร้อมในขอบเขตนี้ จึงไม่วาดแนวโน้ม", "No match with a ready digest in this scope, so no trend is drawn");
    return { ...base, state: "no_digest", reason: why.text, reasonTh: why.th, reasonEn: why.en, series: {} };
  }
  const dated = counted.filter(item => finite(item.row.dateMs));
  const allLeftOut = [...leftOut, ...counted.filter(item => !finite(item.row.dateMs)).map(item => ({ matchId: item.row.matchId, reason: WHY_SUMMARY.noDate.text, reasonTh: WHY_SUMMARY.noDate.th, reasonEn: WHY_SUMMARY.noDate.en }))];
  dated.sort((a, b) => a.row.dateMs - b.row.dateMs || (a.row.matchId < b.row.matchId ? -1 : a.row.matchId > b.row.matchId ? 1 : 0));
  const series = Object.fromEntries(TRENDS_METRICS.map(def => {
    const points = [];
    for (const item of dated) {
      const value = item.metrics[def.key]?.value;
      if (!finite(value)) continue;
      points.push({ matchId: item.row.matchId, dateMs: item.row.dateMs, value, heroId: item.row.ownHero, average: null });
    }
    for (let at = MOVING_AVERAGE_WINDOW - 1; at < points.length; at += 1) {
      points[at].average = I.mean(points.slice(at - MOVING_AVERAGE_WINDOW + 1, at + 1).map(point => point.value));
    }
    const lack = points.length < MOVING_AVERAGE_WINDOW;
    return [def.id, {
      id: def.id, th: def.th, en: def.en, points, drawn: points.length, unknown: dated.length - points.length, leftOut: allLeftOut.length + (dated.length - points.length),
      range: points.length === 0 ? null : { from: points[0].dateMs, to: points[points.length - 1].dateMs },
      averageWindow: MOVING_AVERAGE_WINDOW, averageReason: lack ? WHY_SUMMARY.noAverage.text : null, averageReasonTh: lack ? WHY_SUMMARY.noAverage.th : null, averageReasonEn: lack ? WHY_SUMMARY.noAverage.en : null,
    }];
  }));
  return { ...base, counted: dated.length, leftOut: allLeftOut, series };
}

// ---------------------------------------------------------------- UI-048 Breakdown

const SIDES = Object.freeze([
  { key: "radiant", th: "Radiant", en: "Radiant" },
  { key: "dire", th: "Dire", en: "Dire" },
]);
const DURATIONS = Object.freeze([
  { key: "short", th: "น้อยกว่า 30 นาที", en: "under 30 minutes" },
  { key: "mid", th: "30 ถึงน้อยกว่า 45 นาที", en: "30 to under 45 minutes" },
  { key: "long", th: "45 นาทีขึ้นไป", en: "45 minutes or more" },
]);
const WEEKDAYS = Object.freeze([
  { key: "mon", th: "จันทร์", en: "Monday" }, { key: "tue", th: "อังคาร", en: "Tuesday" }, { key: "wed", th: "พุธ", en: "Wednesday" },
  { key: "thu", th: "พฤหัสบดี", en: "Thursday" }, { key: "fri", th: "ศุกร์", en: "Friday" }, { key: "sat", th: "เสาร์", en: "Saturday" }, { key: "sun", th: "อาทิตย์", en: "Sunday" },
]);

/** The ids whose digests the side and mode splits must read: every ready match in the scope (any patch). */
export function breakdownDigestCandidates({ rows, patch = null, heroId = null } = {}) {
  return I.scopeOf(rows, { patch, heroId }).rows.filter(row => row.state === "ready").map(row => row.matchId);
}

const ownSide = (digest, heroId) => {
  if (!digest || typeof digest !== "object" || !text(heroId) || !Array.isArray(digest.heroes)) return null;
  const side = digest.heroes.find(hero => hero?.id === heroId)?.side;
  return side === "radiant" || side === "dire" ? side : null;
};
const modeOf = digest => {
  const mode = digest?.meta?.game_mode;
  return finite(mode) || text(mode) ? mode : null;
};
const durationKey = durationS => (!finite(durationS) || durationS < 0 ? null : durationS < DURATION_EDGES_S[0] ? "short" : durationS < DURATION_EDGES_S[1] ? "mid" : "long");

function splitOf(def, categories, items, unknownWhy) {
  const rowsOf = key => items.filter(item => item.key === key).map(item => item.row);
  const cells = categories.map(category => ({ ...category, ...tally(rowsOf(category.key)), matchIds: rowsOf(category.key).sort(I.newestFirst).map(row => row.matchId) }));
  const unknownRows = items.filter(item => item.key === null).map(item => item.row);
  return {
    ...def, state: "ready", total: items.length, rows: cells,
    unknown: { key: "unknown", th: "ไม่ทราบ", en: "unknown", ...tally(unknownRows), matchIds: unknownRows.sort(I.newestFirst).map(row => row.matchId), reason: unknownWhy.text, reasonTh: unknownWhy.th, reasonEn: unknownWhy.en },
  };
}

/**
 * Profile › Breakdown: results split by side, game mode, duration and weekday. Every split lists all its rows (none is hidden for having few
 * matches) and an unknown row, so the rows of a split sum to the matches in the scope. Side and mode need digests; duration and weekday do not.
 */
export function buildProfileBreakdown({ rows, digests, patch = null, heroId = null, offsetMinutes = I.localOffset } = {}) {
  const scope = I.scopeOf(rows, { patch, heroId });
  const chip = I.chipOf({ count: scope.rows.length, filteredOut: scope.filteredOut, patch: scope.patch, heroId });
  const base = scopeBase(scope, chip, heroId);
  const notAvailable = [
    { id: "role", th: "บทบาท", en: "Role", reason: WHY_SUMMARY.noRoleLane.text, reasonTh: WHY_SUMMARY.noRoleLane.th, reasonEn: WHY_SUMMARY.noRoleLane.en },
    { id: "lane", th: "เลน", en: "Lane", reason: WHY_SUMMARY.noRoleLane.text, reasonTh: WHY_SUMMARY.noRoleLane.th, reasonEn: WHY_SUMMARY.noRoleLane.en },
  ];
  const inScope = scope.rows;
  if (inScope.length === 0) return { ...base, state: "empty", total: 0, splits: [], notAvailable, progress: { read: 0, total: 0 }, leftOut: [] };

  const offset = typeof offsetMinutes === "number" ? () => offsetMinutes : offsetMinutes;
  const weekdayKey = row => {
    if (!finite(row.dateMs)) return null;
    return WEEKDAYS[I.weekdayOf(I.dayNumber(I.dayKey(row.dateMs, offset)))].key;
  };
  const readable = inScope.filter(row => row.state === "ready");
  const pending = readable.filter(row => digests?.[row.matchId] === undefined);
  const progress = { read: readable.length - pending.length, total: readable.length };

  const noDate = reason("ไม่ทราบวันที่", "date unknown");
  const splits = [];
  const sideModeState = pending.length > 0 ? "loading" : "ready";
  const loadingSplit = (id, th, en) => ({ id, th, en, state: "loading", total: inScope.length, rows: [], unknown: null });
  if (sideModeState === "loading") {
    splits.push(loadingSplit("side", "ฝั่ง", "Side"), loadingSplit("mode", "โหมดเกม", "Game mode"));
  } else {
    const sideItems = [];
    const modeItems = [];
    for (const row of inScope) {
      const digest = row.state === "ready" ? digests?.[row.matchId] : null;
      sideItems.push({ row, key: digest ? ownSide(digest, row.ownHero) : null });
      modeItems.push({ row, key: digest ? modeOf(digest) : null });
    }
    splits.push(splitOf({ id: "side", th: "ฝั่ง", en: "Side" }, SIDES, sideItems, reason("ไม่ทราบฝั่ง: รีเพลย์ยังไม่พร้อม อ่านข้อมูลสรุปแมตช์ไม่ได้ หรือไม่ทราบฮีโร่ของฉัน", "side unknown: replay not ready, digest unreadable, or own hero unknown")));
    const modes = [...new Set(modeItems.map(item => item.key).filter(key => key !== null))];
    const count = mode => modeItems.filter(item => item.key === mode).length;
    modes.sort((a, b) => count(b) - count(a) || (String(a) < String(b) ? -1 : 1));
    const modeSplit = splitOf({ id: "mode", th: "โหมดเกม", en: "Game mode" }, modes.map(mode => ({ key: mode, mode, th: `โหมด ${mode}`, en: `Mode ${mode}` })), modeItems, WHY_SUMMARY.noMode);
    splits.push(modeSplit);
  }
  splits.push(splitOf({ id: "duration", th: "ความยาวแมตช์", en: "Duration" }, DURATIONS, inScope.map(row => ({ row, key: durationKey(row.durationS) })), I.WHY.noDuration));
  splits.push(splitOf({ id: "weekday", th: "วันในสัปดาห์ (เวลาท้องถิ่น)", en: "Weekday (local time)" }, WEEKDAYS, inScope.map(row => ({ row, key: weekdayKey(row) })), noDate));
  return { ...base, state: "ready", total: inScope.length, splits, notAvailable, progress, leftOut: [] };
}
