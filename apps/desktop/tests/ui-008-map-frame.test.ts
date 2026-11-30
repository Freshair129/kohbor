import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const model = await import("../src/live/mapFrameModel.ts");
const state = await import("../src/live/state.ts");
const copyModule = await import("../src/live/copy.ts");
const await_copy = (locale: "en" | "th") => copyModule.liveCopy(locale);

const source = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const panel = source("../src/live/MinimapPanel.tsx");
const stage = source("../src/live/MinimapStage.tsx");
const css = source("../src/live/minimapStage.css").replace(/\/\*[\s\S]*?\*\//g, "");

const riskState = (visible: number | null, events: string[] = [], admitted = false) => ({
  meter: 1, gsi_source: true, vision_source: visible !== null, visible, baseline: visible, events, admitted_alert: admitted,
});
const live = { phase: "live", paused: false, hasFrame: true, frameAgeMs: 30, locale: "en" } as const;
const view = (lastVisionEvent: string | null, visible: number | null = 3, admitted = false) => ({
  state: riskState(visible, lastVisionEvent ? [lastVisionEvent] : [], admitted), lastVisionEvent,
}) as never;

test("AC-UI-008 / DEC-RISK-DETAIL: only an admitted risk alert makes the frame and banner critical", () => {
  const frame = model.deriveMapFrame({ ...live, risk: view("risk_alert", 3, true) });
  assert.equal(frame.threat, "critical");
  assert.equal(frame.banner, "Enemies missing as a group");
  assert.equal(frame.stale, false);
  const th = model.deriveMapFrame({ ...live, locale: "th", risk: view(null, 3, true) });
  assert.equal(th.threat, "critical");
  assert.equal(th.banner, "ศัตรูหายเป็นกลุ่ม");
});

test("DEC-RISK-DETAIL: the anonymous-count risk_alert is a notice, never critical", () => {
  const frame = model.deriveMapFrame({ ...live, risk: view("risk_alert") });
  assert.equal(frame.threat, "notice");
  assert.equal(frame.banner, "Enemies missing as a group (experimental)");
});

test("DEC-RISK-DETAIL gate B: no gank or retreat wording and no ETA in any warning text", () => {
  for (const locale of ["en", "th"] as const) {
    const copy = await_copy(locale);
    for (const text of [copy.admittedAlert, ...Object.values(copy.visionEvent)]) {
      assert.doesNotMatch(text as string, /gank|แกงค์|เก็ง|ถอย|coming for you|ETA|\d+\s*(s|วิ)/i, text as string);
    }
  }
});

test("AC-UI-008: a revision clears the critical state in the same admission", () => {
  // The host clears admitted_alert on the correction tick; the revision itself is no threat.
  const frame = model.deriveMapFrame({ ...live, risk: view("risk_revision", 3, false) });
  assert.equal(frame.threat, "none");
  assert.equal(frame.banner, null);
});

test("AC-UI-008: expiry clears the anonymous notice (the read model drops the event after its lifetime)", () => {
  assert.equal(state.expireVisionEvent("risk_alert", 1_000, 1_000 + state.VISION_EVENT_MS), "risk_alert");
  const expired = state.expireVisionEvent("risk_alert", 1_000, 1_001 + state.VISION_EVENT_MS);
  assert.equal(expired, null);
  assert.equal(model.deriveMapFrame({ ...live, risk: view(expired) }).threat, "none");
});

test("DEC-RISK-DETAIL: the risk payload parser reads admitted_alert, defaults it to false and rejects a non-boolean", () => {
  const base = { meter: 1, gsi_source: true, vision_source: true, visible: 3, baseline: 3, events: [] };
  assert.equal(state.parseRiskState(base)?.admitted_alert, false);
  assert.equal(state.parseRiskState({ ...base, admitted_alert: true })?.admitted_alert, true);
  assert.equal(state.parseRiskState({ ...base, admitted_alert: "yes" }), null);
  const gated = state.captureGatedRiskView(state.parseRiskState({ ...base, admitted_alert: true }), null, null);
  assert.equal(gated.state?.admitted_alert, false, "a map that is not live keeps no admitted alert");
});

test("enemy-missing is a labelled notice on the frame, not a critical warning", () => {
  const frame = model.deriveMapFrame({ ...live, locale: "th", risk: view("enemy_missing") });
  assert.equal(frame.threat, "notice");
  assert.equal(frame.banner, "ศัตรูหายจากแผนที่ (ทดลอง)");
});

test("AC-UI-008: stale capture dims and labels the map and keeps no threat or live state", () => {
  const stale = model.deriveMapFrame({ ...live, phase: "stale", frameAgeMs: 2400, risk: view("risk_alert", 3, true) });
  assert.deepEqual(stale, { threat: "none", banner: null, stale: true, staleLabel: "Stale picture · 2400 ms" });
  const unknownAge = model.deriveMapFrame({ ...live, phase: "coverage_unavailable", frameAgeMs: null, risk: view("risk_alert") });
  assert.equal(unknownAge.stale, true);
  assert.equal(unknownAge.staleLabel, "Stale", "an unknown age is not shown as a number");
  const paused = model.deriveMapFrame({ ...live, paused: true, risk: view("enemy_missing") });
  assert.equal(paused.threat, "none");
  assert.equal(paused.stale, true);
});

test("with no mounted picture the frame claims neither stale nor live; the stage placeholder speaks", () => {
  const frame = model.deriveMapFrame({ ...live, phase: "lost", hasFrame: false, risk: null });
  assert.deepEqual(frame, { threat: "none", banner: null, stale: false, staleLabel: null });
});

test("unknown risk under live capture is no threat and no all-clear banner", () => {
  const frame = model.deriveMapFrame({ ...live, risk: null });
  assert.equal(frame.threat, "none");
  assert.equal(frame.banner, null);
});

test("a new anonymous sighting is marked once, only between two known live counts", () => {
  let s = model.createSightingState();
  s = model.reduceSighting(s, 2, true, 0);
  assert.equal(s.mark, null, "unknown to known is not a new sighting");
  s = model.reduceSighting(s, 3, true, 100);
  assert.deepEqual(s.mark, { id: 1, added: 1, at: 100 });
  s = model.reduceSighting(s, 3, true, 200);
  assert.equal(s.mark?.id, 1, "an unchanged count never re-marks");
  s = model.reduceSighting(s, 2, true, 300);
  assert.equal(s.mark?.id, 1, "a drop is not a sighting");
  s = model.reduceSighting(s, 4, true, 400);
  assert.deepEqual(s.mark, { id: 2, added: 2, at: 400 });
});

test("the sighting mark expires after its lifetime and is never repeated", () => {
  let s = model.reduceSighting(model.reduceSighting(model.createSightingState(), 1, true, 0), 2, true, 10);
  assert.equal(model.visibleSightingMark(s, 10 + model.SIGHTING_MARK_MS)?.id, 1);
  assert.equal(model.visibleSightingMark(s, 11 + model.SIGHTING_MARK_MS), null);
  s = model.reduceSighting(s, 2, true, 20 + model.SIGHTING_MARK_MS);
  assert.equal(s.mark, null);
});

test("capture loss drops the mark and forgets the count; unknown never becomes 0", () => {
  let s = model.reduceSighting(model.reduceSighting(model.createSightingState(), 1, true, 0), 3, true, 10);
  s = model.reduceSighting(s, 3, false, 20);
  assert.deepEqual({ lastVisible: s.lastVisible, mark: s.mark }, { lastVisible: null, mark: null });
  s = model.reduceSighting(s, 5, true, 30);
  assert.equal(s.mark, null, "the first count after a gap is not a new sighting");
  s = model.reduceSighting(s, null, true, 40);
  assert.equal(s.lastVisible, null);
});

test("the panel binds the frame model to the stage and renders labelled banner, stale label and mark", () => {
  assert.match(panel, /deriveMapFrame\(/);
  assert.match(panel, /useSightingMark\(displayedRisk\?\.state \?\? null, captureLive && !userInvalidated\)/);
  assert.match(panel, /threat=\{mapFrame\.threat\} stale=\{mapFrame\.stale\}/);
  assert.match(panel, /className="live-map-threat-banner"[^>]*role=\{mapFrame\.threat === "critical" \? "alert" : "status"\}/);
  assert.match(panel, /className="live-map-stale-label" role="status"/);
  assert.match(panel, /sightingMark && !mapFrame\.stale/);
  assert.match(stage, /data-threat=\{threat\} data-stale=\{stale\}/);
});

test("routine updates never flash or pulse: the UI-008 styles are static and use existing tokens", () => {
  const rules = css.split("\n").filter((line) => /data-threat|data-stale|live-map-(threat-banner|stale-label|sighting-mark)/.test(line));
  assert.ok(rules.length >= 6);
  for (const rule of rules) {
    assert.doesNotMatch(rule, /animation|transition|@keyframes/);
    assert.doesNotMatch(rule, /#[0-9a-f]{3,8}\b/i, "no new colour literals while DEC-VISUALS is open");
  }
  assert.match(css, /\[data-threat="critical"\][^{]*\{[^}]*var\(--critical\)/);
  assert.match(css, /\[data-stale="true"\][^{]*\{[^}]*var\(--stale\)/);
});
