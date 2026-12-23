// Pure model of the Performance tab (UI-037): this match against the player's own older matches of the same hero.
// Local only. It reads the replay digests the host already serves, shows no score, grade, rank or win probability,
// and never turns an unknown value into zero.
import { buildMatchSummaryViewModel } from "./knowledge/matchSummaryModel.mjs";

/** Owner decision of 2026-12-15 (CR-ANALYTICS-PERFORMANCE-TAB): the fewest earlier matches that open a comparison. */
export const N_PERF_MIN = 3;

/** The values the Overview and Scoreboard already show for the own hero at the end of the match. `key` is the summary metric. */
export const PERF_METRICS = Object.freeze([
  { id: "netWorth", key: "nw", th: "Net worth", en: "Net worth" },
  { id: "lastHits", key: "lh", th: "Last hits", en: "Last hits" },
  { id: "kills", key: "k", th: "Kills (K)", en: "Kills (K)" },
  { id: "deaths", key: "d", th: "Deaths (D)", en: "Deaths (D)" },
  { id: "assists", key: "a", th: "Assists (A)", en: "Assists (A)" },
  { id: "heroDamage", key: "heroDamage", th: "ดาเมจใส่ฮีโร่", en: "Hero damage dealt" },
]);

const finite = value => typeof value === "number" && Number.isFinite(value);
const text = value => typeof value === "string" && value.length > 0;
const reason = (th, en) => ({ th, en, text: `${th} / ${en}` });
const dateMs = value => {
  if (!text(value)) return null;
  const ms = Date.parse(value);
  return Number.isFinite(ms) ? ms : null;
};

/** The own hero's row of the end-of-match scoreboard, or null when the digest or the hero is missing. */
export function ownMetrics(digest, heroId) {
  if (!digest || typeof digest !== "object" || !text(heroId)) return null;
  const board = buildMatchSummaryViewModel(digest).scoreboard;
  const row = [...board.radiant.rows, ...board.dire.rows].find(item => item.heroId === heroId);
  return row ? row.metrics : null;
}

function classify(current, entryRow) {
  // Returns "skip" (not this player's earlier match of this hero, so never listed) or a verdict on the row.
  if (!entryRow || entryRow.match_id === current.matchId) return { kind: "skip" };
  if (text(entryRow.own_hero) && entryRow.own_hero !== current.ownHeroId) return { kind: "skip" };
  const own = dateMs(current.dateUtc);
  const theirs = dateMs(entryRow.match_date_utc);
  if (theirs !== null && own !== null && theirs >= own) return { kind: "skip" };
  if (!text(entryRow.own_hero)) return { kind: "left_out", why: reason("ไม่ทราบฮีโร่ของฉันในแมตช์นี้", "own hero unknown in this match") };
  if (theirs === null) return { kind: "left_out", why: reason("ไม่ทราบวันที่ จึงบอกไม่ได้ว่าเก่ากว่า", "date unknown, so it cannot be told to be older") };
  if (entryRow.status?.state !== "ready") return { kind: "left_out", why: reason("รีเพลย์ยังไม่พร้อม (ไม่มีข้อมูลสรุปแมตช์)", "replay not ready (no digest)") };
  if (!text(entryRow.patch)) return { kind: "left_out", why: reason("ไม่ทราบแพตช์", "unknown patch") };
  if (entryRow.patch !== current.patch) return { kind: "left_out", why: reason(`แพตช์ ${entryRow.patch} ไม่ตรงกับ ${current.patch}`, `patch ${entryRow.patch} differs from ${current.patch}`) };
  return { kind: "eligible" };
}

/**
 * The library rows whose digests the host must read: older, ready, same hero and same patch as this match.
 * Nothing else is loaded, so the tab reads no more than it counts.
 */
export function performanceCandidates({ current, library }) {
  if (!current || !text(current.ownHeroId) || !text(current.patch) || dateMs(current.dateUtc) === null) return [];
  return (Array.isArray(library) ? library : []).filter(row => classify(current, row).kind === "eligible");
}

const refusal = (state, why, extra = {}) => ({
  state, required: N_PERF_MIN, counted: 0, found: 0, leftOut: [], patches: [], metrics: [], reason: why.text, reasonTh: why.th, reasonEn: why.en, source: "replay_file", ...extra,
});

function mean(values) {
  return values.length === 0 ? null : values.reduce((sum, value) => sum + value, 0) / values.length;
}
function median(values) {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 === 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/**
 * Compare this match with the owner's own earlier matches of the same hero in the same patch.
 * `digests` maps a match id to its digest; an absent key means "still being read", `null` means "no digest".
 */
export function buildPerformanceView({ current, library, digests }) {
  const base = { heroId: current?.ownHeroId ?? null, patch: current?.patch ?? null };
  if (!current || !text(current.ownHeroId)) return refusal("unknown_hero", reason("ยังไม่ทราบฮีโร่ของฉันในแมตช์นี้ จึงเทียบกับแมตช์ก่อนหน้าไม่ได้", "Own hero is not known for this match, so it cannot be compared with earlier matches"), base);
  if (!text(current.patch)) return refusal("unknown_patch", reason("ไม่ทราบแพตช์ของแมตช์นี้ จึงไม่รู้ว่าเทียบแพตช์ใด", "The patch of this match is unknown, so the patch scope cannot be named"), base);
  if (dateMs(current.dateUtc) === null) return refusal("unknown_date", reason("ไม่ทราบวันที่ของแมตช์นี้ จึงบอกไม่ได้ว่าแมตช์ใดเก่ากว่า", "The date of this match is unknown, so older matches cannot be told apart"), base);

  const leftOut = [];
  const counted = [];
  const patches = new Set([current.patch]);
  let pending = 0;
  for (const row of Array.isArray(library) ? library : []) {
    const verdict = classify(current, row);
    if (verdict.kind === "skip") continue;
    if (text(row.patch)) patches.add(row.patch);
    if (verdict.kind === "left_out") { leftOut.push({ matchId: row.match_id, reason: verdict.why.text, reasonTh: verdict.why.th, reasonEn: verdict.why.en }); continue; }
    const digest = digests?.[row.match_id];
    if (digest === undefined) { pending += 1; continue; }
    const metrics = digest === null ? null : ownMetrics(digest, current.ownHeroId);
    if (!metrics) { const why = reason("อ่านข้อมูลสรุปของแมตช์นี้ไม่ได้", "digest of this match could not be read"); leftOut.push({ matchId: row.match_id, reason: why.text, reasonTh: why.th, reasonEn: why.en }); continue; }
    counted.push({ matchId: row.match_id, metrics });
  }
  const found = counted.length + leftOut.length;
  const shared = { ...base, required: N_PERF_MIN, counted: counted.length, found, leftOut, patches: [...patches], source: "replay_file" };

  if (counted.length + pending < N_PERF_MIN) {
    const why = reason(`แมตช์ก่อนหน้าไม่พอ: พบ ${counted.length} จาก ${N_PERF_MIN} แมตช์ที่ต้องใช้ (ฮีโร่เดียวกัน แพตช์ ${current.patch} เก่ากว่าแมตช์นี้)`, `Not enough earlier matches: ${counted.length} of ${N_PERF_MIN} needed (same hero, patch ${current.patch}, older than this match)`);
    return { ...shared, state: "not_enough", metrics: [], reason: why.text, reasonTh: why.th, reasonEn: why.en };
  }
  if (pending > 0) {
    const why = reason("กำลังอ่านแมตช์ก่อนหน้า…", "Reading earlier matches…");
    return { ...shared, state: "loading", metrics: [], reason: why.text, reasonTh: why.th, reasonEn: why.en };
  }
  if (counted.length < N_PERF_MIN) {
    const why = reason(`แมตช์ก่อนหน้าไม่พอ: พบ ${counted.length} จาก ${N_PERF_MIN} แมตช์ที่ต้องใช้`, `Not enough earlier matches: ${counted.length} of ${N_PERF_MIN} needed`);
    return { ...shared, state: "not_enough", metrics: [], reason: why.text, reasonTh: why.th, reasonEn: why.en };
  }

  const own = ownMetrics(current.digest, current.ownHeroId);
  const metrics = PERF_METRICS.map(def => {
    const now = own?.[def.key];
    const currentValue = finite(now?.value) ? { value: now.value, reason: null } : { value: null, reason: text(now?.reason) ? now.reason : "this value is not in the digest of this match" };
    const known = counted.map(item => item.metrics[def.key]?.value).filter(finite);
    // The minimum applies to each metric: fewer than N_PERF_MIN known values show no statistic for that metric.
    const enough = known.length >= N_PERF_MIN;
    return { id: def.id, th: def.th, en: def.en, current: currentValue, mean: enough ? mean(known) : null, median: enough ? median(known) : null, n: known.length, unknown: counted.length - known.length, enough };
  });
  return { ...shared, state: "ready", metrics, reason: null, reasonTh: null, reasonEn: null };
}
