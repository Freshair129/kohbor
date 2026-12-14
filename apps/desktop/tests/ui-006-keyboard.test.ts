import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { dialogKeyAction, escapeStep } from "../src/shared/dialogModel.ts";

const source = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const stripCss = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, "");
const dialog = source("../src/shared/Dialog.tsx");
const panel = source("../src/live/MinimapPanel.tsx");

/** Simulates the dialog's Escape handling with the same pure rules the component uses. */
function pressEscape(state: { inline: boolean; surface: boolean; focus: string }) {
  if (!state.surface || dialogKeyAction("Escape", false) !== "close") return state;
  return escapeStep(state.inline) === "collapse-inline"
    ? { ...state, inline: false }
    : { inline: false, surface: false, focus: "opener" };
}

test("AC-UI-006 order: the first Escape collapses inline detail, the second closes the surface and restores focus", () => {
  let state = { inline: true, surface: true, focus: "inside" };
  state = pressEscape(state);
  assert.deepEqual(state, { inline: false, surface: true, focus: "inside" });
  state = pressEscape(state);
  assert.deepEqual(state, { inline: false, surface: false, focus: "opener" });
  assert.deepEqual(pressEscape(state), state, "a third Escape does nothing on the page");
});

test("without inline detail one Escape closes the surface", () => {
  assert.equal(escapeStep(false), "close-surface");
  assert.deepEqual(pressEscape({ inline: false, surface: true, focus: "inside" }), { inline: false, surface: false, focus: "opener" });
});

test("the shared dialog applies the ordered Escape and still restores focus to its opener", () => {
  assert.match(dialog, /escapeStep\(inlineRef\.current\.open\) === "collapse-inline"\) \{[^}]*inlineRef\.current\.collapse\?\.\(\)/);
  assert.match(dialog, /\} else \{[^}]*closeRef\.current\(\)/);
  assert.match(dialog, /open: inlineOpen === true && onCollapseInline !== undefined/, "no collapse callback means no inline layer");
  assert.match(dialog, /opener\?\.isConnected\) opener\.focus\(\)/);
  assert.match(dialog, /inlineOpen=\{inlineOpen\} onCollapseInline=\{onCollapseInline\}/);
});

test("Live crop dialog: an armed 'mark map wrong' confirmation is the inline layer Escape collapses first", () => {
  assert.match(panel, /<DialogButton label=\{text\.cropSettings\}[^>]*\n?\s*inlineOpen=\{armedUntil !== null\} onCollapseInline=\{\(\) => setArmedUntil\(null\)\}>/);
});

test("Live controls have meaningful names: icon-only crop buttons carry aria-labels", () => {
  for (const name of ["cropLeft", "cropRight", "cropUp", "cropDown", "growCrop", "shrinkCrop"]) {
    assert.match(panel, new RegExp(`aria-label=\\{text\\.${name}\\}`));
  }
  assert.match(panel, /role="group" aria-label=\{text\.cropControls\}/);
});

test("focus is visible on every page control, including the Live page and dialogs", () => {
  const styles = stripCss(source("../src/styles.css"));
  assert.match(styles, /(^|\n):focus-visible\s*\{[^}]*outline:\s*2px solid var\(--accent\)/);
  assert.match(stripCss(source("../src/live/live.css")), /\.live-tab :is\(button, select, summary\):focus-visible\s*\{[^}]*outline/);
  assert.match(stripCss(source("../src/shared/dialog.css")), /\.dialog-close:focus-visible\s*\{[^}]*outline/);
  for (const css of [styles, stripCss(source("../src/live/live.css")), stripCss(source("../src/shared/dialog.css"))]) {
    assert.doesNotMatch(css, /:focus(-visible)?\s*\{[^}]*outline:\s*(none|0)\b/, "no rule removes the focus outline");
  }
});

test("overlay and HUD never take keyboard focus from the game", () => {
  for (const file of ["../src/OverlayStage.tsx", "../src/HudStage.tsx", "../src/OverlayChip.tsx", "../src/EventBanner.tsx",
    "../src/ObjectiveAlert.tsx", "../src/live/RiskStrip.tsx", "../src/live/DangerMeter.tsx", "../src/live/EnemySeen.tsx"]) {
    const text = source(file);
    assert.doesNotMatch(text, /<button|<input|<select|<textarea|<a\s/, `${file} has no interactive element`);
    assert.doesNotMatch(text, /tabIndex=\{?["']?[0-9]/, `${file} adds nothing to the tab order`);
    assert.doesNotMatch(text, /onKey(Down|Up|Press)|addEventListener\(\s*["']key/, `${file} handles no keys, Escape included`);
    assert.doesNotMatch(text, /\.focus\(/, `${file} never moves focus`);
  }
  for (const host of ["../src-tauri/src/overlay.rs", "../src-tauri/src/hud.rs"]) {
    const rust = source(host);
    assert.match(rust, /focusable: false,/);
    assert.match(rust, /focused: false,/);
    assert.match(rust, /ignore_cursor_events: true,/);
  }
});

test("timers are not announced every tick: no live region on countdown or risk widgets", () => {
  for (const file of ["../src/live/MapCountdowns.tsx", "../src/live/DangerMeter.tsx", "../src/live/EnemySeen.tsx", "../src/live/RiskStrip.tsx"]) {
    assert.doesNotMatch(source(file), /aria-live="(polite|assertive)"|role="timer"/, file);
  }
  assert.match(source("../src/HudStage.tsx"), /aria-live="off"/);
});
