import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { guestAccountPort } from "../src/account/accountView.ts";
import { reduceAccountMenu } from "../src/account/menuModel.ts";
import { accountFlyoutItems } from "../src/shell/accountFlyoutModel.ts";
import {
  DEFAULT_SHELL_DESTINATION,
  deriveHeaderState,
  nextShellDestination,
  navigationItemState,
  SHELL_NAV_ITEMS,
  statusLineModel,
} from "../src/shell/state.ts";

test("the two-rail navigation keeps the agreed destinations and one active item", () => {
  assert.deepEqual(SHELL_NAV_ITEMS.map((item) => item.id), [
    "overview", "live", "packs", "insights", "gamedata", "store", "status", "logs", "support", "settings",
  ]);
  assert.equal(SHELL_NAV_ITEMS.findIndex((item) => item.id === "gamedata"), SHELL_NAV_ITEMS.findIndex((item) => item.id === "insights") + 1);
  assert.equal(DEFAULT_SHELL_DESTINATION, "live");
  assert.deepEqual(navigationItemState("live", DEFAULT_SHELL_DESTINATION), { ariaCurrent: "page", tabIndex: 0 });
  assert.deepEqual(navigationItemState("overview", DEFAULT_SHELL_DESTINATION), { ariaCurrent: undefined, tabIndex: -1 });
  assert.deepEqual(navigationItemState("overview", "overview"), { ariaCurrent: "page", tabIndex: 0 });
  assert.deepEqual(navigationItemState("live", "account"), { ariaCurrent: undefined, tabIndex: 0 });
  assert.deepEqual(navigationItemState("overview", "account"), { ariaCurrent: undefined, tabIndex: -1 });
});

test("vertical rail keyboard navigation wraps and supports Home and End", () => {
  assert.equal(nextShellDestination("overview", "ArrowDown"), "live");
  assert.equal(nextShellDestination("overview", "ArrowUp"), "settings");
  assert.equal(nextShellDestination("packs", "Home"), "overview");
  assert.equal(nextShellDestination("packs", "End"), "settings");
  assert.equal(nextShellDestination("packs", "Enter"), null);
});

test("Analytics is a single destination without a Replay subview", () => {
  assert.equal(SHELL_NAV_ITEMS.some((item) => item.id === "replay"), false);
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(app, /insightsViews|ReplayPanel locale/);
});

test("status line maps live GSI, phase, age and capture values and routes setup to Status", () => {
  const model = statusLineModel({
    labels: {
      gsi: "GSI",
      gamePhase: "ระยะเกม",
      gameAge: "ข้อมูลเกม",
      capture: "จับภาพ",
      minimapRecording: "เปิดบันทึกภาพมินิแมป (Lab)",
      gsiSetup: "ตั้งค่า GSI",
    },
    gsi: { label: "กำลังรับข้อมูล", tone: "fresh" },
    phase: { label: "กำลังเล่น", tone: "fresh" },
    gameAge: "1.2 วิ",
    capture: { label: "ภาพสด · ทำงาน", tone: "fresh" },
    minimapRecording: true,
    deck: { label: "แสดงสถานะ", tone: "fresh", reason: "ข้อมูลจากสถานะปัจจุบัน" },
    setupAvailable: true,
    hostLost: false,
    dotaRunning: true,
  });

  assert.deepEqual(model.items, [
    { id: "gsi", label: "GSI · กำลังรับข้อมูล", tone: "fresh" },
    { id: "phase", label: "ระยะเกม: กำลังเล่น", tone: "fresh" },
    { id: "age", label: "ข้อมูลเกม: 1.2 วิ", tone: "unknown" },
    { id: "capture", label: "จับภาพ · ภาพสด · ทำงาน", tone: "fresh" },
    { id: "recording", label: "เปิดบันทึกภาพมินิแมป (Lab)", tone: "warn" },
    { id: "deck", label: "แสดงสถานะ", tone: "fresh", detail: "ข้อมูลจากสถานะปัจจุบัน" },
  ]);
  assert.deepEqual(model.setupAction, { label: "ตั้งค่า GSI", destination: "status" });
  assert.equal(model.hostLost, false);
});

test("the account flyout contains available account actions without hidden social items", () => {
  const actions = accountFlyoutItems(guestAccountPort.get());
  assert.deepEqual(actions, ["account", "settings"]);
  assert.equal(actions.some((action) => ["friends", "notifications", "party", "add"].includes(action)), false);
  const opened = reduceAccountMenu({ open: false, index: 0 }, "toggle", actions.length).state;
  assert.deepEqual(opened, { open: true, index: 0 });
  assert.deepEqual(reduceAccountMenu(opened, "ArrowDown", actions.length).state, { open: true, index: 1 });
  assert.deepEqual(reduceAccountMenu(opened, "Escape", actions.length), { state: { open: false, index: 0 }, returnFocus: true });
});

test("header state remains explicitly unknown before GSI and capture data arrive", () => {
  assert.deepEqual(deriveHeaderState(null, null, false), {
    readiness: { label: "—", tone: "unknown" },
    gameAge: "—",
    capture: { label: "—", tone: "unknown" },
  });
});

const closedChipInput = {
  labels: { gsi: "GSI", gamePhase: "ระยะเกม", gameAge: "ข้อมูลเกม", capture: "จับภาพ", minimapRecording: "เปิดบันทึกภาพมินิแมป (Lab)", gsiSetup: "ตั้งค่า GSI" },
  gsi: { label: "รอข้อมูล", tone: "unknown" as const },
  phase: { label: "—", tone: "unknown" as const },
  gameAge: "—",
  capture: { label: "—", tone: "unknown" as const },
  minimapRecording: false,
  deck: { label: "รอเกม", tone: "unknown" as const, reason: "—" },
  setupAvailable: true,
  hostLost: false,
  dotaRunning: false as boolean | null,
};
const chipIds = (input: Parameters<typeof statusLineModel>[0]) => statusLineModel(input).items.map((item) => item.id);

test("UI-002: Dota 2 closed hides phase, age, capture and deck chips but keeps GSI and the setup button", () => {
  const model = statusLineModel(closedChipInput);
  assert.deepEqual(model.items.map((item) => item.id), ["gsi"]);
  assert.deepEqual(model.setupAction, { label: "ตั้งค่า GSI", destination: "status" });
  assert.equal(statusLineModel({ ...closedChipInput, setupAvailable: false }).setupAction, null);
});

test("UI-002: the Lab recording chip stays while Dota 2 is closed", () => {
  assert.deepEqual(chipIds({ ...closedChipInput, minimapRecording: true }), ["gsi", "recording"]);
});

test("UI-002: unknown Dota 2 state or a lost host shows every chip", () => {
  const all = ["gsi", "phase", "age", "capture", "deck"];
  assert.deepEqual(chipIds({ ...closedChipInput, dotaRunning: null }), all);
  assert.deepEqual(chipIds({ ...closedChipInput, dotaRunning: false, hostLost: true }), all);
  assert.deepEqual(chipIds({ ...closedChipInput, dotaRunning: null, hostLost: true }), all);
});

test("UI-002: chips return as soon as Dota 2 runs", () => {
  assert.deepEqual(chipIds({ ...closedChipInput, dotaRunning: true }), ["gsi", "phase", "age", "capture", "deck"]);
});

test("UI-002: App passes dota_running (launch_pending stays false-running) and Overview still hides the status line", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /dotaRunning: steamStatus\?\.dota_running \?\? null/);
  assert.match(app, /activePage !== "overview" && <StatusLine/);
});
