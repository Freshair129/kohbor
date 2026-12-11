// Synthetic, real-shaped match bundle plus digest for the Builds and Lanes tests (source evidence only).
// Shapes follow bundle schema 3.2: t0 = -90, per-second samples, inv = change log of [slot, item, charges], buys = [t, item],
// finds = [t, item, enchant, tier], abil = [{ n, lv[] }], world.tracks of kind "bld". Every name and number here is invented:
// no real player name, Steam id or captured value is present.
import { syntheticMatchSummaryDigest } from "../../src/mock/debriefFixture.mjs";

export const T0 = -90;
export const SECONDS = 2401;
export const RADIANT = ["axe", "crystal_maiden", "drow_ranger", "earthshaker", "lich"].map(name => `npc_dota_hero_${name}`);
export const DIRE = ["lion", "luna", "pudge", "sniper", "zeus"].map(name => `npc_dota_hero_${name}`);
export const ALL = [...RADIANT, ...DIRE];
export const OWN = "npc_dota_hero_axe";
export const CALIBRATION = { size: 100, a: 0.01, b: 50, c: -0.01, d: 50 };

// Lane assignment: lich has none (the digest says why); the rest follow a standard 2-1-2 split.
const LANES = {
  npc_dota_hero_axe: "top", npc_dota_hero_earthshaker: "top", npc_dota_hero_drow_ranger: "mid", npc_dota_hero_crystal_maiden: "bot", npc_dota_hero_lich: null,
  npc_dota_hero_lion: "top", npc_dota_hero_pudge: "top", npc_dota_hero_zeus: "mid", npc_dota_hero_luna: "bot", npc_dota_hero_sniper: "bot",
};

const names = {
  item_tango: "Tango", item_branches: "Iron Branch", item_blink: "Blink Dagger", item_black_king_bar: "Black King Bar", item_recipe_black_king_bar: "Black King Bar Recipe",
  item_tpscroll: "Town Portal Scroll", item_mysterious_hat: "Mysterious Hat", item_ring_of_regen: "Ring of Regeneration", item_boots: "Boots of Speed",
  axe_berserkers_call: "Berserker's Call", axe_battle_hunger: "Battle Hunger", axe_counter_helix: "Counter Helix", axe_culling_blade: "Culling Blade",
};

const series = (count, make) => Array.from({ length: count }, (_, index) => make(index));

function heroBundle(id, index) {
  const team = index < 5 ? 2 : 3;
  const x = team === 2 ? -3000 + index * 40 : 3000 - index * 40;
  const base = {
    id,
    team,
    // The per-hero `name` field can carry a player name in real bundles: it must never reach the page.
    name: `PlayerNameMustNeverShow${index}`,
    pos: series(700, step => [x + step, -2000 + step % 50]),
    alive: series(700, () => 1),
  };
  if (id === OWN) {
    return {
      ...base,
      inv: [
        [-80, [[0, "item_tango", 3], [1, "item_branches", 2], [15, "item_tpscroll", 1]]],
        [300, [[0, "item_tango", 1], [1, "item_branches", 2], [2, "item_branches", 1], [3, "item_ring_of_regen", null], [15, "item_tpscroll", 1]]],
        [700, [[0, "item_blink", null], [1, "item_branches", 2], [2, "item_branches", 1], [3, "item_ring_of_regen", null], [6, "item_boots", null], [15, "item_tpscroll", 1], [16, "item_mysterious_hat", null]]],
      ],
      buys: [[-85, "item_tango"], [-85, "item_branches"], [200, "item_branches"], [500, "item_blink"], [650, "item_boots"], [900, "item_black_king_bar"], [901, "item_recipe_black_king_bar"]],
      finds: [[420, "item_mysterious_hat", "Ironclad", 1]],
      abil: [
        { n: "axe_berserkers_call", lv: series(1200, i => (i < 40 ? 0 : i < 400 ? 1 : 2)) },
        { n: "axe_battle_hunger", lv: series(1200, i => (i < 60 ? 0 : 1)) },
        { n: "axe_counter_helix", lv: series(1200, () => 0) },
        { n: "axe_culling_blade", lv: [] },
      ],
    };
  }
  if (id === "npc_dota_hero_lich") return base; // no inv, buys or abil at all: every Builds figure must say so
  if (id === "npc_dota_hero_zeus") return { ...base, inv: [[0, [[0, "item_blink", null]]]], abil: [{ n: "axe_battle_hunger", lv: series(1200, () => 1) }] }; // inv without buys
  return {
    ...base,
    inv: [[-60, [[0, "item_tango", 2], [15, "item_tpscroll", 1]]]],
    buys: [[-60, "item_tango"], [120, "item_tpscroll"]],
    finds: [],
    abil: [{ n: "axe_battle_hunger", lv: series(1200, () => 1) }],
  };
}

function track(side, lane, hp) {
  return { k: "bld", team: side === "radiant" ? 2 : 3, n: `dota_${side === "radiant" ? "goodguys" : "badguys"}_tower1_${lane}`, hp };
}

export function syntheticBundle() {
  const heroes = ALL.map(heroBundle);
  const world = {
    qu: 2,
    tracks: [
      track("radiant", "top", [[0, 100], [300, 100], [540, 70]]),
      track("radiant", "mid", [[0, 100], [590, 40]]),
      track("radiant", "bot", [[0, 100]]),
      track("dire", "top", [[0, 100], [400, 85]]),
      track("dire", "mid", [[0, 100], [500, 12], [580, 0]]),
      // no dire bottom tier-one track on purpose: the page must show it as unknown
    ],
  };
  return { match: { schema: "3.2", t0: T0, t1: T0 + SECONDS, heroes, deaths: [{ hero: "npc_dota_hero_lion", t: 185, killer: OWN }], names }, world, patch: "7.42", durationS: SECONDS };
}

export function syntheticLaneDigest(overrides = {}) {
  const digest = syntheticMatchSummaryDigest();
  digest.heroes = ALL.map((id, i) => {
    const original = digest.heroes.find((hero) => hero.id === id);
    return {
      ...original,
      lane: LANES[id] ? { lane: LANES[id] } : { lane: null, reason: "support roamed between lanes, no single lane" },
      series_per_min: series(41, minute => ({ minute, nw: 500 + minute * 400 + i * 10, xp: 100 + minute * 300, lvl: 1 + Math.floor(minute / 2), lh: minute * 5 + i, dn: minute + (i % 3), k: Math.floor(minute / 4) + (i % 2), d: Math.floor(minute / 6) })),
    };
  });
  digest.lanes = [
    { lane: "top", outcome: "radiant_won", nw_diff_10: 1500 },
    { lane: "mid", outcome: "even", nw_diff_10: -120 },
    { lane: "bot", outcome: null, outcome_reason: "lane boundary unknown for this game mode", nw_diff_10: null, nw_diff_10_reason: "lane boundary unknown for this game mode" },
  ];
  digest.objectives = { ...digest.objectives, buildings: [{ name: "dota_badguys_tower1_mid", team: 3, destroyed: true, destroyed_at_s: 585 }, ...digest.objectives.buildings] };
  return { ...digest, ...overrides };
}
