// Cross-match heatmap and death pins from parsed replay bundles (slice S1).
// Pure functions only: no DOM, no I/O, no network. Source is the replay file (true positions),
// never what Kohbor observed in game.
//
// Reversible defaults chosen by the implementer, NOT owner decisions (see the S1 report):
//  (1) DEATH_PIN_SOURCE: pins come from match.json `deaths[]`. world.json dead-transitions differ
//      from it in 20 of 25 local bundles and are not used as pins.
//  (2) Side flip is OFF by default. When on it rotates Dire matches 180 degrees about the map
//      centre and must be shown as "approximate": the Dire fountain moved in 7.42 and its new
//      world position is an estimate (about 340 world units of mismatch after rotation).

export const DEATH_PIN_SOURCE = "match.json:deaths";
export const POSITION_SOURCE = "match.json:heroes[].pos+alive (1 Hz, replay file)";
export const DEFAULT_FLIP = false;
export const DEFAULT_GRID = 160;

/** Merge guard. Unknown patch counts as its own refusal: unknown stays unknown, never guessed. */
export function checkSinglePatch(patches) {
  const list = Array.isArray(patches) ? patches : [];
  if (list.length === 0) return { ok: false, reason: "empty", patches: [] };
  const seen = [...new Set(list.map(p => (typeof p === "string" && p ? p : null)))];
  if (seen.includes(null)) return { ok: false, reason: "unknown_patch", patches: seen.filter(Boolean) };
  if (seen.length > 1) return { ok: false, reason: "mixed_patch", patches: seen.sort() };
  return { ok: true, patch: seen[0] };
}

/** Map pixel position (0..size) of a world point, or null when the calibration is unusable. */
export function worldToMapPixel(x, y, cal) {
  if (!cal || ![cal.a, cal.b, cal.c, cal.d, cal.size].every(Number.isFinite) || cal.size <= 0) return null;
  if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
  return [cal.a * x + cal.b, cal.c * y + cal.d];
}

/**
 * Cell of a world point on an n x n grid over the map image, or null when outside the image.
 * `flip` rotates 180 degrees about the map centre: cell (i, j) becomes (n-1-i, n-1-j).
 */
export function cellOf(x, y, cal, n, flip = false) {
  const p = worldToMapPixel(x, y, cal);
  if (!p) return null;
  const gx = Math.floor(p[0] / cal.size * n), gy = Math.floor(p[1] / cal.size * n);
  if (gx < 0 || gy < 0 || gx >= n || gy >= n) return null;
  return flip ? [n - 1 - gx, n - 1 - gy] : [gx, gy];
}

/** Bin samples ({x, y, flip?}) into a fresh counts grid. Deterministic; counts are whole samples. */
export function binSamples(samples, cal, n = DEFAULT_GRID, flipAll = false) {
  const counts = new Float32Array(n * n);
  let inside = 0, outside = 0;
  for (const s of samples) {
    const cell = cellOf(s.x, s.y, cal, n, flipAll || s.flip === true);
    if (!cell) { outside++; continue; }
    counts[cell[1] * n + cell[0]] += 1; inside++;
  }
  return { n, counts, inside, outside };
}

/** Two box-blur passes (about gaussian), same kernel as the single-match viewer. Returns a new array. */
export function blurGrid(counts, n, radius = 2, passes = 2) {
  let g = Float32Array.from(counts);
  for (let pass = 0; pass < passes; pass++) {
    const tmp = new Float32Array(n * n);
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
      let s = 0; for (let d = -radius; d <= radius; d++) { const xx = x + d; if (xx >= 0 && xx < n) s += g[y * n + xx]; }
      tmp[y * n + x] = s;
    }
    const out = new Float32Array(n * n);
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
      let s = 0; for (let d = -radius; d <= radius; d++) { const yy = y + d; if (yy >= 0 && yy < n) s += tmp[yy * n + x]; }
      out[y * n + x] = s;
    }
    g = out;
  }
  return g;
}

const isTeam = team => team === 2 || team === 3;

/** Alive 1 Hz samples of one hero plus whether the hero was Dire (team 3). Null when the hero is absent. */
export function heroSamples(match, heroId) {
  const hero = match?.heroes?.find(h => h?.id === heroId);
  if (!hero || !Array.isArray(hero.pos) || !Array.isArray(hero.alive)) return null;
  const dire = hero.team === 3;
  const samples = [];
  for (let i = 0; i < hero.pos.length; i++) {
    if (!hero.alive[i]) continue;
    const p = hero.pos[i];
    if (!Array.isArray(p)) continue;
    samples.push({ x: p[0], y: p[1], flip: dire });
  }
  return { samples, team: isTeam(hero.team) ? hero.team : null };
}

/** Death pins for one hero from match.json deaths[] (see DEATH_PIN_SOURCE). Position = hero.pos at floor(t). */
export function heroDeathPins(match, heroId) {
  const hero = match?.heroes?.find(h => h?.id === heroId);
  if (!hero || !Array.isArray(hero.pos) || !Array.isArray(match?.deaths)) return [];
  const t0 = Number.isFinite(match.t0) ? match.t0 : 0, dire = hero.team === 3;
  const pins = [];
  for (const d of match.deaths) {
    if (d?.hero !== heroId || !Number.isFinite(d.t)) continue;
    const i = Math.max(0, Math.min(hero.pos.length - 1, Math.floor(d.t) - t0)), p = hero.pos[i];
    if (!Array.isArray(p)) continue;
    pins.push({ x: p[0], y: p[1], flip: dire, t: d.t, killer: typeof d.killer === "string" ? d.killer : null });
  }
  return pins;
}

/**
 * Merge selected matches. `items`: [{ key, patch, heroId, match }]. An item whose own hero is null is skipped
 * and reported (unknown stays unknown). Refuses to blend patches. Result never mutates its inputs.
 */
export function mergeMatches(items, cal, { n = DEFAULT_GRID, flip = DEFAULT_FLIP } = {}) {
  const guard = checkSinglePatch((items ?? []).map(i => i?.patch));
  if (!guard.ok) return { ok: false, reason: guard.reason, patches: guard.patches };
  const used = [], skipped = [], pins = [], samples = [];
  for (const item of items) {
    const sampled = item.heroId ? heroSamples(item.match, item.heroId) : null;
    if (!sampled) { skipped.push({ key: item.key, reason: item.heroId ? "hero_not_in_match" : "own_hero_unknown" }); continue; }
    for (const s of sampled.samples) samples.push(s);
    for (const p of heroDeathPins(item.match, item.heroId)) pins.push({ ...p, key: item.key });
    used.push(item.key);
  }
  // Flip only the Dire samples (own base to one corner); Radiant samples stay put.
  const grid = binSamples(samples.map(s => ({ x: s.x, y: s.y, flip: flip && s.flip === true })), cal, n, false);
  const placedPins = [];
  let pinsOutside = 0;
  for (const p of pins) {
    const cell = cellOf(p.x, p.y, cal, n, flip && p.flip);
    if (!cell) { pinsOutside++; continue; }
    placedPins.push({ key: p.key, t: p.t, killer: p.killer, cell });
  }
  return {
    ok: true, patch: guard.patch, n, flip, counts: grid.counts, inside: grid.inside, outside: grid.outside,
    pins: placedPins, pinsOutside, used, skipped,
    source: { positions: POSITION_SOURCE, deaths: DEATH_PIN_SOURCE },
  };
}
