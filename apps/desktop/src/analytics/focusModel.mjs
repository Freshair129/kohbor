// Pure models of the Focus tab of the Analytics match page (UI-040): one hero, from the local replay bundle and digest only.
// Nothing here estimates, interpolates, infers or fills a default. A value the replay does not carry is
// { value: null, reason } and renders as "—". A real zero is printed only when the replay itself says zero.
// No score, grade, rank or win probability, no data about other players, no network.
import { buildPurchaseTimeline, displayName, gameClock } from "./buildsLanesModel.mjs";

export const UNKNOWN_MARK = "—";

/** Phase boundaries of UI-029 (DEC-ANALYTICS-V2 decision 7): 10:00 and 25:00. `from` null = from the first sample; `to` null = to the match end. */
export const FOCUS_PHASES = Object.freeze([
  { id: "start", th: "ก่อนเริ่ม", en: "Start", from: null, to: 0 },
  { id: "laning", th: "Laning", en: "Laning", from: 0, to: 600 },
  { id: "mid", th: "กลางเกม", en: "Mid", from: 600, to: 1500 },
  { id: "late", th: "ท้ายเกม", en: "Late", from: 1500, to: null },
]);

/** The per-minute series values of the recap. `key` is the digest `series_per_min` field. */
export const RECAP_METRICS = Object.freeze([
  { id: "level", key: "lvl", th: "เลเวล", en: "Level" },
  { id: "netWorth", key: "nw", th: "Net worth", en: "Net worth" },
  { id: "lastHits", key: "lh", th: "Last hits", en: "Last hits" },
  { id: "denies", key: "dn", th: "Denies", en: "Denies" },
  { id: "kills", key: "k", th: "Kills (K)", en: "Kills (K)" },
  { id: "deaths", key: "d", th: "Deaths (D)", en: "Deaths (D)" },
]);

export const NEEDS_PICK = Object.freeze({
  th: "ไม่ทราบฮีโร่ของฉันในแมตช์นี้ — เลือกฮีโร่หนึ่งตัวที่แถบด้านบนเพื่อดูโฟกัส",
  en: "Own hero unknown for this match — pick one hero in the bar above to focus on",
});
export const OLD_DIGEST_REASON = "ข้อมูลสรุปแมตช์รุ่นเก่าไม่มีค่ารายนาทีนี้ / this digest was written before the per-minute series extension";
export const SERIES_MISSING_REASON = "ไม่มีค่ารายนาทีของฮีโร่นี้ในข้อมูลสรุปแมตช์ / no per-minute series for this hero in the digest";
export const NO_DIGEST_REASON = "ยังไม่มีสรุปแมตช์ของรีเพลย์นี้ / no digest for this replay yet";
export const DEATHS_MISSING_REASON = "ไม่มีรายการตายในรีเพลย์นี้ / the replay carries no death list";
export const GOLD_LOST_REASON = "ไม่มีค่าทองที่เสียในรีเพลย์รุ่นนี้ (ต้อง schema 3.3 ขึ้นไป) / gold lost is not recorded (needs schema 3.3 or newer)";
export const HITS_MISSING_REASON = "ไม่มีแถวดาเมจของการตายนี้ / no damage rows were recorded for this death";

const finite = value => typeof value === "number" && Number.isFinite(value);
const known = value => ({ value, reason: null });
const unknown = reason => ({ value: null, reason });
const idOf = value => (typeof value === "string" && value.length > 0 ? value : null);

/** Roster from the digest, else from the bundle heroes (team 2 = radiant, 3 = dire), as the Maps tab does. */
export function focusRoster(match, digest) {
  const fromDigest = (Array.isArray(digest?.heroes) ? digest.heroes : []).flatMap(hero => {
    const id = idOf(hero?.id);
    return id ? [{ id, hero: typeof hero.hero === "string" ? hero.hero : id.replace("npc_dota_hero_", ""), side: hero.side === "dire" ? "dire" : hero.side === "radiant" ? "radiant" : null }] : [];
  });
  if (fromDigest.length > 0) return fromDigest;
  return (Array.isArray(match?.heroes) ? match.heroes : []).flatMap(hero => {
    const id = idOf(hero?.id);
    if (!id || (hero.team !== 2 && hero.team !== 3)) return [];
    return [{ id, hero: displayName(match, id), side: hero.team === 2 ? "radiant" : "dire" }];
  });
}

/**
 * Which hero the tab shows: the single hero selected in the chips; with none or several selected the player's own hero;
 * when the own hero is unknown and no single hero is selected, nothing — the tab asks for a pick.
 */
export function resolveFocusHero({ selectedHeroIds, ownHeroId, roster }) {
  const ids = new Set(roster.map(hero => hero.id));
  const selected = (Array.isArray(selectedHeroIds) ? selectedHeroIds : []).filter(id => ids.has(id));
  if (selected.length === 1) return { state: "ok", heroId: selected[0], how: "selected", own: selected[0] === ownHeroId };
  if (idOf(ownHeroId) && ids.has(ownHeroId)) return { state: "ok", heroId: ownHeroId, how: "own", own: true };
  return { state: "needs_pick", heroId: null, how: null, own: false, reason: NEEDS_PICK };
}

function seriesRow(rows, minute) {
  return rows.find(row => row?.minute === minute) ?? null;
}

function seriesValue(row, key) {
  if (!row) return unknown(SERIES_MISSING_REASON);
  const value = row[key];
  if (finite(value) && value >= 0) return known(value);
  const reason = row[`${key}_reason`];
  if (typeof reason === "string" && reason.length > 0) return unknown(reason);
  return unknown(key in row ? "ค่านี้ไม่มีในข้อมูลสรุปแมตช์ / the digest has no value here" : OLD_DIGEST_REASON);
}

/**
 * Recap by phase for one hero. Each phase is read at the whole minute at or before its end (never between samples).
 * A phase the match did not reach is absent. The last phase and a phase cut short by the match end are read at the last
 * whole minute of the series and flagged `partial` with the second actually read.
 */
export function buildFocusRecap({ match, digest, heroId, durationSeconds }) {
  if (!digest) return { state: "unknown", reason: NO_DIGEST_REASON, phases: [] };
  const hero = (Array.isArray(digest.heroes) ? digest.heroes : []).find(item => item?.id === heroId);
  const rows = Array.isArray(hero?.series_per_min) ? hero.series_per_min : null;
  if (rows === null) {
    return { state: "unknown", reason: typeof hero?.series_per_min_reason === "string" ? hero.series_per_min_reason : SERIES_MISSING_REASON, phases: [] };
  }
  const minutes = rows.map(row => row?.minute).filter(Number.isInteger);
  if (minutes.length === 0) return { state: "unknown", reason: SERIES_MISSING_REASON, phases: [] };
  const lastMinute = Math.max(...minutes);
  const end = finite(durationSeconds) && durationSeconds > 0 ? Math.min(durationSeconds, lastMinute * 60 + 59) : lastMinute * 60;
  const t0 = finite(match?.t0) ? match.t0 : 0;
  const timeline = buildPurchaseTimeline(match, digest, [heroId], durationSeconds);
  const buys = timeline.state === "available" ? (timeline.heroes?.[0] ?? null) : null;

  const phases = [];
  for (const def of FOCUS_PHASES) {
    // Start is the span before the horn: it exists only when the replay begins before 0:00.
    const reached = def.id === "start" ? t0 < 0 : (def.from ?? 0) < end;
    if (!reached) continue;
    const cut = def.to === null || def.to > end;
    const readAt = Math.min(def.to ?? end, end);
    const minute = Math.max(0, Math.min(lastMinute, Math.floor(readAt / 60)));
    const row = seriesRow(rows, minute);
    const metrics = {};
    for (const metric of RECAP_METRICS) metrics[metric.id] = seriesValue(row, metric.key);
    let items;
    if (!buys || !buys.known) items = { known: false, reason: buys?.reason ?? timeline.reason ?? "ไม่มีแถวการซื้อในรีเพลย์นี้ / no purchase rows in this replay", rows: [] };
    else {
      const from = def.from;
      const to = def.to;
      items = {
        known: true, reason: null,
        rows: buys.events.filter(event => (from === null ? true : event.time >= from) && (to === null ? true : event.time < to)),
      };
      if (def.id === "start") items.rows = buys.events.filter(event => event.time < 0);
    }
    phases.push({ id: def.id, th: def.th, en: def.en, from: def.from, to: def.to, readMinute: minute, readAtSeconds: minute * 60, partial: cut && def.id !== "late", metrics, items });
  }
  return { state: "available", reason: null, phases };
}

const pick = (locale, th, en) => (locale === "th" ? th : en);

/** Table view of the recap: one row per phase, one column per value, plus the items bought in the phase. */
export function recapTable(model, locale = "en") {
  if (model.state !== "available") return { columns: [], rows: [] };
  const columns = [pick(locale, "ช่วง", "Phase"), ...RECAP_METRICS.map(metric => pick(locale, metric.th, metric.en)), pick(locale, "ไอเทมที่ซื้อ", "Items bought")];
  const rows = model.phases.map(phase => [
    pick(locale, phase.th, phase.en),
    ...RECAP_METRICS.map(metric => (phase.metrics[metric.id].value === null ? UNKNOWN_MARK : String(Math.round(phase.metrics[metric.id].value)))),
    phase.items.known ? phase.items.rows.map(row => row.name).join("; ") || "" : UNKNOWN_MARK,
  ]);
  return { columns, rows };
}

function clean(rows, width, build) {
  let skipped = 0;
  const out = [];
  for (const row of Array.isArray(rows) ? rows : []) {
    const item = Array.isArray(row) && row.length >= width ? build(row) : null;
    if (item) out.push(item); else skipped += 1;
  }
  return { rows: out, skipped };
}

/**
 * The deaths of one hero from the bundle `deaths[]` (victim = this hero), in time order. Damage rows are
 * `[t, source, inflictor, type, amount]`, heal rows `[t, source, inflictor, amount]` as the replay viewer reads them.
 * A malformed row is left out and counted, never repaired. The digest adds `gold_lost` where the bundle row lacks it.
 */
export function buildFocusDeaths({ match, digest, heroId }) {
  const raw = Array.isArray(match?.deaths) ? match.deaths : null;
  if (raw === null) return { state: "unknown", reason: DEATHS_MISSING_REASON, deaths: [] };
  const digestDeaths = Array.isArray(digest?.deaths) ? digest.deaths : [];
  const heroName = id => (id ? ((Array.isArray(digest?.heroes) ? digest.heroes : []).find(hero => hero?.id === id)?.hero ?? null) : null);
  const deaths = [];
  raw.forEach((row, index) => {
    if (!row || row.hero !== heroId || !finite(row.t)) return;
    const fromDigest = digestDeaths.find(item => item?.event_ref === `deaths/${index}`) ?? null;
    const killerId = idOf(row.killer);
    const hits = clean(row.hits, 5, item => (finite(item[0]) && finite(item[4]) ? { time: item[0], source: idOf(item[1]), inflictor: idOf(item[2]), type: item[3] ?? null, amount: item[4] } : null));
    const heals = clean(row.heals, 4, item => (finite(item[0]) && finite(item[3]) ? { time: item[0], source: idOf(item[1]), inflictor: idOf(item[2]), amount: item[3] } : null));
    let goldLost;
    if (Number.isInteger(row.gold_lost) && row.gold_lost >= 0) goldLost = known(row.gold_lost);
    else if (Number.isInteger(fromDigest?.gold_lost) && fromDigest.gold_lost >= 0) goldLost = known(fromDigest.gold_lost);
    else goldLost = unknown(typeof row.gold_lost_reason === "string" ? row.gold_lost_reason : typeof fromDigest?.gold_lost_reason === "string" ? fromDigest.gold_lost_reason : GOLD_LOST_REASON);
    deaths.push({
      index,
      time: row.t,
      killer: { id: killerId, name: killerId ? (heroName(killerId) ?? killerId.replace(/^npc_dota_(hero_)?/, "")) : null, isHero: killerId ? heroName(killerId) !== null : false },
      goldLost,
      hits: hits.rows,
      heals: heals.rows,
      skippedRows: hits.skipped + heals.skipped,
      damageTotal: hits.rows.length > 0 ? known(hits.rows.reduce((sum, hit) => sum + hit.amount, 0)) : unknown(HITS_MISSING_REASON),
    });
  });
  deaths.sort((a, b) => a.time - b.time);
  return { state: deaths.length === 0 ? "none" : "available", reason: null, deaths };
}

/** Table view of the deaths: one row per death. */
export function deathsTable(model, locale = "en") {
  if (model.state !== "available") return { columns: [], rows: [] };
  return {
    columns: [pick(locale, "เวลา", "Time"), pick(locale, "ผู้ฆ่า", "Killer"), pick(locale, "ดาเมจที่ได้รับ (แถวที่บันทึก)", "Damage taken (recorded rows)"), pick(locale, "แถวฮีล", "Heal rows"), pick(locale, "ทองที่เสีย", "Gold lost")],
    rows: model.deaths.map(death => [
      gameClock(death.time),
      death.killer.name ?? UNKNOWN_MARK,
      death.damageTotal.value === null ? UNKNOWN_MARK : String(Math.round(death.damageTotal.value)),
      String(death.heals.length),
      death.goldLost.value === null ? UNKNOWN_MARK : String(death.goldLost.value),
    ]),
  };
}
