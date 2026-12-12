import assert from "node:assert/strict";
import test from "node:test";
import { buildingLabel, isSeekableBuildingTime, sortBuildingsByDestroyedAt } from "../src/analytics/buildingLabels.mjs";

test("building ids resolve to lane, tier, barracks, Ancient, and filler labels", () => {
  assert.equal(buildingLabel("dota_goodguys_tower2_bot"), "ป้อมระดับ 2 · เลนล่าง");
  assert.equal(buildingLabel("dota_badguys_tower1_top"), "ป้อมระดับ 1 · เลนบน");
  assert.equal(buildingLabel("dota_goodguys_tower3_mid"), "ป้อมระดับ 3 · เลนกลาง");
  assert.equal(buildingLabel("good_rax_melee_mid"), "ค่ายทหารประชิด · เลนกลาง");
  assert.equal(buildingLabel("bad_rax_range_bot"), "ค่ายทหารระยะไกล · เลนล่าง");
  assert.equal(buildingLabel("dota_goodguys_fort"), "Ancient (ป้อมหลัก)");
  assert.equal(buildingLabel("good_filler"), "อาคารเสริม");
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
