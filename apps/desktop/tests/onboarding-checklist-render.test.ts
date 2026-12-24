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
const note = await loadTsx("../src/onboarding/ModeNote.tsx", ["ModeNote"], { "../copy": { onboardingCopy } });
const { SetupChecklist } = await loadTsx("../src/onboarding/SetupChecklist.tsx", ["SetupChecklist"], {
  "../copy": { onboardingCopy, reason },
  "./setupChecklistModel": checklistModel,
  "./ModeNote": note,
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
  assert.match(html, /Install the GSI file<span class="setup-sr">: Done<\/span>/);
  assert.doesNotMatch(html, /aria-modal/);
});

test("a lost host shows em dashes, never a step", () => {
  const html = render("unknown", "hostlost");
  assert.equal(html.match(/>—</g)?.length, 3);
  assert.doesNotMatch(html, /aria-current/);
});

test("compact is one bar with the step, its action and Open", () => {
  const html = render(2, "closed", { compact: true });
  assert.match(html, /data-compact="true"/);
  assert.doesNotMatch(html, /setup-check-body/);
  assert.ok(html.includes(en.closed.start) && html.includes(en.checklist.open));
});

test("the unread note sits above step 2, folds the step list and offers Start Dota 2 once", () => {
  const html = render(2, "closed", { noteSeen: false });
  assert.ok(html.includes("Next: step 2 of 3"));
  assert.ok(html.indexOf(en.mode.title) < html.indexOf(en.closed.title));
  assert.equal(html.split(`>${en.mode.start}<`).length - 1, 1);
  assert.doesNotMatch(html, /autofocus/);
});

test("with Dota 2 already open the note shows without Start Dota 2", () => {
  const html = render(2, "running", { noteSeen: false });
  assert.ok(html.includes(en.mode.title));
  assert.doesNotMatch(html, /Start Dota 2/);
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
