import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { parseOwnSnapshot } from "../src/ownSnapshot.ts";

// The fixture is built from a real payload of the 2026-12-01 capture (identifiers removed).
const fixture = () => JSON.parse(readFileSync(new URL("../../../fixtures/own-observed-fresh.json", import.meta.url), "utf8"));

test("a 2.3.0 snapshot keeps the observed block with its per-field availability", () => {
  const parsed = parseOwnSnapshot(fixture());
  assert.ok(parsed);
  assert.equal(parsed.schema_version, "2.3.0");
  const observed = parsed.observed;
  assert.ok(observed);
  assert.deepEqual(observed.hero.xp, { value: 16469, availability: "fresh" });
  assert.deepEqual(observed.hero.xpos, { value: -288, availability: "fresh" });
  assert.equal(observed.hero.talents.length, 8);
  assert.equal(observed.hero.talents[1]?.value, true);
  assert.deepEqual(observed.hero.permanent_buffs.value?.[1], { modifier: "modifier_pudge_innate_graft_flesh", stack_count: 12 });
  assert.deepEqual(observed.player.kill_list.value, [{ victim_id: 0, count: 3 }, { victim_id: 1, count: 4 }, { victim_id: 4, count: 2 }]);
  assert.equal(observed.map.win_team.value, "none");
  assert.equal(observed.abilities.value?.[5]?.charges, 45);
  assert.equal(observed.items.value?.find(item => item.key === "preserved_neutral7")?.empty, true);
  assert.equal(JSON.stringify(parsed).includes("accountid"), false);
});

test("a null or absent observed block means unknown, not zero", () => {
  const withNull = fixture(); withNull.observed = null;
  assert.equal(parseOwnSnapshot(withNull)?.observed, null);
  const absent = fixture(); delete absent.observed;
  assert.equal(Object.hasOwn(parseOwnSnapshot(absent) ?? {}, "observed"), false);
});

test("unknown observed fields stay unknown and are not turned into values", () => {
  const input = fixture();
  input.observed.hero.xp = { value: null, availability: "unknown" };
  const parsed = parseOwnSnapshot(input);
  assert.deepEqual(parsed?.observed?.hero.xp, { value: null, availability: "unknown" });
});

test("malformed observed blocks reject the whole snapshot", () => {
  const mutations: Array<(s: any) => void> = [
    s => { s.observed.hero.xp = { value: -1, availability: "fresh" }; },
    s => { s.observed.hero.xp = { value: 5, availability: "stale" }; },
    s => { s.observed.hero.talents.pop(); },
    s => { s.observed.hero.stunned = { value: "no", availability: "fresh" }; },
    s => { s.observed.map.win_team = { value: "purple", availability: "fresh" }; },
    s => { s.observed.extra = {}; },
    s => { delete s.observed.player; },
    s => { s.observed.player.kill_list = { value: [{ victim_id: 99, count: 1 }], availability: "fresh" }; },
    s => { s.observed.items = { value: [{ key: "slot3 ", empty: false, item_level: 1, purchaser: 6, max_cooldown: 0 }], availability: "fresh" }; },
    s => { s.observed.hero.xp = { value: null, availability: "fresh" }; },
    s => { s.schema_version = "2.2.0"; },
  ];
  for (const [index, mutate] of mutations.entries()) {
    const input = fixture(); mutate(input);
    assert.equal(parseOwnSnapshot(input), null, `mutation ${index} should be rejected`);
  }
});

test("a snapshot without current data cannot carry observed values", () => {
  const input = fixture();
  input.availability = "unknown"; input.own = null; input.source.age_ms = null; input.source.sequence = null;
  assert.equal(parseOwnSnapshot(input), null);
});
