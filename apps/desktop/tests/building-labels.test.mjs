import assert from "node:assert/strict";
import test from "node:test";
import { buildingLabel, isSeekableBuildingTime, sortBuildingsByDestroyedAt } from "../src/analytics/buildingLabels.mjs";

test("building ids resolve to lane, tier, barracks, Ancient, and filler labels", () => {
  assert.equal(buildingLabel("dota_goodguys_tower2_bot"), "ป้อม T2 · เลนล่าง");
  assert.equal(buildingLabel("dota_goodguys_tower3_mid"), "ป้อม T3 · เลนกลาง");
  assert.equal(buildingLabel("good_rax_melee_mid"), "Barracks ประชิด · เลนกลาง");
  assert.equal(buildingLabel("bad_rax_range_bot"), "Barracks ระยะไกล · เลนล่าง");
  assert.equal(buildingLabel("dota_goodguys_fort"), "Ancient (ป้อมหลัก)");
  assert.equal(buildingLabel("good_filler"), "อาคารเสริม");
});

test("Dire T1 top tower uses the Dota tier name", () => {
  assert.equal(buildingLabel("dota_badguys_tower1_top"), "ป้อม T1 · เลนบน");
});

test("tower4 without a lane keeps the unknown lane mark", () => {
  assert.equal(buildingLabel("dota_badguys_tower4"), "ป้อม T4 · —");
});

test("unknown buildings keep their raw id and mark the readable label unknown", () => {
  assert.equal(buildingLabel("dota_goodguys_tower9_side"), "dota_goodguys_tower9_side · —");
  assert.equal(buildingLabel(null), "—");
});

test("destroyed buildings sort by time with missing times last and unseekable", () => {
  const buildings = [
    { name: "later", destroyed_at_s: 240 },
    { name: "missing" },
    { name: "first", destroyed_at_s: 0 },
    { name: "same-time-a", destroyed_at_s: 120 },
    { name: "same-time-b", destroyed_at_s: 120 },
    { name: "invalid", destroyed_at_s: Number.NaN },
  ];

  assert.deepEqual(sortBuildingsByDestroyedAt(buildings).map(({ name }) => name), [
    "first", "same-time-a", "same-time-b", "later", "missing", "invalid",
  ]);
  assert.equal(isSeekableBuildingTime(undefined), false);
  assert.equal(isSeekableBuildingTime(Number.NaN), false);
  assert.equal(isSeekableBuildingTime(0), true);
});
