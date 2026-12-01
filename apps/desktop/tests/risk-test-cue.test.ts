import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { riskTestCueCopy } from "../src/copy.ts";
import { parseRiskTestCueStatus, riskTestCueToggleAllowed } from "../src/riskTestCueModel.ts";
import { SETTINGS_SECTIONS } from "../src/settings/settingsModel.ts";

const status = { schema_version: "1.0.0", enabled: true, available: true, clip_id: "lab-fable-risk_alert" };

test("status parses strictly and the switch follows availability", () => {
  assert.deepEqual(parseRiskTestCueStatus(status), { enabled: true, available: true, clipId: "lab-fable-risk_alert" });
  for (const bad of [null, [], "x", { ...status, schema_version: "2.0.0" }, { ...status, enabled: "yes" },
    { ...status, extra: 1 }, { ...status, clip_id: "../x" }, { schema_version: "1.0.0", enabled: true }]) {
    assert.equal(parseRiskTestCueStatus(bad), null);
  }
  assert.equal(riskTestCueToggleAllowed(null), false);
  assert.equal(riskTestCueToggleAllowed({ enabled: false, available: false, clipId: "a" }), false);
  assert.equal(riskTestCueToggleAllowed({ enabled: true, available: false, clipId: "a" }), true, "off is always allowed");
  assert.equal(riskTestCueToggleAllowed({ enabled: false, available: true, clipId: "a" }), true);
});

test("the label is marked as a test, based on enemy count, and not the gank detector", () => {
  const th = riskTestCueCopy("th");
  assert.match(th.title, /ทดสอบ/u);
  assert.match(th.title, /จำนวนศัตรู/u);
  assert.match(th.help, /ไม่ใช่ตัวตรวจจับแกงค์/u);
  assert.match(th.title, /2 คนขึ้นไป/u);
  assert.match(th.enable, /อย่างน้อย 2 คน/u);
  assert.match(th.help, /คนเดียวจะไม่มีเสียง/u);
  assert.equal(th.badge, "ทดสอบ");
  const en = riskTestCueCopy("en");
  assert.match(en.title, /^Test:/u);
  assert.match(en.title, /enemy count/u);
  assert.match(en.help, /not the gank detector/u);
  assert.match(en.title, /2\+ enemies/u);
  assert.match(en.enable, /2 or more enemies vanish from the map together/u);
  assert.match(en.help, /one missing enemy makes no sound/u);
  for (const text of [th.enable, en.enable]) assert.doesNotMatch(text, /gank|แกงค์|ETA/iu);
});

test("the setting sits in Alerts & objectives once and is wired to the host commands", () => {
  const section = SETTINGS_SECTIONS.find((entry) => entry.id === "alerts-objectives");
  assert.ok(section?.controlIds.includes("riskTestCue"));
  assert.ok(section?.componentIds.includes("riskTestCue"));
  const objectiveSettings = readFileSync(new URL("../src/ObjectiveSettings.tsx", import.meta.url), "utf8");
  assert.equal((objectiveSettings.match(/<RiskTestCueSetting\b/g) ?? []).length, 1);
  const setting = readFileSync(new URL("../src/settings/RiskTestCueSetting.tsx", import.meta.url), "utf8");
  assert.match(setting, /"risk_test_cue_status"/);
  assert.match(setting, /"risk_test_cue_set"/);
});
