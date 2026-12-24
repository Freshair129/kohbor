import assert from "node:assert/strict";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { onboardingCopy, reason } from "../src/copy.ts";
import type { ChecklistScreen, ChecklistStep } from "../src/onboarding/onboardingModel.ts";
import { loadTsx } from "./onboarding-tsx.mjs";

// Checklist and display mode note. Synthetic only; layout and clipping are checked in the preview.
const checklistModel = await import("../src/onboarding/setupChecklistModel.ts");
const steamModel = await import("../src/steam/model.ts");
const stepper = await loadTsx("../src/onboarding/Stepper.tsx", ["Stepper"], {});
const exitMotion = await import("../src/onboarding/exitMotion.ts");
const presence = await loadTsx("../src/onboarding/Presence.tsx", ["Presence"], { "./exitMotion": exitMotion });
const note = await loadTsx("../src/onboarding/ModeNote.tsx", ["ModeNote"], { "../copy": { onboardingCopy } });
const { SetupChecklist } = await loadTsx("../src/onboarding/SetupChecklist.tsx", ["SetupChecklist"], {
  "../copy": { onboardingCopy, reason },
  "./setupChecklistModel": checklistModel,
  "./ModeNote": note,
  "./Stepper": stepper,
  "./Presence": presence,
  "./exitMotion": exitMotion,
  "../steam/model": steamModel,
}) as { SetupChecklist: React.ComponentType<Record<string, unknown>> };

const steam = { steam_running: true, dota_running: false, persona_name: null, gsi: "waiting", game_phase: "none", launch_pending: false, minimap_state: "not_running" };
const render = (step: ChecklistStep, screen: ChecklistScreen, more: Record<string, unknown> = {}) => renderToStaticMarkup(
  React.createElement(SetupChecklist, {
    locale: "en", step, screen, busy: false, failure: null, compact: false, noteSeen: true, steamStatus: steam,
    launch: { state: { pending: false, awaitingStatus: false }, controller: { launch: () => {} } },
    onInstall() {}, onHide() {}, onDone() {}, onReport() {}, onNoteSeen() {}, send() {}, ...more,
  }),
);
const en = onboardingCopy.en;

test("an aside with a current step, done in words, and no modal", () => {
  const html = render(2, "closed");
  assert.match(html, /<aside class="setup-checklist" data-open="true" aria-label="Get started">/);
  assert.match(html, /aria-current="step"/);
  assert.match(html, /Install GSI file<\/span><span class="setup-sr">: Done<\/span>/);
  assert.doesNotMatch(html, /aria-modal/);
});

test("a lost host shows em dashes, never a step", () => {
  const html = render("unknown", "hostlost");
  assert.equal(html.match(/>—</g)?.length, 4);
  assert.doesNotMatch(html, /aria-current/);
});

test("compact is one bar with the step, its action and Open", () => {
  const html = render(2, "closed", { compact: true });
  assert.match(html, /data-compact="true"/);
  assert.doesNotMatch(html, /setup-check-body/);
  assert.ok(html.includes(en.closed.start) && html.includes(en.checklist.open));
});

test("after install the step is Open Dota 2; the display mode note is not current yet", () => {
  const html = render(2, "closed", { noteSeen: false });
  assert.match(html, /aria-current="step"><span class="setup-step-mark" aria-hidden="true">2<\/span><span class="setup-step-label">Open Dota 2/);
  assert.ok(html.includes(en.closed.start) && html.includes(en.mode.link));
  assert.ok(!html.includes(en.mode.title) && !html.includes(`>${en.mode.continue}<`));
});

test("with Dota 2 seen running the display mode step is current and says it is set in the game", () => {
  const html = render(3, "waiting", { noteSeen: false });
  assert.match(html, /aria-current="step"><span class="setup-step-mark" aria-hidden="true">3<\/span><span class="setup-step-label">Set display mode in game/);
  assert.ok(html.includes(en.mode.title) && html.includes(en.mode.how.replace(">", "&gt;")) && html.includes(en.mode.minimap) && html.includes(`>${en.mode.continue}<`));
  assert.ok(!html.includes(en.waiting.title));
  assert.doesNotMatch(html, /autofocus/);
});

test("continuing marks the display mode read, never done, and data never waits for it", () => {
  const html = render(3, "waiting");
  assert.ok(html.includes(en.waiting.title));
  assert.match(html, /data-state="noted"><span class="setup-step-mark" aria-hidden="true">3<\/span>/);
  assert.ok(html.includes(en.checklist.state.noted));
  assert.deepEqual(checklistModel.stepperStates("done", true, false), ["done", "done", "noted", "done"]);
  assert.deepEqual(checklistModel.stepperStates("done", false, false), ["done", "done", "todo", "done"]);
  assert.deepEqual(checklistModel.stepperStates(3, false, true), ["done", "done", "current", "todo"]);
  const received = render("done", "received", { noteSeen: false });
  assert.ok(received.includes(en.received.done) && !received.includes(en.mode.title));
});

test("a rejected token or missing data is never hidden behind the display mode step", () => {
  for (const screen of ["rejected", "nodata"] as const) {
    const html = render(3, screen, { noteSeen: false });
    assert.ok(html.includes(en[screen].title) && !html.includes(en.mode.title), screen);
  }
});

test("compact offers Continue while the display mode step is current", () => {
  const html = render(3, "waiting", { compact: true, noteSeen: false });
  assert.ok(html.includes(`>${en.mode.continue}<`) && html.includes(en.checklist.open));
  assert.ok(!html.includes(en.waiting.noData));
});

test("a read note is a link; step 1 and the finished state have none", () => {
  for (const step of [2, 3] as const) {
    const html = render(step, step === 2 ? "closed" : "waiting");
    assert.ok(html.includes(en.mode.link));
    assert.ok(!html.includes(en.mode.title));
  }
  for (const [step, screen] of [[1, "install"], ["done", "received"]] as const) {
    assert.ok(!render(step, screen, { noteSeen: false }).includes(en.mode.link), screen);
  }
});

test("a narrow page compacts the checklist", () => {
  assert.equal(checklistModel.isCompact(318 + 899), true);
  assert.equal(checklistModel.isCompact(318 + 900), false);
  assert.deepEqual(["install", "conflict", "closed", "waiting"].map((s) => checklistModel.showsSetupAction(s as ChecklistScreen)), [true, true, true, false]);
});
