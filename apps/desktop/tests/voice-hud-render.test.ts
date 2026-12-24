import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithOxc } from "vite";

const requireFromApp = createRequire(import.meta.url);
const hudModel = await import("../src/voiceHudModel.ts");
const voiceModel = await import("../src/voiceModel.ts");

async function loadView() {
  const path = fileURLToPath(new URL("../src/VoiceHud.tsx", import.meta.url));
  const source = readFileSync(path, "utf8").replace(/^import "\.\/[\w-]+\.css";\s*$/gm, "");
  const transformed = await transformWithOxc(source, path, { lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false } });
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_m, bindings: string, specifier: string) => {
      const props = bindings.split(",").map((b) => b.trim()).filter(Boolean).map((b) => {
        const [imported, local] = b.split(/\s+as\s+/);
        return local ? `${imported}: ${local}` : imported;
      }).join(", ");
      return `const { ${props} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/\bexport\s+function\s+(\w+)/g, "function $1")
    .replace(/\bexport\s+(interface|type)\s[\s\S]*?\n}\n/g, "")
    + "\nmodule.exports = { VoiceHudView };";
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} as Record<string, unknown> };
  wrapped(mod.exports, (specifier: string) => {
    if (specifier === "./voiceHudModel") return hudModel;
    if (specifier === "./voiceModel") return voiceModel;
    if (specifier === "./runtime") return { voiceInvoke: () => Promise.reject(new Error("no host in tests")) };
    return requireFromApp(specifier);
  }, mod);
  return mod.exports.VoiceHudView as React.ComponentType<Record<string, unknown>>;
}

const status = {
  state: "idle", providers: "configured", answer: "ready", mic_consent: true, ptt_registered: true,
  last_outcome: null, failure_stage: null, failure_kind: null, stt_model: "ready", tts_model: "ready",
};
const flags = { stt_over: false, answer_over: false, tts_over: false, turn_over: false };
function live(specs: Array<[string, number]>, now: number, state: string, extra: Record<string, unknown> = {}, level = 0) {
  return {
    state, elapsed_ms_in_state: 0, live_mic_level: level, turn: 1, game_data: "fresh", failure_stage: null, failure_kind: null, budget: flags,
    events: specs.map(([event, t]) => ({ turn: 1, event, t_ms: t, ago_ms: now - t })), ...extra,
  };
}
const noop = () => {};
async function html(props: Record<string, unknown>) {
  const View = await loadView();
  return renderToStaticMarkup(React.createElement(View, { locale: "th", status, live: null, lastTurn: null, binding: "Ctrl+Alt+V", expanded: false, onExpand: noop, onCollapse: noop, onOpenSettings: noop, ...props }));
}

test("collapsed dock: ready chip with the key; consent off and key off say how to enable them", async () => {
  const ready = await html({});
  assert.match(ready, /data-tone="ready"/);
  assert.match(ready, /Ctrl\+Alt\+V/);
  assert.doesNotMatch(ready, /voice-hud-link/);
  const consent = await html({ status: { ...status, mic_consent: false } });
  assert.match(consent, /data-tone="consent_off"/);
  assert.match(consent, /ยังไม่ได้อนุญาตไมโครโฟน/);
  assert.match(consent, /เปิดตั้งค่า &gt; ปุ่มลัด/);
  const key = await html({ status: { ...status, ptt_registered: false } });
  assert.match(key, /data-tone="ptt_off"/);
  assert.match(key, /ปุ่มกดค้างเพื่อพูดปิดอยู่/);
  assert.match(await html({ status: { ...status, state: "unavailable", providers: "unavailable" } }), /data-tone="unavailable"/);
  assert.match(await html({ status: { ...status, stt_model: "loading" } }), /data-tone="loading"/);
  assert.match(await html({ status: null }), /data-tone="unknown"/);
});

test("listening: the five steps, a live meter at the published level, the mic open and the running seconds", async () => {
  const out = await html({ expanded: true, status: { ...status, state: "listening" }, live: live([["press", 0], ["mic_open", 120]], 2_620, "listening", {}, 64) });
  for (const label of ["กดปุ่ม / เปิดไมค์", "กำลังฟัง", "ถอดเสียง", "คิดคำตอบ", "พูดตอบ"]) assert.match(out, new RegExp(label));
  assert.match(out, /data-step="listen" data-state="active"/);
  assert.match(out, /role="meter"[^>]*aria-valuenow="64"/);
  assert.match(out, /width:64%/);
  assert.match(out, /2\.5 วินาที/);
  assert.match(out, /ไมค์เปิดอยู่/);
  assert.match(out, /data-tone="busy"/);
});

test("transcribing, answering and speaking each show the active step with its time", async () => {
  const base: Array<[string, number]> = [["press", 0], ["mic_open", 100], ["release", 2_000], ["stt_start", 2_000]];
  const t = await html({ expanded: true, status: { ...status, state: "transcribing" }, live: live(base, 2_700, "transcribing") });
  assert.match(t, /data-step="stt" data-state="active"/);
  assert.match(t, /ไมค์ปิดแล้ว/);
  const a = await html({ expanded: true, status: { ...status, state: "answering" }, live: live([...base, ["stt_done", 2_900], ["answer_start", 2_900]], 4_000, "answering") });
  assert.match(a, /data-step="stt" data-state="done"/);
  assert.match(a, /data-step="answer" data-state="active"/);
  assert.match(a, /1,100 ms/);
  const s = await html({ expanded: true, status: { ...status, state: "speaking" }, live: live([...base, ["stt_done", 2_900], ["answer_start", 2_900], ["answer_done", 4_000], ["tts_first_audio", 4_500]], 5_000, "speaking") });
  assert.match(s, /data-step="speak" data-state="active"/);
});

test("failure shows the stage and a plain reason; a preempt says what cut the turn", async () => {
  const failed = await html({
    expanded: true, status: { ...status, last_outcome: "failed", failure_stage: "stt", failure_kind: "timeout" },
    live: live([["press", 0], ["mic_open", 100], ["release", 1_000], ["stt_start", 1_000], ["failed", 6_200]], 6_300, "idle", { failure_stage: "stt", failure_kind: "timeout", budget: { ...flags, stt_over: true } }),
  });
  assert.match(failed, /role="alert"/);
  assert.match(failed, /ล้มเหลวที่ ขั้นถอดเสียง/);
  assert.match(failed, /ใช้เวลานานเกินไป/);
  assert.match(failed, /data-step="stt" data-state="failed" data-over="true"/);
  assert.match(failed, /data-status="over"/);
  const cut = await html({ expanded: true, live: live([["press", 0], ["mic_open", 50], ["release", 900], ["stt_start", 900], ["stt_done", 1_500], ["answer_start", 1_500], ["answer_done", 2_000], ["preempt", 2_400]], 2_500, "idle") });
  assert.match(cut, /ถูกตัดโดยการกดใหม่/);
});

test("after a turn: budgets ok/over and the total against the 15 s cap, with no text outside demo", async () => {
  const done = live([["press", 0], ["mic_open", 100], ["release", 2_000], ["stt_start", 2_000], ["stt_done", 3_000], ["answer_start", 3_000], ["answer_done", 4_200], ["tts_first_audio", 4_700], ["speak_end", 6_000]], 6_100, "idle");
  const out = await html({ expanded: true, live: done, lastTurn: null });
  assert.match(out, /data-status="ok"/);
  assert.doesNotMatch(out, /data-status="over"/);
  assert.match(out, /6,000 ms \/ 15,000 ms/);
  assert.match(out, /ไม่แสดงข้อความ/);
  assert.doesNotMatch(out, /data-voice-hud-text/);
  const demo = await html({ expanded: true, live: done, lastTurn: { mic_ms: 1_900, peak_pct: 40, short_input: false, transcript: "ZZHEARDZZ", answer: "ZZANSWERZZ", stt_ms: 1_000, answer_ms: 1_200, tts_first_audio_ms: 500 } });
  assert.match(demo, /data-voice-hud-text/);
  assert.match(demo, /ZZHEARDZZ/);
  assert.match(demo, /ZZANSWERZZ/);
  assert.match(demo, /40%/);
});

test("providers row and the event log render closed names, newest first, at most 12", async () => {
  const many = Array.from({ length: 20 }, (_, i) => ["press", i * 10] as [string, number]);
  const out = await html({ expanded: true, live: live([["press", 0], ["mic_open", 100], ["release", 900]], 1_000, "idle", { game_data: "stale" }) });
  assert.match(out, /ข้อมูลเกม <b data-v="stale">เก่าเกิน 5 วิ/);
  assert.match(out, /ถอดเสียง <b data-v="ready">พร้อม/);
  assert.ok(out.indexOf("ปล่อยปุ่ม (ไมค์ปิด)") < out.indexOf("กดปุ่ม</span>"), "newest first");
  const logged = await html({ expanded: true, live: live(many, 500, "idle") });
  assert.equal((logged.match(/class="voice-hud-log-ago"/g) ?? []).length, 12);
  assert.match(await html({ expanded: true, live: live([], 0, "idle", { turn: 0 }) }), /ยังไม่มีเหตุการณ์/);
});

test("English copy renders too", async () => {
  const out = await html({ locale: "en", status: { ...status, mic_consent: false } });
  assert.match(out, /Open Settings &gt; Hotkeys/);
  assert.match(out, /microphone not allowed/);
});

test("the dock has a close button in both sizes, but not while a turn runs", async () => {
  const collapsed = await html({ status: { ...status, mic_consent: false } });
  assert.match(collapsed, /<button type="button" class="voice-hud-close" aria-label="ปิดการ์ดนี้"/);
  assert.match(await html({ expanded: true }), /class="voice-hud-close"/);
  assert.match(await html({ locale: "en" }), /aria-label="Close this card"/);
  const busy = await html({ expanded: true, status: { ...status, state: "listening" }, live: live([["press", 0], ["mic_open", 100]], 500, "listening") });
  assert.doesNotMatch(busy, /voice-hud-close/);
});

test("a closed dock stays away until the voice status changes or a turn starts", () => {
  const hidden = hudModel.dockHidden;
  assert.equal(hidden({ closed: null, tone: "consent_off", busy: false, expanded: false }), false);
  assert.equal(hidden({ closed: "consent_off", tone: "consent_off", busy: false, expanded: false }), true);
  assert.equal(hidden({ closed: "consent_off", tone: "unknown", busy: false, expanded: false }), true, "no flash before the status loads");
  assert.equal(hidden({ closed: "consent_off", tone: "ready", busy: false, expanded: false }), false);
  assert.equal(hidden({ closed: "consent_off", tone: "consent_off", busy: true, expanded: false }), false);
  // Models warm up on every start; that must not undo the player's choice.
  assert.equal(hidden({ closed: "ready", tone: "loading", busy: false, expanded: false }), true);
  assert.equal(hidden({ closed: "loading", tone: "ready", busy: false, expanded: false }), true);
  assert.equal(hidden({ closed: "ready", tone: "busy", busy: false, expanded: false }), true, "status and live are read separately");
  assert.equal(hidden({ closed: "ready", tone: "failed", busy: false, expanded: false }), false);
  // The result of a turn stays up, although the dock was closed.
  assert.equal(hidden({ closed: "ready", tone: "ready", busy: false, expanded: true }), false);
});
