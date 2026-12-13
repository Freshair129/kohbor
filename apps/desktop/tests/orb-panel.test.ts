// Server-rendered orb panel at one to four channels (owner request 2026-11-22: at most four rows). Checks the columns,
// the panel width per count, the honest states and that every control stays out of the keyboard focus order.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";
import react from "@vitejs/plugin-react";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseMixer, parseOrbState, type MixerView } from "../src/orb/orbModel.ts";
import {
  buildOrbKeyboardPayload, buildOrbSlotPayload, buildOrbSlotState, createUiStateLogger, isKeyboardActivation, isUiLogHostSafe,
} from "../src/logs/frontend.ts";

const desktopRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let Panel: (props: Record<string, unknown>) => unknown;
let closeVite: (() => Promise<void>) | undefined;

before(async () => {
  const server = await createServer({
    configFile: false,
    plugins: [react()],
    root: desktopRoot,
    appType: "custom",
    resolve: { preserveSymlinks: true },
    optimizeDeps: { noDiscovery: true, include: [] },
    server: { middlewareMode: true },
  });
  closeVite = () => server.close();
  ({ Panel } = await server.ssrLoadModule("/src/orb/OrbStage.tsx"));
});

after(async () => {
  await closeVite?.();
});

const layout = { disc: 52, dead: 8, cy: 324, out_cx: 34, hot: { x: 8, y: 290, w: 28, h: 68 }, panel_x: 72, panel_w: 231, sp: 1, monitor_h: 1080 };
const orb = parseOrbState({ visible: true, phase: "open", reason: null, dwell_ms: 1000, charge_ms: null, locked: false,
  panel: { x: 72, y: 293, w: 231, h: 403 }, layout });

const game = { id: "game", kind: "game", state: "present", exe: "dota2.exe", percent: 80, muted: false, range: null };
const kohbor = { id: "kohbor", kind: "kohbor", state: "present", exe: null, percent: 60, muted: false, range: null };

test("orb keyboard action uses detail zero classification and emits each successful change", () => {
  assert.equal(isKeyboardActivation({ detail: 0 }), true);
  assert.equal(isKeyboardActivation({ detail: 1 }), false);
  assert.equal(isKeyboardActivation(undefined), false);
  const payload = buildOrbKeyboardPayload({ control: "focus_level", input: "keyboard", result: "changed" });
  assert.deepEqual(payload, { control: "focus_level", input: "keyboard", result: "changed" });
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const logger = createUiStateLogger((command, args) => { calls.push({ command, args }); return Promise.resolve(); }, () => 0);
  logger("orb_keyboard_control_changed", payload); logger("orb_keyboard_control_changed", payload);
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[0]?.args, { level: "info", module: "ui", msg: "orb.keyboard",
    fields: { ...payload, ui_event: "orb.keyboard" } });
  assert.ok(isUiLogHostSafe(calls[0]?.args));
});

test("orb slot editor builder keeps order generic and deduplicates stable state", () => {
  const prefs = { slots: [{ kind: "app", exe: "app.exe" }] };
  assert.equal(buildOrbSlotState(prefs, null, false), null, "slot state waits for the first mixer view");
  assert.deepEqual(buildOrbSlotState(prefs, ["app.exe"], false), {
    state: "ready", reason: "none", slot_count: 2, slot_order: "game/app", missing_count: 0,
  });
  const payload = buildOrbSlotPayload({
    state: "ready", reason: "none", slot_count: 4, slot_order: "game/music/app/app", missing_count: 0,
  });
  assert.deepEqual(payload, { state: "ready", reason: "none", slot_count: 4, slot_order: "game/music/app/app", missing_count: 0 });
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const logger = createUiStateLogger((command, args) => { calls.push({ command, args }); return Promise.resolve(); }, () => 0);
  logger("orb_slot_editor_state_changed", payload); logger("orb_slot_editor_state_changed", payload);
  logger("orb_slot_editor_state_changed", buildOrbSlotPayload({ ...payload, state: "missing", reason: "missing_app", missing_count: 1 }));
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[0]?.args, { level: "info", module: "ui", msg: "orb.slots",
    fields: { ...payload, ui_event: "orb.slots" } });
  assert.ok(isUiLogHostSafe(calls[0]?.args));
});

test("orb keyboard and slot state call sites remain attached", () => {
  const source = readFileSync(new URL("../src/orb/OrbSettings.tsx", import.meta.url), "utf8");
  assert.equal([...source.matchAll(/logUiState\("orb_keyboard_control_changed"/g)].length, 2);
  assert.equal([...source.matchAll(/logUiState\("orb_slot_editor_state_changed"/g)].length, 1);
});
const music = { id: "music", kind: "music", state: "present", exe: "spotify.exe", percent: 65, muted: false, range: null };
const discord = { id: "app:discord.exe", kind: "app", state: "mixed", exe: "discord.exe", percent: null, muted: false, range: [30, 100] };

function view(channels: unknown[]): MixerView {
  const parsed = parseMixer({ available: true, reason: null, channels, slots: [], app_choices: ["spotify.exe", "discord.exe"],
    music_selected: null, focus: { active: false, percent: 20, channels: [] }, restore_pending: 0 });
  assert.ok(parsed);
  return parsed;
}

function render(channels: unknown[]): string {
  return renderToStaticMarkup(createElement(Panel as never, { state: orb, view: view(channels), error: null, onReply: () => {}, onError: () => {} }));
}

const cases: Array<[number, unknown[], number, string[]]> = [
  [1, [game], 154, ["เกม"]],
  [2, [game, music], 154, ["เกม", "เพลง"]],
  [3, [game, kohbor, music], 220, ["เกม", "เกาะเบาะ", "เพลง"]],
  [4, [game, kohbor, music, discord], 288, ["เกม", "เกาะเบาะ", "เพลง", "Discord"]],
];

for (const [count, channels, width, names] of cases) {
  test(`panel renders ${count} channel(s) in order at ${width} CSS px`, () => {
    const html = render(channels);
    assert.equal(html.match(/class="orb-col[ "]/g)?.length, count);
    assert.match(html, new RegExp(`--cols:${count}`));
    assert.match(html, new RegExp(`width:${width}px`));
    const found = [...html.matchAll(/<div class="orb-name">([^<]*)<\/div>/g)].map((match) => match[1]);
    assert.deepEqual(found, names);
    // Every slider and button stays out of the keyboard order (Dota keeps every key).
    const controls = (html.match(/<button /g)?.length ?? 0) + (html.match(/role="slider"/g)?.length ?? 0);
    assert.equal(html.match(/tabindex="-1"/g)?.length, controls);
    assert.equal(html.match(/role="slider"/g)?.length, count);
  });
}

test("a mixed app is drawn as a range band with no thumb and no single value", () => {
  const html = render([game, kohbor, music, discord]);
  const columns = html.split(/<div class="orb-col(?=[ "])/).slice(1);
  const last = columns[3] ?? "";
  assert.match(last, /orb-range/);
  assert.doesNotMatch(last, /orb-thumb/);
  assert.match(last, /30–100%/);
  assert.doesNotMatch(last, /aria-valuenow/);
  assert.match(columns[0] ?? "", /aria-valuenow="80"/);
});

test("an added app without a session is a disabled hatched column with the honest note", () => {
  const gone = { ...discord, state: "missing", range: null, muted: null };
  const html = render([game, kohbor, music, gone]);
  const last = html.split(/<div class="orb-col(?=[ "])/).slice(1)[3] ?? "";
  assert.match(last, /^ is-disabled/);
  assert.match(last, /aria-disabled="true"/);
  assert.match(last, />—</);
  assert.match(html, /ยังไม่พบเสียงของ Discord/);
});

test("only the Music column offers the app picker and Focus names the other sound", () => {
  const html = render([game, kohbor, music, discord]);
  assert.equal(html.match(/orb-change/g)?.length, 1);
  assert.match(html, /ลดเสียงอื่นเหลือ 20%/);
  const gameOnly = render([game]);
  assert.match(gameOnly, /class="orb-focus"[^>]*disabled=""/, "nothing for Focus to lower with Game alone");
});
