// Evidence class: SYN (synthetic points). Proves binning, flip, patch refusal and pin source only;
// says nothing about how real maps look or about calibration accuracy.
import assert from "node:assert/strict";
import { test } from "node:test";
import {
  binSamples, blurGrid, cellOf, checkSinglePatch, heroDeathPins, heroSamples, mergeMatches,
  DEATH_PIN_SOURCE, DEFAULT_FLIP,
} from "../src/replay/heatmapMerge.mjs";

// Map 1000 px, world (0,0) at pixel (500,500), 20 world units per ... a = 0.05 px/unit, y inverted.
const CAL = { size: 1000, a: 0.05, b: 500, c: -0.05, d: 500 };
const N = 10;

function match(heroes: unknown[], deaths: unknown[] = []) { return { t0: 0, heroes, deaths }; }
function hero(id: string, team: 2 | 3, pos: number[][], alive: number[]) { return { id, team, pos, alive }; }

test("cell_of_maps_known_points_to_expected_cells", () => {
  assert.deepEqual(cellOf(0, 0, CAL, N), [5, 5]);
  assert.deepEqual(cellOf(-9999, 9999, CAL, N), [0, 0]); // x min edge, y inverted: top-left
  assert.deepEqual(cellOf(-10000, 10000, CAL, N), [0, 0]);
  assert.equal(cellOf(10001, 0, CAL, N), null); // outside image on the right
  assert.equal(cellOf(Number.NaN, 0, CAL, N), null);
  assert.equal(cellOf(0, 0, null, N), null);
});

test("bin_samples_counts_cells_and_reports_outside", () => {
  const out = binSamples([{ x: 0, y: 0 }, { x: 0, y: 0 }, { x: 2000, y: 0 }, { x: 99999, y: 0 }], CAL, N);
  assert.equal(out.inside, 3);
  assert.equal(out.outside, 1);
  assert.equal(out.counts[5 * N + 5], 2);
  assert.equal(out.counts[5 * N + 6], 1); // x = 2000 -> pixel 600 -> cell 6
});

test("flip_mirrors_cell_through_map_centre", () => {
  const p = { x: -4000, y: 2000 }; // pixel (300, 400) -> cell (3, 4)
  assert.deepEqual(cellOf(p.x, p.y, CAL, N, false), [3, 4]);
  assert.deepEqual(cellOf(p.x, p.y, CAL, N, true), [6, 5]);
  const plain = binSamples([p], CAL, N, false), flipped = binSamples([p], CAL, N, true);
  assert.equal(plain.counts[4 * N + 3], 1);
  assert.equal(flipped.counts[5 * N + 6], 1);
});

test("per_sample_flip_applies_only_to_flagged_samples", () => {
  const out = binSamples([{ x: -4000, y: 2000, flip: true }, { x: -4000, y: 2000 }], CAL, N, false);
  assert.equal(out.counts[5 * N + 6], 1);
  assert.equal(out.counts[4 * N + 3], 1);
});

test("flip_is_off_by_default", () => { assert.equal(DEFAULT_FLIP, false); });

test("blur_grid_is_pure_symmetric_and_scales_mass_by_kernel_size", () => {
  const n = 21, counts = new Float32Array(n * n); counts[10 * n + 10] = 1;
  const before = Float32Array.from(counts);
  const blurred = blurGrid(counts, n, 2, 2);
  assert.deepEqual(counts, before);
  // Unnormalised 5-wide box, 2 passes, 2 axes: mass multiplies by 5^4 away from the edges.
  assert.equal(blurred.reduce((a, b) => a + b, 0), 625);
  assert.equal(blurred[10 * n + 11], blurred[10 * n + 9]);
  assert.equal(blurred[11 * n + 10], blurred[9 * n + 10]);
  assert.ok(blurred[10 * n + 10] > blurred[10 * n + 12]);
});

test("check_single_patch_refuses_mixed_empty_and_unknown", () => {
  assert.deepEqual(checkSinglePatch(["7.42", "7.42"]), { ok: true, patch: "7.42" });
  assert.deepEqual(checkSinglePatch(["7.42", "7.41f"]), { ok: false, reason: "mixed_patch", patches: ["7.41f", "7.42"] });
  assert.deepEqual(checkSinglePatch([]), { ok: false, reason: "empty", patches: [] });
  assert.equal(checkSinglePatch(["7.42", null]).ok, false);
  assert.equal((checkSinglePatch(["7.42", null]) as { reason: string }).reason, "unknown_patch");
});

test("hero_samples_use_alive_seconds_only", () => {
  const m = match([hero("npc_dota_hero_a", 2, [[0, 0], [0, 0], [100, 0]], [1, 0, 1])]);
  const s = heroSamples(m, "npc_dota_hero_a")!;
  assert.equal(s.samples.length, 2);
  assert.equal(s.team, 2);
  assert.equal(heroSamples(m, "npc_dota_hero_zzz"), null);
});

test("death_pins_come_from_match_deaths_at_floor_second", () => {
  const m = match(
    [hero("npc_dota_hero_a", 3, [[0, 0], [-4000, 2000], [0, 0]], [1, 1, 0])],
    [{ t: 1.6, hero: "npc_dota_hero_a", killer: "npc_dota_hero_b" }, { t: 1, hero: "npc_dota_hero_b", killer: null }],
  );
  const pins = heroDeathPins(m, "npc_dota_hero_a");
  assert.equal(pins.length, 1);
  assert.deepEqual([pins[0]!.x, pins[0]!.y, pins[0]!.flip, pins[0]!.killer], [-4000, 2000, true, "npc_dota_hero_b"]);
  assert.match(DEATH_PIN_SOURCE, /deaths/);
});

test("merge_refuses_mixed_patches_without_blending", () => {
  const a = { key: "1", patch: "7.42", heroId: "npc_dota_hero_a", match: match([hero("npc_dota_hero_a", 2, [[0, 0]], [1])]) };
  const b = { key: "2", patch: "7.41f", heroId: "npc_dota_hero_a", match: match([hero("npc_dota_hero_a", 2, [[0, 0]], [1])]) };
  const r = mergeMatches([a, b], CAL, { n: N });
  assert.equal(r.ok, false);
  assert.equal((r as { reason: string }).reason, "mixed_patch");
});

test("merge_n_matches_gives_n_times_samples_and_pins_and_skips_unknown_hero", () => {
  const mk = (key: string, team: 2 | 3, own: string | null) => ({
    key, patch: "7.42", heroId: own,
    match: match([hero("npc_dota_hero_a", team, [[0, 0], [0, 0]], [1, 1])], [{ t: 1, hero: "npc_dota_hero_a", killer: null }]),
  });
  const r = mergeMatches([mk("1", 2, "npc_dota_hero_a"), mk("2", 2, "npc_dota_hero_a"), mk("3", 2, "npc_dota_hero_a"), mk("4", 2, null)], CAL, { n: N });
  assert.ok(r.ok);
  if (!r.ok) return;
  assert.equal(r.inside, 6); // 3 matches x 2 alive seconds
  assert.equal(r.counts[5 * N + 5], 6);
  assert.equal(r.pins.length, 3);
  assert.deepEqual(r.used, ["1", "2", "3"]);
  assert.deepEqual(r.skipped, [{ key: "4", reason: "own_hero_unknown" }]);
});

test("merge_flip_sends_dire_start_to_radiant_corner_cell_only_when_on", () => {
  // Radiant base is bottom-left (world -7000,-7000 -> pixel 150,850 -> cell 1,8); Dire mirrored (7000,7000 -> 850,150 -> cell 8,1).
  const radiant = { key: "r", patch: "7.42", heroId: "npc_dota_hero_a", match: match([hero("npc_dota_hero_a", 2, [[-7000, -7000]], [1])]) };
  const dire = { key: "d", patch: "7.42", heroId: "npc_dota_hero_a", match: match([hero("npc_dota_hero_a", 3, [[7000, 7000]], [1])]) };
  const off = mergeMatches([radiant, dire], CAL, { n: N });
  const on = mergeMatches([radiant, dire], CAL, { n: N, flip: true });
  assert.ok(off.ok && on.ok);
  if (!off.ok || !on.ok) return;
  assert.equal(off.counts[8 * N + 1], 1); assert.equal(off.counts[1 * N + 8], 1);
  assert.equal(on.counts[8 * N + 1], 2); assert.equal(on.counts[1 * N + 8], 0);
});
