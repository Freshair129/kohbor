import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { onboardingCopy, reason } from "../src/copy.ts";
import type { LockScreen } from "../src/onboarding/onboardingModel.ts";
import { loadTsx } from "./onboarding-tsx.mjs";

// Synthetic only: a rendered string is not WebView2 or screen-reader evidence.
const lockModel = await import("../src/onboarding/setupLockModel.ts");
const exitMotion = await import("../src/onboarding/exitMotion.ts");
const presence = await loadTsx("../src/onboarding/Presence.tsx", ["Presence"], { "./exitMotion": exitMotion });
const stepper = await loadTsx("../src/onboarding/Stepper.tsx", ["Stepper"], {});
const checklistModel = await import("../src/onboarding/setupChecklistModel.ts");
const { SetupLock, SetupLockBody } = await loadTsx("../src/onboarding/SetupLock.tsx", ["SetupLock", "SetupLockBody"], {
  "../copy": { onboardingCopy, reason },
  "./setupLockModel": lockModel,
  "./Stepper": stepper,
  "./Presence": presence,
  "./exitMotion": exitMotion,
  "./setupChecklistModel": checklistModel,
}) as { SetupLock: React.ComponentType<Record<string, unknown>>; SetupLockBody: React.ComponentType<Record<string, unknown>> };

const SCREENS: LockScreen[] = ["welcome", "resume", "busy", "notfound", "nosteam", "multiple", "write", "port", "secret", "conflict", "escape"];
const noop = () => {};
const body = (screen: LockScreen, locale: "th" | "en" = "en") => renderToStaticMarkup(React.createElement(SetupLockBody, {
  locale, screen, failure: null, onInstall: noop, onLeave: noop, send: noop, onReport: noop, onLocale: noop, localeDisabled: false,
}));

test("the step is a named modal dialog with its own marker", () => {
  const html = renderToStaticMarkup(React.createElement(SetupLock, {
    locale: "en", screen: "welcome", failure: null, onInstall: noop, onLeave: noop, send: noop, onLocale: noop,
    localeDisabled: false, renderSupport: () => null,
  }));
  assert.match(html, /role="dialog" aria-modal="true" aria-labelledby="setup-lock-title" data-setup-lock=""/);
  assert.match(html, /<h2 id="setup-lock-title" tabindex="-1">Connect Kohbor to Dota 2<\/h2>/);
});

test("every screen has one heading, a way out, the language switch and the report", () => {
  for (const locale of ["th", "en"] as const) {
    for (const screen of SCREENS) {
      const html = body(screen, locale);
      assert.equal(html.match(/<h2/g)?.length, 1, screen);
      assert.match(html, /<select aria-label="ภาษา \/ Language"/, screen);
      assert.ok(html.includes(onboardingCopy[locale].secret.report), `${screen} report`);
      // Busy is the only screen with nothing to press.
      const enabled = html.match(/<button(?![^>]*disabled)/g)?.length ?? 0;
      assert.equal(enabled > 0, screen !== "busy", screen);
      assert.doesNotMatch(html, /folder…|Close app|เลือกโฟลเดอร์/, screen);
    }
  }
});

test("problems are alerts, busy is a status", () => {
  for (const screen of ["notfound", "nosteam", "multiple", "write", "port", "secret", "conflict"] as const) {
    assert.match(body(screen), /role="alert"/, screen);
  }
  assert.match(body("busy"), /role="status"/);
  assert.doesNotMatch(body("welcome"), /role="(alert|status)"/);
});

test("the app keeps the lock last inside the page and holds the health offer for it", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /blocked=\{[^}]*onboarding\.holdsOffers\}/);
  assert.match(app, /view\.kind === "lock" && \(\s*<SetupLock/);
  assert.doesNotMatch(app, /GsiFirstRun/);
});

test("the mock harness exposes not_configured GSI without any native setup", () => {
  const harness = readFileSync(new URL("../src/mock/harness.tsx", import.meta.url), "utf8");
  assert.match(harness, /get\("mockGsi"\) === "not_configured"/);
  assert.match(harness, /status\.intake\.state = "not_configured"/);
  assert.match(harness, /if \(command === "gsi_setup_facts"\) return mockGsiSetupFacts\(\)/);
});
