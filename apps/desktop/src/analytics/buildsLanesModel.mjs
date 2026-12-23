// Pure models for the Builds and Lanes tabs of the Analytics match page (UI-029, phase 2).
// They read only the local bundle (match.json heroes, world.json tracks) and the local digest the host already serves.
// Nothing here estimates, infers an order, extrapolates or fills a default: a value the replay does not carry is
// { value: null, reason } and renders as "—". A real zero is printed only when the replay itself says zero.
import { buildHeroSeriesViewModel } from "./knowledge/matchSummaryModel.mjs";
import { laneBadgeLabel } from "./knowledge/presentationModel.mjs";

export const UNKNOWN_MARK = "—";
export const NOT_IN_REPLAY = "ไม่มีในรีเพลย์รุ่นนี้ / not in this replay version";
export const LANE_WINDOW_SECONDS = 600;
export const LANE_IDS = Object.freeze(["top", "mid", "bot"]);
export const LANE_TEXT = Object.freeze({
  top: { th: "เลนบน", en: "Top lane" },
  mid: { th: "เลนกลาง", en: "Mid lane" },
  bot: { th: "เลนล่าง", en: "Bottom lane" },
});
export const BUILDS_VIEWS = Object.freeze(["summary", "timeline", "abilities"]);
export const LANES_VIEWS = Object.freeze(["summary", "positions"]);
export const ABILITY_ORDER_NOTE = Object.freeze({
  th: "รีเพลย์ไม่ได้บันทึกลำดับการอัปสกิล จึงไม่แสดงลำดับ — ระดับสกิลด้านล่างคือค่าที่สุ่มตัวอย่างทุกวินาที ณ เวลาที่เลือก ไม่ใช่เวลาที่ใช้แต้ม",
  en: "The replay does not record the order of ability level-ups, so no order is shown. The levels below are the per-second samples at the scrubbed time, not when each point was spent.",
});
export const ASSISTS_REASON = "ไม่มีการบันทึกแอสซิสต์ในรีเพลย์ / assists are not recorded in the replay";

const finite = value => typeof value === "number" && Number.isFinite(value);
const isObject = value => typeof value === "object" && value !== null && !Array.isArray(value);
const itemIdOk = value => typeof value === "string" && /^item_[a-z0-9_]+$/.test(value);
const unknown = reason => ({ value: null, reason });
const known = value => ({ value, reason: null });

/** Game clock for any time; before the horn it is shown with a minus sign. */
export function gameClock(seconds) {
  if (!finite(seconds)) return UNKNOWN_MARK;
  const total = Math.floor(Math.abs(seconds));
  return `${seconds < 0 ? "−" : ""}${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

export function sideOfTeam(team) {
  return team === 2 ? "radiant" : team === 3 ? "dire" : null;
}

function prettify(id) {
  return String(id).replace(/^(item_|npc_dota_hero_)/, "").split("_").filter(Boolean).map(part => part[0].toUpperCase() + part.slice(1)).join(" ");
}

/** Display name from the bundle's own name table; never the per-hero `name` field (it may carry a player name). */
export function displayName(match, id) {
  const value = isObject(match?.names) ? match.names[id] : null;
  return typeof value === "string" && value.length > 0 && !/[<>]/.test(value) ? value : prettify(id);
}

export function itemIconName(id) {
  return typeof id === "string" && id.startsWith("item_recipe_") ? "recipe" : String(id).replace(/^item_/, "");
}

/** The bundle's ten heroes with their side, in team then slot order. A hero filter keeps the order. */
export function bundleRoster(match, digest, heroIds = null) {
  const digestHeroes = Array.isArray(digest?.heroes) ? digest.heroes : [];
  const wanted = Array.isArray(heroIds) ? new Set(heroIds) : null;
  const rows = (Array.isArray(match?.heroes) ? match.heroes : []).filter(hero => typeof hero?.id === "string" && (!wanted || wanted.has(hero.id))).map(hero => {
    const fromDigest = digestHeroes.find(item => item?.id === hero.id);
    const side = fromDigest?.side === "radiant" || fromDigest?.side === "dire" ? fromDigest.side : sideOfTeam(hero.team);
    return {
      id: hero.id,
      side,
      slot: Number.isInteger(fromDigest?.slot) ? fromDigest.slot : 99,
      hero: typeof fromDigest?.hero === "string" ? fromDigest.hero : prettify(hero.id),
      raw: hero,
    };
  });
  const rank = row => (row.side === "radiant" ? 0 : row.side === "dire" ? 1 : 2);
  return rows.sort((a, b) => rank(a) - rank(b) || a.slot - b.slot);
}

// ---------------------------------------------------------------------------------------------------------------
// Builds
// ---------------------------------------------------------------------------------------------------------------

const MAIN_SLOTS = [0, 1, 2, 3, 4, 5];
const BACKPACK_SLOTS = [6, 7, 8];
const TP_SLOT = 15;
const NEUTRAL_SLOT = 16;
const MISSING_INV = "ไม่มีบันทึกไอเทมในรีเพลย์รุ่นนี้ / the inventory log is not in this replay version";
const MISSING_BUYS = "ไม่มีบันทึกการซื้อในรีเพลย์รุ่นนี้ / the purchase log is not in this replay version";
const NO_PURCHASE_ROW = "ไม่มีแถวการซื้อของไอเทมนี้ในรีเพลย์ / no purchase row for this item in the replay";

function groupOfSlot(slot) {
  if (MAIN_SLOTS.includes(slot)) return "main";
  if (BACKPACK_SLOTS.includes(slot)) return "backpack";
  if (slot === TP_SLOT) return "tp";
  if (slot === NEUTRAL_SLOT) return "neutral";
  return "other";
}

/** The inventory snapshot with the latest time at or before `time` (all of the log when `time` is not finite). */
function snapshotAt(inv, time) {
  let best = null;
  for (const row of Array.isArray(inv) ? inv : []) {
    if (!Array.isArray(row) || !finite(row[0]) || !Array.isArray(row[1])) continue;
    if (finite(time) && row[0] > time) continue;
    if (best === null || row[0] >= best[0]) best = row;
  }
  return best;
}

function purchaseRows(hero) {
  if (!Array.isArray(hero?.buys)) return null;
  return hero.buys.filter(row => Array.isArray(row) && finite(row[0]) && itemIdOk(row[1])).map(row => ({ time: row[0], id: row[1] })).sort((a, b) => a.time - b.time);
}

function findRows(hero) {
  if (!Array.isArray(hero?.finds)) return [];
  return hero.finds.filter(row => Array.isArray(row) && finite(row[0]) && itemIdOk(row[1])).map(row => ({
    time: row[0], id: row[1], enchant: typeof row[2] === "string" && row[2].length > 0 ? row[2] : null, tier: Number.isInteger(row[3]) && row[3] >= 1 ? row[3] : null,
  })).sort((a, b) => a.time - b.time);
}

/**
 * Items held at the scrubbed time (bundle `inv`), each with the time it was bought (bundle `buys`).
 * The purchase time of a held item is the latest purchase row of the same item at or before the scrubbed time;
 * when a hero holds k copies, the last k rows are used. With no such row the time is unknown with a reason.
 * The neutral item (slot 16) is matched to the neutral finds (`finds`) for its enchantment and tier.
 */
export function buildItemSummary(match, digest, time, heroIds = null) {
  const roster = bundleRoster(match, digest, heroIds);
  const heroes = roster.map(entry => {
    const hero = entry.raw;
    const snapshot = Array.isArray(hero?.inv) ? snapshotAt(hero.inv, time) : null;
    const base = { heroId: entry.id, hero: entry.hero, side: entry.side };
    if (!Array.isArray(hero?.inv)) return { ...base, known: false, reason: MISSING_INV, main: [], backpack: [], tp: null, neutral: null };
    if (snapshot === null) return { ...base, known: false, reason: "ไม่มีภาพไอเทมก่อนเวลานี้ / no inventory snapshot at or before this time", main: [], backpack: [], tp: null, neutral: null };
    const slots = snapshot[1].filter(slot => Array.isArray(slot) && Number.isInteger(slot[0]) && itemIdOk(slot[1])).map(slot => ({ slot: slot[0], id: slot[1], charges: finite(slot[2]) && slot[2] > 0 ? slot[2] : null }));
    slots.sort((a, b) => a.slot - b.slot);
    const buys = purchaseRows(hero);
    const upTo = finite(time) ? (buys ?? []).filter(row => row.time <= time) : (buys ?? []);
    const held = new Map();
    for (const slot of slots) if (slot.slot !== NEUTRAL_SLOT) held.set(slot.id, (held.get(slot.id) ?? 0) + 1);
    const byItem = new Map();
    for (const [id, count] of held) byItem.set(id, upTo.filter(row => row.id === id).slice(-count));
    const used = new Map();
    const items = slots.map(slot => {
      let boughtAt = null;
      let boughtReason = null;
      if (slot.slot !== NEUTRAL_SLOT) {
        if (buys === null) boughtReason = MISSING_BUYS;
        else {
          const rows = byItem.get(slot.id) ?? [];
          const needed = held.get(slot.id) ?? 0;
          const index = used.get(slot.id) ?? 0;
          used.set(slot.id, index + 1);
          // fewer purchase rows than copies held: the first copies have no row
          const row = rows[index - (needed - rows.length)];
          if (row && index >= needed - rows.length) boughtAt = row.time; else boughtReason = NO_PURCHASE_ROW;
        }
      }
      return { slot: slot.slot, group: groupOfSlot(slot.slot), id: slot.id, name: displayName(match, slot.id), icon: itemIconName(slot.id), charges: slot.charges, boughtAt, boughtReason };
    });
    const neutralItem = items.find(item => item.group === "neutral") ?? null;
    let neutral = null;
    if (neutralItem) {
      const finds = findRows(hero).filter(row => row.id === neutralItem.id && (!finite(time) || row.time <= time));
      const find = finds.length > 0 ? finds[finds.length - 1] : null;
      neutral = { ...neutralItem, foundAt: find?.time ?? null, enchant: find?.enchant ?? null, tier: find?.tier ?? null, foundReason: find ? null : "ไม่มีแถวการได้ Neutral item ชิ้นนี้ / no neutral-find row for this item" };
    }
    return {
      ...base,
      known: true,
      reason: null,
      snapshotTime: snapshot[0],
      main: items.filter(item => item.group === "main"),
      backpack: items.filter(item => item.group === "backpack"),
      tp: items.find(item => item.group === "tp") ?? null,
      neutral,
    };
  });
  const anyKnown = heroes.some(hero => hero.known);
  return {
    state: heroes.length === 0 ? "unknown" : anyKnown ? "available" : "missing",
    reason: heroes.length === 0 ? "ไม่มีฮีโร่ที่เลือกในบันเดิล / no selected hero in the bundle" : anyKnown ? null : (heroes[0]?.reason ?? MISSING_INV),
    time: finite(time) ? time : null,
    heroes,
  };
}

export function itemSummaryTable(model) {
  const rows = [];
  for (const hero of model.heroes) {
    if (!hero.known) { rows.push([hero.hero, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK]); continue; }
    const items = [...hero.main, ...hero.backpack, ...(hero.tp ? [hero.tp] : []), ...(hero.neutral ? [hero.neutral] : [])];
    if (items.length === 0) rows.push([hero.hero, "—", "no items", UNKNOWN_MARK, UNKNOWN_MARK]);
    for (const item of items) rows.push([hero.hero, item.group, item.name, item.slot, item.boughtAt === null ? UNKNOWN_MARK : gameClock(item.boughtAt)]);
  }
  return { columns: ["ฮีโร่ / hero", "กลุ่ม / group", "ไอเทม / item", "ช่อง / slot", "ซื้อเมื่อ / bought"], rows };
}

/**
 * Every purchase row and neutral find of the selected heroes, in time bands on one shared axis.
 * Band width is five minutes (ten for matches longer than 50 minutes); purchases before the horn have their own band.
 */
export function buildPurchaseTimeline(match, digest, heroIds, durationSeconds) {
  const roster = bundleRoster(match, digest, heroIds);
  const events = roster.map(entry => {
    const buys = purchaseRows(entry.raw);
    const list = (buys ?? []).map(row => ({ time: row.time, id: row.id, name: displayName(match, row.id), icon: itemIconName(row.id), kind: row.id.startsWith("item_recipe_") ? "recipe" : "buy", enchant: null, tier: null }));
    for (const find of findRows(entry.raw)) list.push({ time: find.time, id: find.id, name: displayName(match, find.id), icon: itemIconName(find.id), kind: "neutral", enchant: find.enchant, tier: find.tier });
    list.sort((a, b) => a.time - b.time);
    return { heroId: entry.id, hero: entry.hero, side: entry.side, known: buys !== null, reason: buys === null ? MISSING_BUYS : null, events: list };
  });
  const end = finite(durationSeconds) && durationSeconds > 0 ? durationSeconds : (finite(match?.t1) && match.t1 > 0 ? match.t1 : null);
  const latest = Math.max(end ?? 0, ...events.flatMap(hero => hero.events.map(event => event.time)), 0);
  const bandSeconds = latest > 3000 ? 600 : 300;
  const count = Math.max(1, Math.ceil(latest / bandSeconds));
  const hasPre = events.some(hero => hero.events.some(event => event.time < 0));
  const bands = [
    ...(hasPre ? [{ id: "pre", from: null, to: 0, label: "−1:30–0:00", th: "ก่อนเริ่ม", en: "Pre-horn" }] : []),
    ...Array.from({ length: count }, (_, index) => ({ id: String(index), from: index * bandSeconds, to: (index + 1) * bandSeconds, label: `${index * (bandSeconds / 60)}–${(index + 1) * (bandSeconds / 60)}′`, th: null, en: null })),
  ];
  const bandOf = time => (time < 0 ? "pre" : String(Math.min(count - 1, Math.floor(time / bandSeconds))));
  const heroes = events.map(hero => ({ ...hero, cells: Object.fromEntries(bands.map(band => [band.id, hero.events.filter(event => bandOf(event.time) === band.id)])) }));
  const anyKnown = heroes.some(hero => hero.known);
  return {
    state: heroes.length === 0 ? "unknown" : anyKnown ? "available" : "missing",
    reason: heroes.length === 0 ? "ไม่มีฮีโร่ที่เลือกในบันเดิล / no selected hero in the bundle" : anyKnown ? null : MISSING_BUYS,
    bandSeconds,
    bands,
    heroes,
    sample: heroes.reduce((sum, hero) => sum + hero.events.length, 0),
  };
}

export function purchaseTimelineTable(model) {
  const rows = [];
  for (const hero of model.heroes) {
    if (!hero.known) { rows.push([hero.hero, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK]); continue; }
    for (const event of hero.events) rows.push([hero.hero, gameClock(event.time), event.kind === "neutral" ? `${event.name} (${event.enchant ?? UNKNOWN_MARK}${event.tier ? ` · T${event.tier}` : ""})` : event.name, event.kind]);
  }
  return { columns: ["ฮีโร่ / hero", "เวลา / time", "ไอเทม / item", "ชนิด / kind"], rows };
}

function levelAt(series, t0, time) {
  if (!Array.isArray(series) || series.length === 0) return unknown("ไม่มีตัวอย่างระดับสกิล / no level samples for this ability");
  const index = finite(time) ? Math.floor(time) - t0 : series.length - 1;
  if (index < 0 || index >= series.length) return unknown("เวลานี้อยู่นอกช่วงที่บันทึก / this time is outside the recorded span");
  const value = series[index];
  return finite(value) && value >= 0 ? known(value) : unknown("ไม่มีตัวอย่าง ณ วินาทีนี้ / no sample at this second");
}

/** Abilities the replay lists for each hero, with the level sample at the scrubbed time. No level-up order is built. */
export function buildAbilitySummary(match, digest, time, heroIds = null) {
  const t0 = finite(match?.t0) ? match.t0 : 0;
  const heroes = bundleRoster(match, digest, heroIds).map(entry => {
    const list = Array.isArray(entry.raw?.abil) ? entry.raw.abil.filter(item => typeof item?.n === "string") : null;
    const base = { heroId: entry.id, hero: entry.hero, side: entry.side };
    if (list === null) return { ...base, known: false, reason: "ไม่มีรายการสกิลในรีเพลย์รุ่นนี้ / the ability list is not in this replay version", abilities: [] };
    return { ...base, known: true, reason: null, abilities: list.map(item => ({ id: item.n, name: displayName(match, item.n), level: levelAt(item.lv, t0, time) })) };
  });
  const anyKnown = heroes.some(hero => hero.known);
  return {
    orderRecorded: false,
    note: ABILITY_ORDER_NOTE,
    state: heroes.length === 0 ? "unknown" : anyKnown ? "available" : "missing",
    reason: heroes.length === 0 ? "ไม่มีฮีโร่ที่เลือกในบันเดิล / no selected hero in the bundle" : anyKnown ? null : NOT_IN_REPLAY,
    time: finite(time) ? time : null,
    heroes,
  };
}

export function abilityTable(model) {
  const rows = [];
  for (const hero of model.heroes) {
    if (!hero.known) { rows.push([hero.hero, UNKNOWN_MARK, UNKNOWN_MARK]); continue; }
    for (const ability of hero.abilities) rows.push([hero.hero, ability.name, ability.level.value === null ? UNKNOWN_MARK : ability.level.value]);
  }
  return { columns: ["ฮีโร่ / hero", "สกิล / ability", "ระดับ ณ เวลานี้ / level at this time"], rows };
}

// ---------------------------------------------------------------------------------------------------------------
// Lanes
// ---------------------------------------------------------------------------------------------------------------

/** Who stands in which lane, from the digest's own lane assignment. Heroes without one are listed with its reason. */
export function laneMembers(digest) {
  const members = Object.fromEntries(LANE_IDS.map(lane => [lane, { radiant: [], dire: [] }]));
  const unassigned = [];
  const heroes = (Array.isArray(digest?.heroes) ? digest.heroes : []).filter(hero => typeof hero?.id === "string" && (hero.side === "radiant" || hero.side === "dire"));
  for (const hero of [...heroes].sort((a, b) => (a.slot ?? 99) - (b.slot ?? 99))) {
    const lane = hero?.lane?.lane;
    if (LANE_IDS.includes(lane)) members[lane][hero.side].push(hero.id);
    else unassigned.push({ heroId: hero.id, hero: typeof hero.hero === "string" ? hero.hero : prettify(hero.id), side: hero.side, reason: typeof hero?.lane?.reason === "string" ? hero.lane.reason : "ไม่ทราบเลนของฮีโร่นี้ / the lane of this hero is unknown" });
  }
  return { members, unassigned };
}

export function laneRange(durationSeconds) {
  const end = finite(durationSeconds) && durationSeconds > 0 ? Math.min(LANE_WINDOW_SECONDS, durationSeconds) : LANE_WINDOW_SECONDS;
  return [0, end];
}

function towerName(side, lane) {
  return `${side === "radiant" ? "dota_goodguys" : "dota_badguys"}_tower1_${lane}`;
}

/** Health (percent) of the tier-one tower of one lane at one time. Only a recorded building track gives a value. */
export function towerStatus(world, digest, side, lane, time = LANE_WINDOW_SECONDS) {
  const name = towerName(side, lane);
  const tracks = Array.isArray(world?.tracks) ? world.tracks : null;
  if (tracks === null) return { state: "unknown", name, pct: null, destroyedAt: null, reason: "ไม่มีแทร็กอาคารในรีเพลย์รุ่นนี้ / no building tracks in this replay version" };
  const track = tracks.find(item => item?.k === "bld" && item?.n === name);
  if (!track) return { state: "unknown", name, pct: null, destroyedAt: null, reason: "ไม่มีแทร็กของอาคารนี้ / no building track for this tower" };
  const building = (Array.isArray(digest?.objectives?.buildings) ? digest.objectives.buildings : []).find(item => item?.name === name);
  if (building?.destroyed === true && finite(building.destroyed_at_s) && building.destroyed_at_s <= time) {
    return { state: "destroyed", name, pct: null, destroyedAt: building.destroyed_at_s, reason: null };
  }
  let sample = null;
  for (const row of Array.isArray(track.hp) ? track.hp : []) {
    if (Array.isArray(row) && finite(row[0]) && finite(row[1]) && row[0] <= time && (sample === null || row[0] >= sample[0])) sample = row;
  }
  if (sample === null) return { state: "unknown", name, pct: null, destroyedAt: null, reason: "ไม่มีตัวอย่างพลังชีวิตก่อนเวลานี้ / no health sample at or before this time" };
  return { state: "hp", name, pct: Math.max(0, Math.min(100, sample[1])), destroyedAt: null, reason: null };
}

function sumKnown(values) {
  if (values.length === 0) return unknown("ไม่มีฮีโร่ในเลนนี้ / no hero in this lane");
  if (values.some(item => item.value === null)) return unknown("มีฮีโร่ที่ไม่ทราบค่า / a hero value is unknown");
  return known(values.reduce((sum, item) => sum + item.value, 0));
}

function pointStats(series, heroId, minute, durationSeconds) {
  const hero = series.heroes.find(item => item.heroId === heroId);
  const missingReason = hero?.reason ?? "ไม่มีตัวอย่างรายนาทีของฮีโร่นี้ / no per-minute samples for this hero";
  const endedEarly = finite(durationSeconds) && durationSeconds < minute * 60;
  const none = reason => ({ nw: unknown(reason), lh: unknown(reason), dn: unknown(reason), k: unknown(reason), d: unknown(reason), a: unknown(ASSISTS_REASON) });
  if (!hero || !hero.known) return none(missingReason);
  if (endedEarly) return none(`แมตช์จบก่อน ${minute}:00 / the match ended before ${minute}:00`);
  const point = hero.points.find(item => item.minute === minute);
  if (!point) return none(`ไม่มีตัวอย่างนาทีที่ ${minute} / no sample for minute ${minute}`);
  return { nw: point.nw, lh: point.lh, dn: point.dn, k: point.k, d: point.d, a: unknown(ASSISTS_REASON) };
}

/**
 * Per-lane figures for the first ten minutes: net worth, last hits and denies at 5:00 and 10:00 and kills and deaths up to
 * 10:00 (digest per-minute rows built from `eco` and the recorded deaths), tier-one tower health at 10:00 where a building
 * track exists, and the lane outcome the digest holds under the UI-021 rule (experimental until R1 to R3 pass).
 */
export function buildLaneSummary(match, world, digest, ownSide = null) {
  if (!digest || !Array.isArray(digest.heroes) || digest.heroes.length === 0) {
    return { state: "unknown", reason: "ไม่มีสรุปแมตช์ จึงไม่ทราบว่าใครอยู่เลนไหน / no digest, so the lane of each hero is unknown", lanes: [], unassigned: [], ownSide };
  }
  const series = buildHeroSeriesViewModel(digest);
  const duration = finite(digest?.meta?.duration_s) ? digest.meta.duration_s : null;
  const { members, unassigned } = laneMembers(digest);
  const heroName = id => {
    const item = digest.heroes.find(hero => hero?.id === id);
    return typeof item?.hero === "string" ? item.hero : prettify(id);
  };
  const lanes = LANE_IDS.map(lane => {
    const row = (Array.isArray(digest.lanes) ? digest.lanes : []).find(item => item?.lane === lane) ?? null;
    const outcome = row?.outcome ?? null;
    const sides = Object.fromEntries(["radiant", "dire"].map(side => {
      const rows = members[lane][side].map(heroId => ({ heroId, hero: heroName(heroId), side, m5: pointStats(series, heroId, 5, duration), m10: pointStats(series, heroId, 10, duration) }));
      const totals = { nw5: sumKnown(rows.map(r => r.m5.nw)), nw10: sumKnown(rows.map(r => r.m10.nw)), lh10: sumKnown(rows.map(r => r.m10.lh)), dn10: sumKnown(rows.map(r => r.m10.dn)) };
      return [side, { rows, totals, tower: towerStatus(world, digest, side, lane), reason: rows.length === 0 ? "ไม่มีฮีโร่ที่จัดเข้าเลนนี้ฝั่งนี้ / no hero was assigned to this lane on this side" : null }];
    }));
    const lead = finite(row?.nw_diff_10) ? { value: row.nw_diff_10, side: row.nw_diff_10 > 0 ? "radiant" : row.nw_diff_10 < 0 ? "dire" : null, reason: null } : { value: null, side: null, reason: typeof row?.nw_diff_10_reason === "string" ? row.nw_diff_10_reason : "ไม่มีส่วนต่าง Net worth ณ 10:00 ในข้อมูลสรุปแมตช์ / no net-worth difference at 10:00 in the digest" };
    return {
      lane,
      outcome: {
        value: outcome,
        label: laneBadgeLabel(outcome),
        experimental: true,
        reason: outcome ? null : (typeof row?.outcome_reason === "string" ? row.outcome_reason : "ไม่มีผลเลนในข้อมูลสรุปแมตช์ / the lane outcome is not in the digest"),
      },
      lead,
      radiant: sides.radiant,
      dire: sides.dire,
    };
  });
  return { state: "available", reason: null, lanes, unassigned, ownSide };
}

export function laneSummaryTable(model, onlyLane = null) {
  const rows = [];
  const cell = metric => (metric?.value === null || metric?.value === undefined ? UNKNOWN_MARK : metric.value);
  for (const lane of model.lanes.filter(item => onlyLane === null || item.lane === onlyLane)) {
    for (const side of ["radiant", "dire"]) {
      for (const row of lane[side].rows) {
        rows.push([LANE_TEXT[lane.lane].en, side, row.hero, cell(row.m5.nw), cell(row.m10.nw), cell(row.m5.lh), cell(row.m5.dn), cell(row.m10.lh), cell(row.m10.dn), cell(row.m10.k), cell(row.m10.d), UNKNOWN_MARK]);
      }
      if (lane[side].rows.length === 0) rows.push([LANE_TEXT[lane.lane].en, side, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK, UNKNOWN_MARK]);
    }
  }
  return { columns: ["เลน / lane", "ทีม / team", "ฮีโร่ / hero", "NW 5:00", "NW 10:00", "LH 5:00", "DN 5:00", "LH 10:00", "DN 10:00", "K ถึง 10:00", "D ถึง 10:00", "A"], rows };
}

/** Heroes of one lane and side for the position maps. */
export function lanePositionHeroes(digest, lane, side) {
  return laneMembers(digest).members[lane]?.[side] ?? [];
}

/** The lane the page should open on: the own hero's lane when known, otherwise the top lane. */
export function defaultLane(digest, ownHeroId) {
  const own = (Array.isArray(digest?.heroes) ? digest.heroes : []).find(hero => hero?.id === ownHeroId);
  return LANE_IDS.includes(own?.lane?.lane) ? own.lane.lane : "top";
}
