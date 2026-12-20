// Synthetic fixtures for the Profile views Matches, Heroes, Records and Activity (UI-041 to UI-044).
// Source evidence only: every value is invented. Rows have the shape the Profile adapter produces from a library entry.
import { perfDigest } from "./performanceFixture.mjs";

export const AXE = "npc_dota_hero_axe";
export const LION = "npc_dota_hero_lion";
export const P_E = "7.37e";
export const P_D = "7.37d";
/** Offset of the zone the tests pretend the PC is in (UTC+7). Passed in, so the tests do not depend on the machine's zone. */
export const ZONE = () => 420;

/** A normalised Profile row. Pass `null` for a field to make it unknown. */
export function prow(id, { date = "2026-12-01T12:00:00Z", hero = AXE, result = "win", patch = P_E, state = "ready", durationS = 2400 } = {}) {
  const dateMs = date === null ? null : Date.parse(date);
  return { matchId: id, dateMs, ownHero: hero, result, durationS, patch, state };
}

/** A digest for a row: the own hero carries the six compared values. */
export const digestFor = (row, values = {}) => perfDigest({ heroId: row.ownHero ?? AXE, patch: row.patch ?? P_E, ...values });

/** A digest for UI-046 to UI-048: like digestFor, plus the own side and the recorded game mode. Pass `mode: null` to leave the mode out. */
export function digestWith(row, { side = "radiant", mode = 22, ...values } = {}) {
  const digest = digestFor(row, values);
  const own = digest.heroes.find(hero => hero.id === (row.ownHero ?? AXE));
  if (own) own.side = side;
  const foe = digest.heroes.find(hero => hero !== own);
  if (foe) foe.side = side === "radiant" ? "dire" : "radiant";
  if (mode !== null) digest.meta.game_mode = mode;
  return digest;
}
