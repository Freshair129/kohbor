import assert from "node:assert/strict";
import test from "node:test";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { heroMapIconId } from "../src/live/heroMapIcon.ts";

test("hero map icon ids accept only exact internal hero names", () => {
  for (const ok of ["npc_dota_hero_axe", "npc_dota_hero_nevermore", "npc_dota_hero_skeleton_king"]) assert.equal(heroMapIconId(ok), ok);
  for (const bad of ["axe", "npc_dota_hero_", "npc_dota_hero_Axe", "npc_dota_hero_../x", "npc_dota_neutral_kobold", "npc_dota_hero_a b", "", null, undefined]) {
    assert.equal(heroMapIconId(bad), null, String(bad));
  }
});
