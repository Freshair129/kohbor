// Evidence class: synthetic. Renderer policy model only; no Tauri, Windows or live-match evidence.
import test from "node:test";
import assert from "node:assert/strict";
import { cellBadge, cellTitle, estimateMarker, estimateSuffix, clickAction, contextAction, estimatedUltimateLevel, formatTimer, levelNote, nextLevel, timerCell, tableSourceNote, timerSourceNote, ultBadge } from "../src/enemyTimersModel.mjs";

test("HG-style estimate defaults to level one without per-minute Kohbor observations", () => {
  assert.equal(estimatedUltimateLevel(600), 1);
  assert.equal(estimatedUltimateLevel(null), null);
});

test("unknown cooldown stays disabled and running time uses mm:ss", () => {
  assert.equal(timerCell({ cooldown: null, timer: null }).enabled, false);
  assert.equal(formatTimer(95), "95");
  assert.equal(timerCell({ cooldown: 95, timer: { remaining_s: 30, state: "running" } }).label, "30");
});

test("expiry is estimated-ready, never observed-ready", () => {
  const cell = timerCell({ cooldown: 95, timer: { remaining_s: 0, state: "estimated_ready" } });
  assert.equal(cell.label, "คาดว่าพร้อม");
  assert.notEqual(cell.label, "พร้อมแล้ว");
});

const idle = timerCell({ cooldown: 95, timer: null });
const running = timerCell({ cooldown: 95, timer: { remaining_s: 30, state: "running" } });
const ready = timerCell({ cooldown: 95, timer: { remaining_s: 0, state: "estimated_ready" } });
const unknown = timerCell({ cooldown: null, timer: null });

test("a guessed ult level is never shown as a number", () => {
  assert.equal(ultBadge(1, "default"), "L?");
  assert.equal(ultBadge(1, undefined), "L?");
  assert.equal(ultBadge(2, "scoreboard"), "L2");
  assert.equal(ultBadge(3, "manual"), "L3");
  assert.equal(levelNote(1, "default"), "ระดับไม่ทราบ (ประเมิน)");
  assert.match(levelNote(2, "scoreboard"), /ประเมิน/);
  assert.doesNotMatch(levelNote(3, "manual"), /ประเมิน/);
});

test("left click starts only idle or expired timers; a running timer ignores it", () => {
  assert.equal(clickAction(idle), "start");
  assert.equal(clickAction(ready), "start");
  assert.equal(clickAction(running), "none");
  assert.equal(clickAction(unknown), "none");
});

test("right click cancels timers; on an idle ult it cycles the level", () => {
  assert.equal(contextAction({ kind: "ult", cell: running }), "reset");
  assert.equal(contextAction({ kind: "bkb", cell: running }), "reset");
  assert.equal(contextAction({ kind: "ult", cell: ready }), "reset");
  assert.equal(contextAction({ kind: "ult", cell: idle }), "cycle-level");
  assert.equal(contextAction({ kind: "bkb", cell: idle }), "none");
  assert.equal(contextAction({ kind: "ult", cell: unknown }), "none");
  assert.deepEqual([1, 2, 3].map(nextLevel), [2, 3, 1]);
});

test("titles document the gestures and the badge text stays short", () => {
  assert.match(cellTitle({ kind: "ult", cell: idle, level: 1, source: "default" }), /คลิกซ้าย: เริ่มนับ.*คลิกขวา: เปลี่ยนระดับ/);
  assert.match(cellTitle({ kind: "bkb", cell: running, level: 1, source: "default" }), /คลิกขวา: ยกเลิก/);
  assert.doesNotMatch(cellTitle({ kind: "bkb", cell: running, level: 1, source: "default" }), /คลิกซ้าย/);
  assert.equal(cellBadge({ kind: "ult", cell: ready, level: 1, source: "default" }), "✓พร้อม");
  assert.equal(cellBadge({ kind: "ult", cell: idle, level: 1, source: "default" }), "L?");
  assert.equal(cellBadge({ kind: "bkb", cell: idle, level: 1, source: "default" }), "");
  assert.equal(cellBadge({ kind: "ult", cell: running, level: 1, source: "default" }), "30");
});

test("an estimated cooldown table labels every cell title; an exact one adds nothing", () => {
  const exact = cellTitle({ kind: "ult", cell: idle, level: 2, source: "manual" });
  assert.equal(cellTitle({ kind: "ult", cell: idle, level: 2, source: "manual", estimatedFromBuild: null }), exact);
  for (const cell of [idle, running, ready, unknown]) {
    assert.ok(cellTitle({ kind: "bkb", cell, level: 1, source: "default", estimatedFromBuild: 7022 }).endsWith(" · ประเมินจากบิลด์ 7022"));
  }
  assert.equal(cellTitle({ kind: "ult", cell: idle, level: 2, source: "manual", estimatedFromBuild: 7022 }), `${exact} · ประเมินจากบิลด์ 7022`);
  assert.equal(estimateSuffix(undefined), "");
  assert.equal(estimateSuffix("7022"), "");
});

test("a table delivery supplied is named in every cell title; bundled and unknown sources add nothing", () => {
  const plain = cellTitle({ kind: "ult", cell: idle, level: 2, source: "manual" });
  for (const source of ["bundled", "estimated", null, undefined, "other"]) {
    assert.equal(cellTitle({ kind: "ult", cell: idle, level: 2, source: "manual", tableSource: source }), plain);
  }
  assert.equal(tableSourceNote("delivered"), " · ตารางที่ดาวน์โหลดแล้ว");
  assert.equal(tableSourceNote("cached"), " · ตารางที่ดาวน์โหลดไว้ก่อนหน้า");
  for (const cell of [idle, running, ready, unknown]) {
    assert.ok(cellTitle({ kind: "bkb", cell, level: 1, source: "default", tableSource: "delivered" }).endsWith(" · ตารางที่ดาวน์โหลดแล้ว"));
  }
  // An estimate and a source note do not hide each other.
  assert.equal(cellTitle({ kind: "ult", cell: idle, level: 2, source: "manual", estimatedFromBuild: 7022, tableSource: "cached" }), `${plain} · ประเมินจากบิลด์ 7022 · ตารางที่ดาวน์โหลดไว้ก่อนหน้า`);
});

test("the estimate marker needs the flag and a numeric table build", () => {
  assert.deepEqual(estimateMarker({ estimated: true, tableBuild: 7022, installedBuild: 7023 }), { glyph: "≈", title: "ตารางคูลดาวน์ประเมินจากบิลด์ 7022, ติดตั้ง 7023" });
  assert.equal(estimateMarker({ estimated: true, tableBuild: 7022 }).title, "ตารางคูลดาวน์ประเมินจากบิลด์ 7022");
  assert.equal(estimateMarker({ estimated: false, tableBuild: 7022, installedBuild: 7022 }), null);
  assert.equal(estimateMarker({ estimated: true, tableBuild: null }), null);
  assert.equal(estimateMarker({}), null);
});

test("an unknown enemy hero renders a flat column with a '?' marker and a Thai label", async () => {
  const { slotPresentation } = await import("../src/enemyTimersModel.mjs");
  assert.deepEqual(slotPresentation({ slot: 2, heroId: null }), { known: false, className: "enemy-timer-slot is-empty", label: "ศัตรู 3 ไม่ทราบฮีโร่", marker: "?" });
  assert.equal(slotPresentation({ slot: 0, heroId: "" }).known, false);
  assert.deepEqual(slotPresentation({ slot: 4, heroId: "npc_dota_hero_bex" }), { known: true, className: "enemy-timer-slot", label: "ศัตรู 5", marker: null });
  // An unknown slot carries no cooldowns, so any cell drawn for it would be disabled and inert.
  const cell = timerCell({ cooldown: null, timer: null });
  assert.equal(clickAction(cell), "none");
  assert.equal(contextAction({ kind: "ult", cell }), "none");
});

test("reported timer titles label the user report as an estimate and unknown sources stay silent", () => {
  const note = timerSourceNote("user_reported");
  assert.ok(note.length > 0, "a user-reported timer needs a source note");
  assert.match(note, /[\u0E00-\u0E7F]/u, "the source note is Thai");
  assert.match(note, /รายงาน/u);
  assert.match(note, /ประเมิน/u);
  assert.doesNotMatch(note, /สังเกต|observed/i);

  for (const source of ["tap", undefined, "observed", 7]) {
    assert.equal(timerSourceNote(source), "", `unknown timer source ${String(source)} stays silent`);
  }

  const reportInput = {
    kind: "bkb",
    cell: running,
    level: 1,
    source: "default",
    estimatedFromBuild: null,
    timerSource: "user_reported",
  };
  const originalTitle = cellTitle({
    kind: "bkb",
    cell: running,
    level: 1,
    source: "default",
    estimatedFromBuild: null,
  });
  assert.ok(cellTitle(reportInput).endsWith(note), "reported title ends with the source note");
  assert.equal(
    cellTitle({ ...reportInput, timerSource: "tap" }),
    originalTitle,
    "tap source does not change the existing title"
  );
  assert.equal(cellTitle({ ...reportInput, timerSource: undefined }), originalTitle);
});
