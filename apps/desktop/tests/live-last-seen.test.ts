import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithOxc } from "vite";
import {
  LAST_SEEN_DEFAULT_ENABLED, LAST_SEEN_PREF_KEY, LAST_SEEN_RECEIVED_MAX_MS, ageText, deriveLastSeenMarks, lastSeenCopy,
  parseLastSeenReadModel, readLastSeenEnabled, shortNameChip, writeLastSeenEnabled,
  type LastSeenMark,
  // @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
} from "../src/live/lastSeenModel.ts";

const requireFromApp = createRequire(import.meta.url);
const src = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");

// ---- Loading the two presentational components (no Vite glob, no Tauri) ----
async function loadComponents() {
  const path = fileURLToPath(new URL("../src/live/LastSeenMarks.tsx", import.meta.url));
  const source = readFileSync(path, "utf8").replace(/^import "\.\/[\w-]+\.css";\s*$/gm, "");
  const transformed = await transformWithOxc(source, path, { lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false } });
  const model = await import("../src/live/lastSeenModel.ts");
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_m, bindings: string, specifier: string) => {
      const properties = bindings.split(",").map(binding => {
        const [imported, local] = binding.trim().split(/\s+as\s+/);
        return local ? `${imported}: ${local}` : imported;
      }).join(", ");
      return `const { ${properties} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/\bexport\s+function\s+(\w+)/g, "function $1")
    + "\nmodule.exports = { LastSeenMarks, LastSeenLegend };";
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} as Record<string, unknown> };
  const heroIconStub = { useHeroMapIcon: (unitname: string) => (globalThis as { __heroIcons?: Record<string, string> }).__heroIcons?.[unitname] ?? null };
  wrapped(mod.exports, (specifier: string) => specifier === "./lastSeenModel" ? model : specifier === "./heroMapIcon" ? heroIconStub : requireFromApp(specifier), mod);
  return mod.exports as { LastSeenMarks: React.ComponentType<Record<string, unknown>>; LastSeenLegend: React.ComponentType<Record<string, unknown>> };
}

const mark = (unitname: string, over: Partial<LastSeenMark> = {}): LastSeenMark =>
  ({ unitname, x: 0.25, y: 0.5, age_s: 12, fade: 0, ambiguous: false, ...over });
const readModel = (marks: unknown[], over: Record<string, unknown> = {}) => ({
  schema_version: 1, availability: "fresh", game_clock_s: 600,
  calibration: { id: "dota-overview-1024-patch-7.42-build-6997", patch: "7.42", map_build: "6997", verified: false }, marks, ...over,
});
const portraits = (known: string[]) => (unitname: string) => known.includes(unitname) ? `/icons/${unitname}.png` : null;

// ---- Read model parsing ----
test("the host read model is parsed strictly and anything unexpected draws nothing", () => {
  const ok = parseLastSeenReadModel(readModel([mark("npc_dota_hero_axe")]));
  assert.ok(ok);
  assert.equal(ok.marks[0]?.age_s, 12);
  const bad: unknown[] = [
    null, [], { ...readModel([]), schema_version: 2 }, { ...readModel([]), extra: 1 }, readModel([], { availability: "live" }),
    readModel([], { game_clock_s: 1.5 }),
    readModel([{ ...mark("npc_dota_hero_axe"), extra: true }]),
    readModel([mark("npc_dota_hero_axe", { age_s: 60 })]), readModel([mark("npc_dota_hero_axe", { age_s: -1 })]),
    readModel([mark("npc_dota_hero_axe", { age_s: 2.5 })]), readModel([mark("npc_dota_hero_axe", { x: 1.2 })]),
    readModel([mark("npc_dota_hero_axe", { y: -0.1 })]), readModel([mark("npc_dota_hero_axe", { fade: 3 as 0 })]),
    readModel([mark("npc_dota_creep_goodguys_melee")]), readModel([mark("npc_dota_hero_Axe")]),
    readModel([mark("npc_dota_hero_axe"), mark("npc_dota_hero_axe")]),
    readModel(["a", "b", "c", "d", "e", "f"].map(n => mark(`npc_dota_hero_${n}`))),
    readModel([], { calibration: { id: "x" } }),
  ];
  for (const value of bad) assert.equal(parseLastSeenReadModel(value), null, JSON.stringify(value).slice(0, 80));
  assert.ok(parseLastSeenReadModel(readModel([], { availability: "clock_untrusted", game_clock_s: null, calibration: null })));
});

// ---- Marks to draw ----
const received = (marks: LastSeenMark[], availability = "fresh", receivedAtMs = 10_000) => ({
  model: parseLastSeenReadModel(readModel(marks, { availability, ...(availability === "fresh" ? {} : { game_clock_s: null }) }))!,
  receivedAtMs,
});

test("a mark shows its game-second age with the Thai unit and an accessible name", () => {
  const views = deriveLastSeenMarks({ enabled: true, received: received([mark("npc_dota_hero_antimage", { age_s: 12 })]), nowMs: 10_500,
    portrait: portraits([]) }, "th");
  assert.equal(views.length, 1);
  assert.equal(views[0]!.ageText, "12 วิ");
  assert.equal(ageText(7, "en"), "7 s");
  assert.equal(views[0]!.left, "25%");
  assert.equal(views[0]!.top, "50%");
  assert.match(views[0]!.label, /Anti-Mage/);
  assert.match(views[0]!.label, /12 วิ/);
});

test("nothing is drawn when the setting is off, the host data is not fresh, or the read model is old", () => {
  const live = received([mark("npc_dota_hero_axe")]);
  const draw = (over: Record<string, unknown>) => deriveLastSeenMarks({ enabled: true, received: live, nowMs: 10_100, portrait: portraits([]), ...over } as never, "th");
  assert.equal(draw({}).length, 1);
  assert.equal(draw({ enabled: false }).length, 0, "setting off clears at once");
  assert.equal(draw({ received: null }).length, 0);
  for (const availability of ["setting_off", "not_in_progress", "stale_source", "own_team_unknown", "clock_untrusted", "minimap_unknown"])
    assert.equal(draw({ received: received([], availability) }).length, 0, availability);
  assert.equal(draw({ nowMs: 10_000 + LAST_SEEN_RECEIVED_MAX_MS }).length, 1);
  assert.equal(draw({ nowMs: 10_000 + LAST_SEEN_RECEIVED_MAX_MS + 1 }).length, 0, "an old read model is never shown as current");
  assert.equal(draw({ nowMs: Number.NaN }).length, 0);
});

test("a visible hero has no mark: the view draws exactly what the host lists and the host never lists a visible hero", () => {
  const views = deriveLastSeenMarks({ enabled: true, received: received([mark("npc_dota_hero_bane")]), nowMs: 10_000, portrait: portraits([]) }, "en");
  assert.deepEqual(views.map(view => view.unitname), ["npc_dota_hero_bane"]);
  assert.equal(deriveLastSeenMarks({ enabled: true, received: received([]), nowMs: 10_000, portrait: portraits([]) }, "en").length, 0);
});

test("identity comes from the dataset portrait, else a Kohbor short-name chip; never from image recognition", () => {
  const views = deriveLastSeenMarks({
    enabled: true, received: received([mark("npc_dota_hero_axe"), mark("npc_dota_hero_antimage", { x: 0.5 }), mark("npc_dota_hero_muerta", { x: 0.7 })]),
    nowMs: 10_000, portrait: portraits(["npc_dota_hero_axe"]),
  }, "th");
  assert.equal(views[0]!.portrait, "/icons/npc_dota_hero_axe.png");
  assert.equal(views[1]!.portrait, null);
  assert.equal(views[1]!.chip, "AM");
  assert.equal(views[2]!.chip, "MUE");
  assert.equal(shortNameChip("npc_dota_hero_nevermore"), "SF");
  assert.equal(shortNameChip("npc_dota_hero_wisp"), "IO");
  const model = src("live/lastSeenModel.ts") + src("live/LastSeenMarks.tsx") + src("live/useLastSeen.ts");
  assert.doesNotMatch(model, /recogni[sz]|template|matcher|getImageData|toDataURL/i);
});

// ---- Rendered markup (AC-4) ----
test("the layer is a list of marks: dashed when ambiguous, portrait or chip, age text, no events or sound", async () => {
  const { LastSeenMarks } = await loadComponents();
  const marks = deriveLastSeenMarks({
    enabled: true, nowMs: 10_000, portrait: portraits(["npc_dota_hero_axe"]),
    received: received([mark("npc_dota_hero_axe", { age_s: 3 }), mark("npc_dota_hero_lion", { ambiguous: true, age_s: 40, fade: 2, x: 0.8 })]),
  }, "th");
  const html = renderToStaticMarkup(React.createElement(LastSeenMarks, { marks, locale: "th" }));
  assert.match(html, /class="live-last-seen-layer"/);
  assert.equal((html.match(/class="live-last-seen-mark"/g) ?? []).length, 2);
  assert.match(html, /data-ambiguous="false"/);
  assert.match(html, /data-ambiguous="true"/);
  assert.match(html, /data-fade="2"/);
  assert.match(html, /<img class="live-last-seen-portrait" src="\/icons\/npc_dota_hero_axe\.png"/);
  assert.match(html, /class="live-last-seen-chip"[^>]*>LIO</);
  assert.match(html, />3 วิ</);
  assert.match(html, />40 วิ</);
  assert.match(html, /data-label-side="left"/, "a mark near the right edge keeps its age text inside the map");
  assert.doesNotMatch(html, /<audio|<video|onclick|autoplay|<svg|<path|<polyline|<line /i, "no sound, path or arrow");
  assert.equal(renderToStaticMarkup(React.createElement(LastSeenMarks, { marks: [], locale: "th" })), "");
});

test("a readable game hero icon replaces the portrait circle; without it the portrait still shows", async () => {
  const { LastSeenMarks } = await loadComponents();
  const marks = deriveLastSeenMarks({
    enabled: true, nowMs: 10_000, portrait: portraits(["npc_dota_hero_axe", "npc_dota_hero_lion"]),
    received: received([mark("npc_dota_hero_axe", { ambiguous: true }), mark("npc_dota_hero_lion", { fade: 2, x: 0.8 })]),
  }, "th");
  const g = globalThis as { __heroIcons?: Record<string, string> };
  g.__heroIcons = { npc_dota_hero_axe: "data:image/png;base64,AAAA" };
  try {
    const html = renderToStaticMarkup(React.createElement(LastSeenMarks, { marks, locale: "th" }));
    assert.match(html, /<img class="live-last-seen-icon" src="data:image\/png;base64,AAAA"/);
    assert.equal((html.match(/live-last-seen-portrait/g) ?? []).length, 1, "only the hero without a readable icon keeps its portrait");
    assert.match(html, /data-ambiguous="true"/);
    assert.match(html, /data-fade="2"/);
    assert.match(html, />12 วิ</, "the age label is unchanged");
  } finally { delete g.__heroIcons; }
  const css = src("live/lastSeen.css").replace(/\/\*[\s\S]*?\*\//g, "");
  const icon = css.match(/\.live-last-seen-icon\s*\{([^}]+)\}/)?.[1] ?? "";
  assert.doesNotMatch(icon, /border-radius/, "natural icon shape, no circle crop");
  assert.doesNotMatch(icon, /solid\s+var\(--text/, "no white ring");
  assert.match(css, /data-ambiguous="true"\]\s*\.live-last-seen-icon\s*\{[^}]*dashed/);
});

test("the hero icon id is the exact internal hero name and the host kind is the shared icon command", () => {
  const source = src("live/heroMapIcon.ts");
  assert.match(source, /invoke<[^>]+>\("timer_icon", \{ kind: "hero_icon", id \}\)/);
  assert.doesNotMatch(source, /localStorage|sessionStorage|writeFile|fetch\(/, "kept in memory only, never persisted or downloaded");
});

test("the legend under the map says the marks are not current positions", async () => {
  const { LastSeenLegend } = await loadComponents();
  const th = renderToStaticMarkup(React.createElement(LastSeenLegend, { locale: "th" }));
  assert.match(th, /ตำแหน่งล่าสุดที่เห็น \(ไม่ใช่ตำแหน่งปัจจุบัน\)/);
  assert.equal(lastSeenCopy("th").legend, "ตำแหน่งล่าสุดที่เห็น (ไม่ใช่ตำแหน่งปัจจุบัน)");
  assert.equal(lastSeenCopy("th").setting, "แสดงตำแหน่งศัตรูล่าสุดบนแผนที่");
  assert.match(renderToStaticMarkup(React.createElement(LastSeenLegend, { locale: "en" })), /not the current position/);
});

// ---- Styles: 12 px text, dashed outline, no scroll or clipping ----
test("every text size is at least 12 px, the ambiguous mark is dashed and nothing scrolls", () => {
  const css = src("live/lastSeen.css").replace(/\/\*[\s\S]*?\*\//g, "");
  for (const match of css.matchAll(/font-size:\s*([\d.]+)px/g)) assert.ok(Number(match[1]) >= 12, `font-size ${match[1]}px`);
  assert.ok((css.match(/font-size:/g) ?? []).length >= 3, "legend, age and chip declare their size");
  assert.match(css, /data-ambiguous="true"\][^{]*\{[^}]*border-style:\s*dashed/s);
  assert.doesNotMatch(css, /overflow(-x|-y)?:\s*(auto|scroll)/);
  assert.match(css, /\.live-last-seen-layer\s*\{[^}]*pointer-events:\s*none/);
  assert.match(css, /\.live-last-seen-layer\s*\{[^}]*overflow:\s*hidden/);
  for (const step of ["0", "1", "2"]) assert.match(css, new RegExp(`data-fade="${step}"\\]\\s*\\{\\s*opacity`));
  const legend = css.match(/\.live-last-seen-legend\s*\{([^}]+)\}/)?.[1] ?? "";
  assert.match(legend, /font-size:\s*12px/);
  assert.match(legend, /overflow-wrap:\s*anywhere/, "a long Thai legend wraps instead of clipping");
  // Both layouts reserve a legend row of at least two 12 px lines (16 px line height).
  assert.match(css, /--pinned-legend-height:\s*32px/);
  assert.match(css, /--field-legend-height:\s*32px/);
});

test("the legend and the marks are wired into both the pinned and the centred layout", () => {
  const panel = src("live/MinimapPanel.tsx");
  assert.match(panel, /layout === "pinned" \|\| layout === "field"\) && gamePhase === "live"/);
  assert.match(panel, /<div className="live-map-pinned-stack">[\s\S]*?\{lastSeenLegend && <LastSeenLegend/);
  assert.match(panel, /<div className="live-map-body is-field" data-last-seen=\{lastSeenLegend \? "legend" : undefined\}>[\s\S]*?\{lastSeenLegend && <LastSeenLegend/);
  assert.match(panel, /data-map-edge=\{mapEdge\} data-last-seen=\{lastSeenLegend \? "legend" : undefined\}/);
  assert.match(panel, /<LastSeenMarks marks=\{lastSeenMarks\}/);
  assert.match(panel, /useLastSeen\(lastSeenEnabled, lastSeenLive\)/);
  assert.match(panel, /portrait: unitname => dotaIcon\("hero", unitname\)/);
});

// ---- The setting: one boolean, default on ----
test("the setting defaults to on, stores only a boolean and survives a blocked store", () => {
  assert.equal(LAST_SEEN_DEFAULT_ENABLED, true);
  assert.equal(readLastSeenEnabled(null), true);
  const values = new Map<string, string>();
  const storage = { getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => { values.set(key, value); } };
  assert.equal(readLastSeenEnabled(storage), true);
  writeLastSeenEnabled(storage, false);
  assert.equal(readLastSeenEnabled(storage), false);
  writeLastSeenEnabled(storage, true);
  assert.equal(readLastSeenEnabled(storage), true);
  assert.deepEqual([...values.keys()], [LAST_SEEN_PREF_KEY]);
  assert.ok(["0", "1"].includes(values.get(LAST_SEEN_PREF_KEY)!));
  values.set(LAST_SEEN_PREF_KEY, "garbage");
  assert.equal(readLastSeenEnabled(storage), true, "an unreadable value is the default, not an invented choice");
  const blocked = { getItem: () => { throw new Error("blocked"); }, setItem: () => { throw new Error("blocked"); } };
  assert.equal(readLastSeenEnabled(blocked), true);
  assert.doesNotThrow(() => writeLastSeenEnabled(blocked, false));
});

test("only the boolean is stored and positions never reach storage, logs or the network", () => {
  const files = ["live/lastSeenModel.ts", "live/LastSeenMarks.tsx", "live/useLastSeen.ts", "settings/LastSeenSetting.tsx"].map(src).join("\n");
  assert.equal((files.match(/setItem\(/g) ?? []).length, 1, "one write, in writeLastSeenEnabled");
  assert.doesNotMatch(files, /sessionStorage|indexedDB|document\.cookie|fetch\(|XMLHttpRequest|sendBeacon|WebSocket|console\.|log_frontend|logFrontend|writeFile/);
  assert.equal((files.match(/invoke[<(]/g) ?? []).length, 2, "two calls, both of the read-model command");
  assert.equal((files.match(/"last_seen_read_model"/g) ?? []).length, 2);
  const setting = src("settings/LastSeenSetting.tsx");
  assert.match(setting, /type="checkbox"/);
  assert.match(setting, /text\.setting/);
});

test("the setting is registered once in the Minimap section and rendered once", () => {
  assert.equal((src("App.tsx").match(/<LastSeenSetting\b/g) ?? []).length, 1);
});
