// Synthetic fixtures for the Performance tab (UI-037). Source evidence only: every value is invented, shapes follow bundle schema 3.2.
export const HERO = "npc_dota_hero_axe";
export const OTHER_HERO = "npc_dota_hero_lion";
export const PATCH = "7.37e";
export const NOW = "2026-12-10T12:00:00Z";

/** A digest whose own hero carries the six compared values. Pass `null` for a value to leave it out of the digest. */
export function perfDigest({ heroId = HERO, patch = PATCH, nw = 20000, lh = 200, k = 5, d = 3, a = 8, hd = 18000 } = {}) {
  const final = {};
  if (nw !== null) final.nw = nw;
  if (lh !== null) final.lh = lh;
  if (k !== null) final.k = k;
  if (d !== null) final.d = d;
  if (a !== null) final.a = a;
  const own = { id: heroId, hero: heroId.replace("npc_dota_hero_", ""), side: "radiant", slot: 0, final };
  if (hd !== null) own.hero_damage = hd;
  const foe = { id: "npc_dota_hero_zeus", hero: "zeus", side: "dire", slot: 0, final: { nw: 99999, lh: 999, k: 99, d: 99, a: 99 }, hero_damage: 99999 };
  return { meta: { patch, duration_s: 2400 }, heroes: [own, foe] };
}

/** A library row as the host lists it. */
export function entry(id, { hero = HERO, patch = PATCH, date, state = "ready" } = {}) {
  return { match_id: id, own_hero: hero, patch, match_date_utc: date ?? null, status: { state } };
}

export const CURRENT = { matchId: "m-now", ownHeroId: HERO, patch: PATCH, dateUtc: NOW, digest: perfDigest({ nw: 25000, lh: 260, k: 9, d: 2, a: 11, hd: 30000 }) };

/** `count` older ready same-hero matches (one day apart) with their digests; values step so mean and median differ. */
export function history(count, { patch = PATCH, hero = HERO, values = i => ({ nw: 10000 + i * 1000, lh: 100 + i * 10, k: 1 + i, d: 2 + i, a: 3 + i, hd: 5000 + i * 500 }) } = {}) {
  const library = [];
  const digests = {};
  for (let i = 0; i < count; i += 1) {
    const id = `old-${patch}-${hero.slice(-4)}-${i}`;
    library.push(entry(id, { hero, patch, date: `2026-12-0${i + 1}T12:00:00Z` }));
    digests[id] = perfDigest({ heroId: hero, patch, ...values(i) });
  }
  return { library, digests };
}
