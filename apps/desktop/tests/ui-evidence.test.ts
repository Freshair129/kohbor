import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import {
  buildUiEvidenceSetPayload,
  deleteUiEvidenceRunConfirmation,
  parseUiEvidenceStatus,
  uiEvidencePanelView,
  UI_EVIDENCE_TRIGGER_FIELDS,
  type UiEvidenceStatus,
  type UiEvidenceTriggerSelections,
} from "../src/lab/uiEvidenceModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { buildReport, createReporter, type UiEvidenceReporter } from "../src/lab/uiEvidenceReporter.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { uiEvidenceChipModel } from "../src/shell/state.ts";

type SentReport = Parameters<Parameters<typeof createReporter>[0]["send"]>[0];

function harness(send: (report: SentReport) => Promise<void> | void = () => {}) {
  let time = 0;
  const frames: Array<() => void> = [];
  const reporter: UiEvidenceReporter = createReporter({
    send,
    now: () => time,
    raf: (callback) => frames.push(callback),
  });
  const frame = () => {
    const pending = frames.splice(0);
    for (const callback of pending) callback();
  };
  const twoFrames = () => { frame(); frame(); };
  return {
    reporter,
    setTime: (value: number) => { time = value; },
    frame,
    twoFrames,
    pendingFrames: () => frames.length,
  };
}

function reportStatus(overrides: {
  enabled?: boolean;
  configProblem?: string | null;
  environmentNotice?: string | null;
  runBudgetReached?: boolean;
  capReached?: boolean;
  service?: Record<string, unknown> | null;
} = {}): UiEvidenceStatus {
  const triggers = Object.fromEntries(UI_EVIDENCE_TRIGGER_FIELDS.map((field) => [field, field !== "interval"])) as UiEvidenceTriggerSelections;
  const value = {
    config: { enabled: overrides.enabled ?? false, triggers, intervalSeconds: 30 },
    effective: {
      enabled: overrides.enabled ?? false,
      source: "saved",
      environmentNotice: overrides.environmentNotice ?? null,
    },
    configProblem: overrides.configProblem ?? null,
    rendererReportsRejected: 0,
    rendererReportRejectionReason: null,
    service: overrides.service ?? null,
  };
  const parsed = parseUiEvidenceStatus(value);
  assert.ok(parsed, "the synthetic Lab status must satisfy the closed host shape");
  return parsed;
}

function serviceSnapshot(overrides: Record<string, unknown> = {}) {
  return {
    enabled: true,
    source: "saved_setting",
    environmentNotice: null,
    runId: "20261222T123456Z-uie-nosha-01234",
    setsSaved: 3,
    bytesThisRun: 1_500_000,
    totalBytes: 12_000_000,
    totalCapBytes: 1_000_000_000,
    skipCounts: { spacing: 2 },
    lastError: null,
    observerError: null,
    internalErrorCount: 0,
    lastSetTime: "2026-12-22T12:35:00.000Z",
    currentTopologyClass: "two_monitor_split",
    runBudgetReached: false,
    capReached: false,
    viewerStale: false,
    ...overrides,
  };
}

// The fixture is the host's reply: a Rust test in lab_ui_evidence/host.rs builds the same value, so a field or
// skip reason added on either side fails one of the two tests instead of silently blanking the Lab UI.
test("the status parser accepts the reply the host actually builds", () => {
  const reply = JSON.parse(readFileSync(new URL("./fixtures/lab-ui-evidence-status.json", import.meta.url), "utf8")) as unknown;
  const status = parseUiEvidenceStatus(reply);
  assert.ok(status, "the host reply must parse, or the chip and the screen reporter never start");
  assert.equal(status.service?.snapshot.observerError, "UI_EVIDENCE_OBSERVER_FAILED");
  assert.equal(status.service?.snapshot.skipCounts.no_capture, 1);
});

test("buildReport maps renderer state to closed enums, numbers and booleans only", () => {
  const report = buildReport({
    page: "live",
    field_kind: "field",
    idle_headline: "ready",
    layout_mode: "pinned",
    arrangement: "rows",
    card_form: "row",
    card_sections: ["name", "kda"],
    too_small: false,
    second_monitor_setting: "right",
    pinned_side: "right",
    popover: { open: true, slot: 4 },
    measured_box: { width: 1_280, height: 720 },
    viewport: { inner_width: 1_920, inner_height: 1_080, device_pixel_ratio: 1.5 },
    phase_seen: "live",
    host_lost: false,
    locale: "th",
  }, 12);
  assert.deepEqual(report, {
    report_seq: 12,
    page: "live",
    field_kind: "field",
    idle_headline: "ready",
    layout_mode: "pinned",
    arrangement: "rows",
    card_form: "row",
    card_sections: ["name", "kda"],
    too_small: false,
    second_monitor_setting: "right",
    pinned_side: "right",
    popover: { open: true, slot: 4 },
    measured_box: { width: 1_280, height: 720 },
    viewport: { inner_width: 1_920, inner_height: 1_080, device_pixel_ratio: 1.5 },
    phase_seen: "live",
    host_lost: false,
    locale: "th",
  });
  const unsafe = buildReport({
    page: "SENTINEL_PAGE_URL" as "live",
    idle_headline: "SENTINEL_CARD_TEXT" as "ready",
    measured_box: { width: 20_000, height: 700 },
    viewport: { inner_width: 1_280, inner_height: 720, device_pixel_ratio: 99 },
    popover: { open: true, slot: 100 },
    playerName: "SENTINEL_PLAYER_NAME",
  } as unknown as Parameters<typeof buildReport>[0]);
  assert.equal(unsafe.page, null);
  assert.equal(unsafe.idle_headline, null);
  assert.equal(unsafe.measured_box, null);
  assert.equal(unsafe.viewport, null);
  assert.equal(unsafe.popover, null);
  assert.doesNotMatch(JSON.stringify(unsafe), /SENTINEL_/);
});

test("reporter waits two animation frames and sends once for a changed state", () => {
  const sent: SentReport[] = [];
  const h = harness((report) => sent.push(report));
  h.reporter.update({ page: "live", layout_mode: "unmeasured" });
  h.reporter.setEnabled(true);
  assert.equal(h.pendingFrames(), 1);
  h.frame();
  assert.equal(sent.length, 0);
  h.frame();
  assert.equal(sent.length, 1);
  h.reporter.update({ page: "live" });
  h.twoFrames();
  assert.equal(sent.length, 1);
  h.reporter.update({ layout_mode: "field", arrangement: "columns", card_form: "row" });
  h.twoFrames();
  assert.equal(sent.length, 2);
});

test("reporter derives the three renderer trigger details from changed snapshots", () => {
  const idle: SentReport[] = [];
  const idleReporter = harness((report) => idle.push(report));
  idleReporter.reporter.update({ idle_headline: "ready", layout_mode: "idle" });
  idleReporter.reporter.setEnabled(true);
  idleReporter.twoFrames();
  idleReporter.reporter.update({ idle_headline: "host_lost" });
  idleReporter.twoFrames();
  assert.deepEqual(idle[1]?.trigger, { kind: "idle_headline_changed", from: "ready", to: "host_lost" });

  const layout: SentReport[] = [];
  const layoutReporter = harness((report) => layout.push(report));
  layoutReporter.reporter.update({ layout_mode: "field", arrangement: "columns", card_form: "row" });
  layoutReporter.reporter.setEnabled(true);
  layoutReporter.twoFrames();
  layoutReporter.reporter.update({ arrangement: "rows" });
  layoutReporter.twoFrames();
  assert.deepEqual(layout[1]?.trigger, { kind: "live_layout_changed", from: "field:columns:row", to: "field:rows:row" });

  const popovers: SentReport[] = [];
  const popoverReporter = harness((report) => popovers.push(report));
  popoverReporter.reporter.update({ popover: { open: false, slot: null } });
  popoverReporter.reporter.setEnabled(true);
  popoverReporter.twoFrames();
  popoverReporter.reporter.update({ popover: { open: true, slot: 4 } });
  popoverReporter.twoFrames();
  assert.deepEqual(popovers[1]?.trigger, { kind: "popover_opened", slot: 4 });
});

test("checking headline trigger waits five seconds and heartbeat uses the injected clock", () => {
  const sent: SentReport[] = [];
  const h = harness((report) => sent.push(report));
  h.reporter.update({ idle_headline: "ready", layout_mode: "idle" });
  h.reporter.setEnabled(true);
  h.twoFrames();
  h.reporter.update({ idle_headline: "checking" });
  h.twoFrames();
  assert.equal(sent.length, 2, "the state change is reported immediately");
  assert.equal(sent[1]?.trigger, undefined, "checking is not a trigger until it lasts five seconds");
  h.setTime(4_999);
  h.reporter.tick();
  h.twoFrames();
  assert.equal(sent.length, 2);
  h.setTime(5_000);
  h.reporter.tick();
  h.twoFrames();
  assert.deepEqual(sent[2]?.trigger, { kind: "idle_headline_changed", from: "ready", to: "checking" });
  h.setTime(10_000);
  h.reporter.tick();
  h.twoFrames();
  assert.equal(sent.length, 4, "a heartbeat is sent at five seconds after the last send");
  assert.equal(sent[3]?.trigger, undefined);
});

test("reporter suppresses a checking transition that returns to the same headline", () => {
  const sent: SentReport[] = [];
  const h = harness((report) => sent.push(report));
  h.reporter.update({ page: "live", idle_headline: "ready" });
  h.reporter.setEnabled(true);
  h.twoFrames();
  h.reporter.update({ idle_headline: "checking" });
  h.twoFrames();
  h.setTime(2_000);
  h.reporter.update({ idle_headline: "ready" });
  h.twoFrames();
  // Every field change is reported (the transient headline too), but a `checking` that did not last
  // five seconds never becomes a trigger.
  assert.equal(sent.length, 3);
  assert.equal(sent[1]?.idle_headline, "checking");
  assert.equal(sent[1]?.trigger, undefined);
  assert.equal(sent[2]?.idle_headline, "ready");
  assert.equal(sent[2]?.trigger, undefined);
});

test("reporter enforces five sends per second and drops send failures without throwing", async () => {
  const sent: SentReport[] = [];
  const h = harness((report) => sent.push(report));
  const pages = ["overview", "live", "packs", "insights", "gamedata", "store"] as const;
  h.reporter.update({ page: pages[0] });
  h.reporter.setEnabled(true);
  h.twoFrames();
  for (const page of pages.slice(1)) {
    h.reporter.update({ page });
    h.twoFrames();
  }
  assert.equal(sent.length, 5);
  assert.equal(h.reporter.stats().dropped, 1);

  const failing = harness(() => { throw new Error("SENTINEL_PLAYER_NAME"); });
  failing.reporter.update({ page: "live" });
  failing.reporter.setEnabled(true);
  assert.doesNotThrow(() => failing.twoFrames());
  assert.equal(failing.reporter.stats().errors, 1);
  const failingAsync = harness(async () => { throw new Error("SENTINEL_CARD_TEXT"); });
  failingAsync.reporter.update({ page: "live" });
  failingAsync.reporter.setEnabled(true);
  assert.doesNotThrow(() => failingAsync.twoFrames());
  await Promise.resolve();
  assert.equal(failingAsync.reporter.stats().errors, 1);
});

test("reporter never sends while the saved feature is off", () => {
  const sent: SentReport[] = [];
  const h = harness((report) => sent.push(report));
  h.reporter.update({ page: "live" });
  h.twoFrames();
  assert.equal(sent.length, 0);
  h.reporter.setEnabled(true);
  h.twoFrames();
  assert.equal(sent.length, 1);
});

test("reporter strips unexpected strings and values before deriving trigger details", () => {
  const sent: SentReport[] = [];
  const h = harness((report) => sent.push(report));
  h.reporter.update({ idle_headline: "ready", layout_mode: "field", arrangement: "columns", card_form: "row" });
  h.reporter.setEnabled(true);
  h.twoFrames();
  h.reporter.update({
    idle_headline: "SENTINEL_PLAYER_NAME" as "ready",
    layout_mode: "SENTINEL_PAGE_URL" as "field",
    arrangement: "SENTINEL_CARD_TEXT" as "rows",
    popover: { open: true, slot: 100 },
  });
  h.twoFrames();
  assert.equal(sent.length, 2);
  assert.equal(sent[1]?.trigger, undefined);
  assert.doesNotMatch(JSON.stringify(sent), /SENTINEL_/);
});

test("panel status mapping keeps disabled problems, environment notices, run budget and cap", () => {
  const disabled = reportStatus({ configProblem: "config_invalid" });
  const disabledView = uiEvidencePanelView(disabled, serviceSnapshot());
  assert.equal(disabledView.enabled, false);
  assert.equal(disabledView.configProblem, "config_invalid");
  assert.equal(disabledView.startProblemCode, null);
  assert.equal(disabledView.runId, "20261222T123456Z-uie-nosha-01234");
  assert.deepEqual(disabledView.skipCounts, { spacing: 2 });
  const unknownUsage = uiEvidencePanelView(disabled);
  assert.equal(unknownUsage.hasSnapshot, false);
  assert.equal(unknownUsage.totalBytes, null);
  assert.equal(unknownUsage.totalCapBytes, null);

  const serviceFailed = reportStatus({
    enabled: true,
    service: { snapshot: serviceSnapshot({ enabled: false }), evidenceRootName: "ui-evidence", viewerReady: false },
  });
  assert.equal(uiEvidencePanelView(serviceFailed).startProblemCode, "UI_EVIDENCE_START_FAILED");

  const limited = reportStatus({
    enabled: true,
    environmentNotice: "KOHBOR_LAB_UI_EVIDENCE=0 forces capture off",
    service: {
      snapshot: serviceSnapshot({ runBudgetReached: true, capReached: true }),
      evidenceRootName: "ui-evidence",
      viewerReady: true,
    },
  });
  const limitedView = uiEvidencePanelView(limited);
  assert.equal(limitedView.environmentNotice, "KOHBOR_LAB_UI_EVIDENCE=0 forces capture off");
  assert.equal(limitedView.runBudgetReached, true);
  assert.equal(limitedView.capReached, true);
  assert.equal(limitedView.topologyClass, "two_monitor_split");
});

test("interval payload rejects values below 30 seconds before a host call", () => {
  const triggers = Object.fromEntries(UI_EVIDENCE_TRIGGER_FIELDS.map((field) => [field, field !== "interval"])) as UiEvidenceTriggerSelections;
  assert.deepEqual(buildUiEvidenceSetPayload({ enabled: true, triggers, intervalSeconds: 29 }), {
    ok: false,
    error: "interval_below_minimum",
  });
  assert.deepEqual(buildUiEvidenceSetPayload({ enabled: true, triggers, intervalSeconds: 30 }), {
    ok: true,
    enabled: true,
    triggers: { ...triggers, intervalSeconds: 30 },
  });
  const panel = readFileSync(new URL("../src/lab/UiEvidencePanel.tsx", import.meta.url), "utf8");
  assert.ok(panel.indexOf("if (!payload.ok)") < panel.indexOf("labUiEvidenceSet(payload.enabled"));
});

test("delete confirmation names the selected run, set count and bytes; the panel has no delete-all", () => {
  const status = reportStatus({
    enabled: true,
    service: { snapshot: serviceSnapshot(), evidenceRootName: "ui-evidence", viewerReady: true },
  });
  const confirmation = deleteUiEvidenceRunConfirmation(status);
  assert.ok(confirmation?.includes("20261222T123456Z-uie-nosha-01234"));
  assert.ok(confirmation?.includes("3 ชุด"));
  assert.ok(confirmation?.includes("1.5 MB"));
  const panel = readFileSync(new URL("../src/lab/UiEvidencePanel.tsx", import.meta.url), "utf8");
  assert.match(panel, /window\.confirm\(confirmation\)/);
  assert.match(panel, /UI_EVIDENCE_RUN_ACTIVE/);
  assert.doesNotMatch(panel, /labUiEvidenceSet\(false/);
  assert.doesNotMatch(panel, /delete[-_ ]all/i);
});

test("state model adds the warning chip only while enabled and selects budget and cap variants", () => {
  const labels = {
    enabled: "active",
    runBudgetReached: "budget",
    capReached: "cap",
    startProblem: (code: string) => `problem:${code}`,
  };
  assert.equal(uiEvidenceChipModel({ enabled: false, runBudgetReached: false, capReached: false, startProblemCode: null }, labels), null);
  assert.equal(uiEvidenceChipModel({ enabled: true, runBudgetReached: false, capReached: false, startProblemCode: null }, labels)?.label, "active");
  assert.equal(uiEvidenceChipModel({ enabled: true, runBudgetReached: true, capReached: false, startProblemCode: null }, labels)?.label, "budget");
  assert.equal(uiEvidenceChipModel({ enabled: true, runBudgetReached: false, capReached: true, startProblemCode: null }, labels)?.label, "cap");
  assert.equal(uiEvidenceChipModel({ enabled: false, runBudgetReached: false, capReached: false, startProblemCode: "UI_EVIDENCE_START_FAILED" }, labels)?.label, "problem:UI_EVIDENCE_START_FAILED");
  // StatusLine only offers a generic trailing slot; the Lab chip module is passed in by App when the Lab bundle
  // loaded it, so the shared component carries no Lab code.
  const statusLine = readFileSync(new URL("../src/shell/StatusLine.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(statusLine, /uiEvidence|UiEvidence/);
  assert.match(statusLine, /\{trailingItem\}/);
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /trailingItem=\{LabUiEvidenceChip === null \? undefined :/);
  assert.match(app, /activePage === "overview" && LabUiEvidenceChip !== null/);
});

test("Lab panel, chip and reporter imports are behind the Lab bundle gate", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  const lab = readFileSync(new URL("../src/lab/Lab.tsx", import.meta.url), "utf8");
  const deck = readFileSync(new URL("../src/deck/Deck.tsx", import.meta.url), "utf8");
  const idle = readFileSync(new URL("../src/live/IdleBoardContainer.tsx", import.meta.url), "utf8");
  const secondMonitor = readFileSync(new URL("../src/live/SecondMonitorDeck.tsx", import.meta.url), "utf8");
  const chip = readFileSync(new URL("../src/lab/UiEvidenceChip.tsx", import.meta.url), "utf8");
  const reporter = readFileSync(new URL("../src/lab/uiEvidenceReporter.ts", import.meta.url), "utf8");
  const runtime = readFileSync(new URL("../src/lab/labRuntime.ts", import.meta.url), "utf8");
  assert.match(app, /const LAB_BUNDLE = import\.meta\.env\.DEV \|\| import\.meta\.env\.VITE_KOHBOR_LAB === "1"/);
  assert.match(app, /LAB_BUNDLE \? lazy\(\(\) => import\("\.\/lab\/Lab"\)/);
  assert.match(app, /LAB_BUNDLE \? lazy\(\(\) => import\("\.\/lab\/UiEvidenceChip"\)/);
  assert.match(lab, /import \{ UiEvidencePanel \} from "\.\/UiEvidencePanel"/);
  // Only App, behind its own build-time switch, loads the runtime; the components only call the no-op hook.
  const hook = readFileSync(new URL("../src/lab/labReportHook.ts", import.meta.url), "utf8");
  assert.doesNotMatch(hook, /labRuntime|import\.meta|@tauri-apps|from ["']react["']/);
  assert.match(app, /if \(LAB_BUNDLE\) markLabBundle\(\);/);
  const gate = app.indexOf("if (!LAB_BUNDLE) return;");
  assert.ok(gate >= 0 && app.indexOf('import("./lab/labRuntime")') > gate, "App loads the runtime only behind the Lab bundle gate");
  for (const source of [deck, idle, secondMonitor]) {
    assert.doesNotMatch(source, /labRuntime/);
    assert.match(source, /import \{ isLabBundle, reportLabSnapshot \} from "\.\.\/lab\/labReportHook"/);
    assert.ok(source.indexOf("if (!isLabBundle()) return;") >= 0 && source.indexOf("reportLabSnapshot(") >= 0);
  }
  assert.match(chip, /import \{[\s\S]*setUiEvidenceReporterEnabled[\s\S]*\} from "\.\/labRuntime"/);
  assert.doesNotMatch(reporter, /labRuntime|@tauri-apps|from ["']react["']/);
  assert.match(runtime, /send: labUiEvidenceReport/);
  assert.match(runtime, /invoke<void>\("lab_ui_evidence_report"/);
  assert.doesNotMatch(app + deck + idle + secondMonitor, /lab_ui_evidence_report/);
});
