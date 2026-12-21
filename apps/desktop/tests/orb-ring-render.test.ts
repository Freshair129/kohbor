import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithOxc } from "vite";
import type { RingView } from "../src/orb/orbRing.ts";

const requireFromApp = createRequire(import.meta.url);
const { RING_WIDTH_PX } = await import("../src/orb/orbRing.ts");

async function loadVoiceRingMark() {
  const path = fileURLToPath(new URL("../src/orb/VoiceRingMark.tsx", import.meta.url));
  let source = "";
  try {
    source = readFileSync(path, "utf8").replace(/^import "\.\/voiceRingMark\.css";\s*$/m, "");
  } catch {
    return null;
  }
  const transformed = await transformWithOxc(source, path, { lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false } });
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_m, bindings: string, specifier: string) => {
      const props = bindings.split(",").map((binding) => binding.trim()).filter(Boolean).map((binding) => {
        const [imported, local] = binding.split(/\s+as\s+/);
        return local ? `${imported}: ${local}` : imported;
      }).join(", ");
      return `const { ${props} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/\bexport\s+function\s+(\w+)/g, "function $1")
    + "\nmodule.exports = { VoiceRingMark };";
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} as Record<string, unknown> };
  wrapped(mod.exports, (specifier: string) => requireFromApp(specifier), mod);
  return mod.exports.VoiceRingMark as React.ComponentType<{ view: RingView | null; discSize: number; scale?: number }>;
}

async function html(view: RingView | null, discSize = 52, scale?: number) {
  const VoiceRingMark = await loadVoiceRingMark();
  assert.equal(typeof VoiceRingMark, "function", "VoiceRingMark component should be exported");
  return renderToStaticMarkup(React.createElement(VoiceRingMark, scale === undefined ? { view, discSize } : { view, discSize, scale }));
}

function ringView(kind: RingView["kind"], motion: RingView["motion"] = "none", dim = false): RingView {
  return { kind, motion, dim, width_px: RING_WIDTH_PX };
}

test("null view renders no ring", async () => {
  assert.equal(await html(null), "");
});

test("each kind has its marker class and the fixed stroke width inside the disc", async () => {
  const cases = [
    ["solid", ringView("solid")],
    ["arc", ringView("arc", "rotate")],
    ["flash", ringView("flash", "flash_once")],
    ["thin_arc", ringView("thin_arc", "none", true)],
  ] as const;
  const widths = new Set<number>();
  for (const [kind, view] of cases) {
    const markup = await html(view);
    assert.match(markup, new RegExp(`orb-voice-ring--kind-${kind}`));
    if (kind === "flash") assert.match(markup, /orb-voice-ring--warning/);
    const width = markup.match(/stroke-width="(\d+(?:\.\d+)?)"/);
    assert.ok(width, `${kind} must include a stroke width`);
    widths.add(Number(width[1]));
    assert.match(markup, /width="46"/);
    assert.match(markup, /height="46"/);
  }
  assert.deepEqual([...widths], [RING_WIDTH_PX]);
});

test("the failed ring differs from the listening ring by shape alone, so reduced motion never leaves colour as the only cue", async () => {
  const failed = await html(ringView("flash", "none"));
  const listening = await html(ringView("solid", "none"));
  assert.match(failed, /stroke-dasharray="[^"]+"/);
  assert.doesNotMatch(listening, /stroke-dasharray/);
  const shape = (markup: string) => markup.match(/<(?:circle|path)\b[^>]*>/)?.[0].replace(/\sclass="[^"]*"/, "");
  assert.notEqual(shape(failed), shape(listening));
});

test("the ring keeps its on-screen width when the disc is scaled", async () => {
  for (const scale of [0.8, 0.9, 1]) {
    for (const view of [ringView("solid"), ringView("arc", "rotate"), ringView("flash", "flash_once"), ringView("thin_arc", "none", true)]) {
      const markup = await html(view, 52, scale);
      const width = Number(markup.match(/stroke-width="(\d+(?:\.\d+)?)"/)?.[1]);
      assert.ok(Math.abs(width * scale - RING_WIDTH_PX) < 0.01, `${view.kind} at scale ${scale}: ${width} * ${scale} should be ${RING_WIDTH_PX}`);
    }
  }
});

test("a missing, zero or non-finite scale falls back to the nominal width", async () => {
  for (const scale of [undefined, 0, -1, Number.NaN, Number.POSITIVE_INFINITY]) {
    const markup = await html(ringView("solid"), 52, scale as number | undefined);
    assert.match(markup, new RegExp(`stroke-width="${RING_WIDTH_PX}"`));
  }
});

test("dim view carries a dim marker", async () => {
  assert.match(await html(ringView("thin_arc", "none", true)), /orb-voice-ring--dim/);
});

test("motion values carry their own marker class", async () => {
  for (const motion of ["none", "rotate", "flash_once"] as const) {
    assert.match(await html(ringView("arc", motion)), new RegExp(`orb-voice-ring--motion-${motion}`));
  }
});

test("ring is hidden from accessibility and pointer input and has no focus or text", async () => {
  const markup = await html(ringView("arc", "rotate"));
  assert.match(markup, /aria-hidden="true"/);
  assert.match(markup, /pointer-events:\s*none/i);
  assert.doesNotMatch(markup, /\btabindex\s*=/i);
  assert.doesNotMatch(markup, /\b(?:title|aria-label)\s*=/i);
  assert.equal(markup.replace(/<[^>]+>/g, "").trim(), "");
});

test("ring CSS disables motion for reduced-motion users and never opts into pointer input", () => {
  const path = fileURLToPath(new URL("../src/orb/voiceRingMark.css", import.meta.url));
  let css = "";
  try {
    css = readFileSync(path, "utf8");
  } catch {
    // The assertions below report the missing reduced-motion rule.
  }
  assert.match(css, /@media\s*\(prefers-reduced-motion:\s*reduce\)/i);
  assert.doesNotMatch(css, /pointer-events\s*:\s*auto/i);
});

test("OrbStage hands the disc scale to the ring (source check)", () => {
  const stage = readFileSync(fileURLToPath(new URL("../src/orb/OrbStage.tsx", import.meta.url)), "utf8");
  assert.match(stage, /<VoiceRingMark[^>]*scale=\{cue\.scale\}/);
});

test("OrbStage clears the failed mark after the hold because the host sends no clearing signal (source check)", () => {
  const stage = readFileSync(fileURLToPath(new URL("../src/orb/OrbStage.tsx", import.meta.url)), "utf8");
  assert.match(stage, /FAILED_HOLD_MS/);
  assert.match(stage, /state === "failed" && current\.turn === turn \? null : current/);
});
