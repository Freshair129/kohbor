// Pure model for the Analytics section frame and the ten-tab match page (UI-028 to UI-033).
// Reads only the local digest the host already serves; nothing here estimates, extrapolates or invents a value.
import { buildHeroSeriesViewModel, buildKillMatrixViewModel, buildMatchSummaryViewModel } from "./knowledge/matchSummaryModel.mjs";

export const UNKNOWN_MARK = "—";
export const NOT_OPEN_TH = "ยังไม่เปิด";
export const NOT_OPEN_EN = "not open yet";
export const NOT_IN_REPLAY_TH = "ไม่มีในรีเพลย์รุ่นนี้";
export const NOT_IN_REPLAY_EN = "not in this replay version";

/** UI-028: section bar order. Profile opens its Matches, Heroes, Maps, Records and Activity views in this phase (UI-041 to UI-044, UI-035). */
export const ANALYTICS_SECTIONS = Object.freeze([
  { id: "home", th: "หน้าแรก", en: "Home", built: false },
  { id: "matches", th: "แมตช์", en: "Matches", built: true },
  { id: "profile", th: "โปรไฟล์", en: "Profile", built: true },
  { id: "heroes", th: "ฮีโร่", en: "Heroes", built: false },
  { id: "visual-lab", th: "Visual Lab", en: "Visual Lab", built: false },
]);

export const PROFILE_VIEWS = Object.freeze([
  { id: "overview", th: "ภาพรวม", en: "Overview", built: true },
  { id: "matches", th: "แมตช์", en: "Matches", built: true },
  { id: "heroes", th: "ฮีโร่", en: "Heroes", built: true },
  { id: "maps", th: "แผนที่", en: "Maps", built: true },
  { id: "trends", th: "แนวโน้ม", en: "Trends", built: true },
  { id: "records", th: "สถิติสูงสุด", en: "Records", built: true },
  { id: "activity", th: "กิจกรรม", en: "Activity", built: true },
  { id: "breakdown", th: "แยกรายละเอียด", en: "Breakdown", built: true },
]);

/** UI-029: the ten tabs in STRATZ order. `digit` is the key that picks the tab (0 is the tenth). */
export const MATCH_TABS = Object.freeze([
  { id: "overview", th: "ภาพรวม", en: "Overview", built: true, digit: "1" },
  { id: "scoreboard", th: "ตารางคะแนน", en: "Scoreboard", built: true, digit: "2" },
  { id: "builds", th: "บิลด์", en: "Builds", built: true, digit: "3" },
  { id: "lanes", th: "เลน", en: "Lanes", built: true, digit: "4" },
  { id: "log", th: "บันทึก", en: "Log", built: true, digit: "5" },
  { id: "graphs", th: "กราฟ", en: "Graphs", built: true, digit: "6" },
  { id: "maps", th: "แผนที่", en: "Maps", built: true, digit: "7" },
  { id: "focus", th: "โฟกัส", en: "Focus", built: true, digit: "8" },
  { id: "performance", th: "ประสิทธิภาพ", en: "Performance", built: true, digit: "9" },
  { id: "playback", th: "เล่นย้อนหลัง", en: "Playback", built: true, digit: "0" },
]);

export const DEFAULT_MATCH_TAB = "overview";
export const PERSPECTIVES = Object.freeze(["me", "my_team", "enemy", "all"]);

export function tabById(id) {
  return MATCH_TABS.find(tab => tab.id === id) ?? null;
}

export function isTabOpen(id) {
  return tabById(id)?.built === true;
}

/** True when the key event came from a text field, a select, a contenteditable or the assistant composer. */
export function isTextTarget(target) {
  if (!target || typeof target !== "object") return false;
  const tag = typeof target.tagName === "string" ? target.tagName.toUpperCase() : "";
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag === "INPUT") {
    const type = String(target.type ?? "text").toLowerCase();
    return !["checkbox", "radio", "button", "range", "submit", "reset"].includes(type);
  }
  return target.isContentEditable === true;
}

/**
 * Keyboard map of the match page (UI-029). Digits 1-9 and 0 pick a tab only when the focus is not in a text field;
 * Alt+Left / Alt+Right move to the previous or next match. `[` `]`, the seek steps and F N I Esc stay with the viewer.
 */
export function matchPageKeyAction(event) {
  if (!event || typeof event.key !== "string") return null;
  if (event.altKey && !event.ctrlKey && !event.metaKey) {
    if (event.key === "ArrowLeft") return { type: "match", direction: -1 };
    if (event.key === "ArrowRight") return { type: "match", direction: 1 };
    return null;
  }
  if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return null;
  if (isTextTarget(event.target)) return null;
  const tab = MATCH_TABS.find(item => item.digit === event.key);
  if (!tab) return null;
  return tab.built ? { type: "tab", id: tab.id } : { type: "disabled-tab", id: tab.id };
}

/** Phase presets on the 10:00 and 25:00 boundaries of DEC-ANALYTICS-V2 decision 7. `end` is the match end or null. */
export function phasePresets(durationSeconds) {
  const end = Number.isFinite(durationSeconds) && durationSeconds > 0 ? durationSeconds : null;
  const clip = (from, to) => {
    if (end !== null && from >= end) return null;
    return { from, to: to === null ? end : (end === null ? to : Math.min(to, end)) };
  };
  return [
    { id: "laning", th: "Laning", en: "Laning", range: clip(0, 600) },
    { id: "mid", th: "กลางเกม", en: "Mid", range: clip(600, 1500) },
    { id: "late", th: "ท้ายเกม", en: "Late", range: clip(1500, null) },
  ];
}

/** Match-to-match navigation over the list in display order. Null when there is no neighbour (no wrap-around). */
export function neighbourMatchId(rowIds, currentId, direction) {
  if (!Array.isArray(rowIds) || rowIds.length === 0) return null;
  const index = rowIds.indexOf(currentId);
  if (index < 0) return rowIds[0] ?? null;
  const next = index + direction;
  return next >= 0 && next < rowIds.length ? rowIds[next] : null;
}

/** Heroes visible under one perspective (Me, My team, Enemy, All). Unknown own hero leaves Me and My team empty. */
export function heroesForPerspective(heroes, perspective, ownHeroId) {
  const list = Array.isArray(heroes) ? heroes : [];
  if (perspective === "all") return list.map(hero => hero.id);
  const own = list.find(hero => hero.id === ownHeroId);
  if (!own) return [];
  if (perspective === "me") return [own.id];
  if (perspective === "my_team") return list.filter(hero => hero.side === own.side).map(hero => hero.id);
  if (perspective === "enemy") return list.filter(hero => hero.side !== own.side).map(hero => hero.id);
  return [];
}

const finite = value => typeof value === "number" && Number.isFinite(value);

/**
 * Net-worth and experience lead of Radiant over Dire per minute. A minute is shown only when all ten heroes carry the value.
 * Reads the per-hero minute series, never the team-level aggregate, so the "all ten" rule can be checked.
 */
export function buildLeadSeries(digest) {
  const series = buildHeroSeriesViewModel(digest);
  const heroes = series.heroes;
  const sides = ["radiant", "dire"];
  const complete = heroes.length === 10 && sides.every(side => heroes.filter(hero => hero.side === side).length === 5);
  if (!complete) {
    return { state: "unknown", reason: "ต้องมีฮีโร่ครบ 10 คนในข้อมูลสรุปแมตช์ / needs all ten heroes in the digest", nw: [], xp: [] };
  }
  const minutes = new Set();
  for (const hero of heroes) for (const point of hero.points) minutes.add(point.minute);
  const build = key => [...minutes].sort((a, b) => a - b).map(minute => {
    let radiant = 0;
    let dire = 0;
    for (const hero of heroes) {
      const point = hero.points.find(item => item.minute === minute);
      const value = point?.[key]?.value;
      if (!finite(value)) return { minute, lead: null };
      if (hero.side === "radiant") radiant += value; else dire += value;
    }
    return { minute, lead: radiant - dire };
  });
  const nw = build("nw");
  const xp = build("xp");
  const any = nw.some(row => row.lead !== null) || xp.some(row => row.lead !== null);
  return {
    state: any ? "available" : "unknown",
    reason: any ? null : "ไม่มีค่าครบทั้ง 10 ฮีโร่ในนาทีใดเลย / no minute has all ten heroes",
    nw,
    xp,
  };
}

const EVENT_KINDS = ["kill", "building", "roshan", "tormentor", "rune"];
export const LOG_EVENT_KINDS = Object.freeze(EVENT_KINDS);

function timeOf(row) {
  for (const key of ["time_s", "t", "destroyed_at_s", "start_s"]) if (finite(row?.[key]) && row[key] >= 0) return row[key];
  return null;
}

/**
 * Chronological event log from the digest: hero kills, buildings, Roshan, Tormentor and runes.
 * A row without a time is kept out of the order and counted; it never gets an invented time.
 */
export function buildEventLog(digest) {
  const events = [];
  let withoutTime = 0;
  const push = (kind, row, extra) => {
    const time = timeOf(row);
    if (time === null) { withoutTime += 1; return; }
    events.push({ kind, time, ...extra });
  };
  const deaths = Array.isArray(digest?.deaths) ? digest.deaths : null;
  for (const death of deaths ?? []) {
    const victim = typeof death?.victim === "string" ? death.victim : typeof death?.hero === "string" ? death.hero : null;
    const killer = typeof death?.killer === "string" && death.killer.length > 0 ? death.killer : null;
    const killerKind = typeof death?.killer_kind === "string" ? death.killer_kind : null;
    push("kill", death, { actor: killerKind === "other" ? "other" : killer, victim, id: death?.event_ref ?? null });
  }
  const objectives = digest?.objectives ?? {};
  for (const building of Array.isArray(objectives.buildings) ? objectives.buildings : []) {
    if (building?.destroyed !== true) continue;
    push("building", building, { name: typeof building.name === "string" ? building.name : null, team: building.team ?? null });
  }
  for (const track of Array.isArray(objectives.other_tracks) ? objectives.other_tracks : []) {
    const name = typeof track?.name === "string" ? track.name : "";
    const kind = /roshan/i.test(name) ? "roshan" : /tormentor/i.test(name) ? "tormentor" : null;
    if (kind) push(kind, track, { name, team: track.team ?? null });
  }
  for (const rune of Array.isArray(objectives.runes) ? objectives.runes : []) {
    push("rune", rune, { name: typeof rune?.type === "string" ? rune.type : null, actor: typeof rune?.by === "string" ? rune.by : null });
  }
  events.sort((a, b) => a.time - b.time);
  return {
    events,
    withoutTime,
    deathsKnown: deaths !== null,
    reason: deaths === null && events.length === 0 ? "ไม่มีเหตุการณ์ในข้อมูลสรุปแมตช์ / no events in the digest" : null,
  };
}

/** Filter by kind and by the selected heroes (a kill matches when the killer or the victim is selected). */
export function filterEventLog(events, { kinds, heroIds } = {}) {
  const kindSet = kinds ? new Set(kinds) : null;
  const heroSet = heroIds ? new Set(heroIds) : null;
  return (events ?? []).filter(event => {
    if (kindSet && !kindSet.has(event.kind)) return false;
    if (heroSet && event.kind === "kill" && !(heroSet.has(event.actor) || heroSet.has(event.victim))) return false;
    return true;
  });
}

/** Killer-by-victim table with a hue step per cell (0 when empty). A 0 is printed only when deaths are recorded. */
export function buildKillsTable(digest) {
  const matrix = buildKillMatrixViewModel(digest);
  let max = 0;
  for (const row of [...matrix.rows, matrix.other, matrix.unknown]) for (const count of Object.values(row.cells)) if (count > max) max = count;
  const level = count => (max === 0 || count === 0 ? 0 : Math.min(4, Math.ceil((count / max) * 4)));
  const rows = [...matrix.rows, matrix.other, matrix.unknown].map(row => ({
    ...row,
    shaded: Object.fromEntries(Object.entries(row.cells).map(([id, count]) => [id, { count, level: level(count) }])),
  }));
  return { ...matrix, rows, max };
}

/**
 * Scoreboard at the scrubbed time. Samples (net worth, level, experience) are read from the minute row at or before
 * the scrubbed time; every other value is a final figure and is flagged as such while the scrubber is before the end.
 */
export function buildScoreboardAt(digest, seconds) {
  const summary = buildMatchSummaryViewModel(digest);
  const series = buildHeroSeriesViewModel(digest);
  const duration = summary.header.durationSeconds;
  const atEnd = !finite(seconds) || (duration !== null && seconds >= duration);
  const minute = finite(seconds) ? Math.floor(seconds / 60) : null;
  const sampleOf = (heroId, key) => {
    const hero = series.heroes.find(item => item.heroId === heroId);
    if (!hero || minute === null) return { value: null, reason: hero?.reason ?? "no per-minute series", sample: false };
    let row = null;
    for (const point of hero.points) if (point.minute <= minute) row = point;
    const metric = row?.[key];
    if (!metric || metric.value === null) return { value: null, reason: metric?.reason ?? "no sample at or before this time", sample: false };
    return { value: metric.value, reason: null, sample: true, minute: row.minute };
  };
  const finalLabel = !atEnd;
  const teamOf = side => {
    const sideRows = summary.scoreboard[side].rows.map(row => {
      const nw = sampleOf(row.heroId, "nw");
      const lvl = sampleOf(row.heroId, "lvl");
      const xp = sampleOf(row.heroId, "xp");
      const lh = sampleOf(row.heroId, "lh");
      const dn = sampleOf(row.heroId, "dn");
      const kills = sampleOf(row.heroId, "k");
      const deaths = sampleOf(row.heroId, "d");
      // A per-minute sample is shown as a sample; with no sample the figure falls back to the final value, labelled as final.
      // At the end of the match the final figure is used when the digest holds it.
      const sampled = (metric, fallback) => {
        if (atEnd && finite(fallback?.value)) return { ...fallback, final: false };
        return metric.sample ? { value: metric.value, reason: null, final: false } : { ...fallback, final: finalLabel };
      };
      const items = row.itemsKnown
        ? row.items.filter(item => atEnd || (finite(item.purchaseTimeSeconds) && item.purchaseTimeSeconds <= seconds))
        : [];
      const kdaK = sampled(kills, row.metrics.k);
      const kdaD = sampled(deaths, row.metrics.d);
      return {
        heroId: row.heroId,
        hero: row.hero,
        slot: row.slot,
        standard: {
          level: lvl,
          kda: { k: kdaK, d: kdaD, a: { ...row.metrics.a, final: finalLabel }, final: Boolean(kdaK.final || kdaD.final || (finalLabel && finite(row.metrics.a?.value))) },
          netWorth: nw.sample ? { ...nw, final: false } : { value: atEnd ? row.metrics.nw.value : null, reason: atEnd ? row.metrics.nw.reason : nw.reason, final: atEnd },
          lastHits: sampled(lh, row.metrics.lh),
          denies: sampled(dn, row.metrics.dn),
          gpm: { ...row.metrics.gpm, final: finalLabel },
          items: { known: row.itemsKnown, reason: row.itemsReason, rows: items, final: finalLabel },
        },
        damage: {
          dealt: { ...row.metrics.heroDamage, final: finalLabel },
          received: damageReceived(digest, row.heroId, finalLabel),
          deathLoss: { ...row.deathLoss, final: finalLabel },
        },
        support: { ...row.support, final: finalLabel },
        experience: xp,
      };
    });
    return { rows: sideRows, totals: teamTotals(sideRows, atEnd) };
  };
  return { header: summary.header, atEnd, minute, radiant: teamOf("radiant"), dire: teamOf("dire") };
}

function damageReceived(digest, heroId, final) {
  const hero = (Array.isArray(digest?.heroes) ? digest.heroes : []).find(item => item?.id === heroId);
  const value = hero?.damage_received ?? hero?.final?.damage_received;
  const raw = typeof value === "object" && value !== null ? value.value : value;
  if (finite(raw)) return { value: raw, reason: null, final };
  return { value: null, reason: "ต้องวิเคราะห์รีเพลย์ด้วยเอนจินรุ่นใหม่", final };
}

function teamTotals(rows, atEnd) {
  const total = pick => {
    const values = rows.map(pick);
    if (values.length === 0 || values.some(value => !finite(value))) return { value: null, reason: "มีฮีโร่ที่ไม่ทราบค่า / a hero value is unknown" };
    return { value: values.reduce((sum, value) => sum + value, 0), reason: null };
  };
  return {
    kills: total(row => row.standard.kda.k.value),
    deaths: total(row => row.standard.kda.d.value),
    assists: total(row => row.standard.kda.a.value),
    netWorth: total(row => row.standard.netWorth.value),
    heroDamage: total(row => row.damage.dealt.value),
    final: !atEnd,
  };
}

/** Graph catalogue (UI-033). `key` is the digest series_per_min field; absent in every row means "not in this replay version". */
export const GRAPH_DEFS = Object.freeze([
  { id: "nw", th: "Net worth", en: "Net worth", key: "nw" },
  { id: "xp", th: "XP", en: "Experience", key: "xp" },
  { id: "lvl", th: "เลเวล", en: "Level", key: "lvl" },
  { id: "kda", th: "K/D/A (แสดงเฉพาะ K)", en: "K/D/A (K only)", key: "k" },
  { id: "deaths", th: "Deaths", en: "Deaths", key: "d" },
  { id: "lh", th: "Last hits", en: "Last hits", key: "lh" },
  { id: "hd", th: "ดาเมจใส่ฮีโร่", en: "Hero damage dealt", key: "hd" },
  { id: "dr", th: "ดาเมจที่ได้รับ", en: "Damage received", key: "dr", needsSchema: "3.4" },
]);

/** One graph: a series per hero on the shared minute axis. A minute with no sample is a gap (value null), never zero. */
export function buildGraph(digest, graphId) {
  const def = GRAPH_DEFS.find(item => item.id === graphId);
  if (!def) return { state: "unknown", reason: "unknown graph", series: [] };
  const roster = (Array.isArray(digest?.heroes) ? digest.heroes : []).filter(hero => typeof hero?.id === "string");
  const series = roster.map(hero => {
    const rows = Array.isArray(hero.series_per_min) ? hero.series_per_min : null;
    const points = (rows ?? []).filter(row => Number.isInteger(row?.minute) && row.minute >= 0).map(row => {
      const value = row[def.key];
      return { minute: row.minute, value: finite(value) && value >= 0 ? value : null };
    }).sort((a, b) => a.minute - b.minute);
    const hasField = (rows ?? []).some(row => Object.prototype.hasOwnProperty.call(row ?? {}, def.key));
    return {
      heroId: hero.id,
      hero: typeof hero.hero === "string" ? hero.hero : hero.id,
      side: hero.side === "dire" ? "dire" : "radiant",
      points: hasField ? points : [],
      known: hasField && points.some(point => point.value !== null),
      reason: !rows ? (hero.series_per_min_reason ?? "per-hero minute samples are not in the digest") : (hasField ? (points.some(point => point.value !== null) ? null : (rows.map(row => row?.[`${def.key}_reason`]).find(item => typeof item === "string") ?? "no sample in this replay")) : `${NOT_IN_REPLAY_TH} / ${NOT_IN_REPLAY_EN}`),
    };
  });
  const known = series.filter(item => item.known);
  const missing = series.find(item => !item.known);
  return {
    state: known.length === 0 ? "missing" : "available",
    reason: known.length === 0 ? (missing?.reason ?? `${NOT_IN_REPLAY_TH} / ${NOT_IN_REPLAY_EN}`) : null,
    def,
    series,
    maxMinute: series.reduce((max, item) => Math.max(max, ...item.points.map(point => point.minute), 0), 0),
    maxValue: series.reduce((max, item) => Math.max(max, ...item.points.map(point => point.value ?? 0), 0), 0),
  };
}

/** Scope chip text for any view that aggregates matches (UI-028). Names the matches, the patch and the hero filter. */
export function buildScopeChip({ matchCount, leftOut = 0, patch, heroFilter }) {
  const patchText = patch ?? "ไม่ทราบแพตช์ / unknown patch";
  const heroText = heroFilter ?? "ฮีโร่ของฉันทุกตัว / all my heroes";
  return {
    text: `${matchCount} แมตช์ · ${patchText} · ${heroText}`,
    textEn: `${matchCount} matches · ${patchText} · ${heroText}`,
    leftOut,
    leftOutText: leftOut > 0 ? `ไม่รวม ${leftOut} แมตช์ที่ตัวกรองตัดออก / ${leftOut} left out by the filter` : null,
  };
}

/** Source badge text (UI-028). Only the replay file is used in this phase. */
export const SOURCE_REPLAY_FILE = Object.freeze({ id: "replay_file", th: "ที่มา: ไฟล์รีเพลย์", en: "Source: replay file" });
