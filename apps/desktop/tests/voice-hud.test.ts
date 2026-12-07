import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const hud = await import("../src/voiceHudModel.ts");
const {
  parseVoiceLive, deriveTurn, budgetRows, dockChip, dockExpanded, pollIntervalMs, clampLevel, eventLogRows,
  failureLine, resultView, formatAgo, createVoiceHudController, VOICE_HUD_COPY, BUDGET_MS, RESULT_LINGER_MS,
  LIVE_POLL_FAST_MS, LIVE_POLL_SLOW_MS, EVENT_LOG_ROWS,
} = hud;

const fixture = JSON.parse(readFileSync(new URL("../../../fixtures/voice-live-reply.json", import.meta.url), "utf8"));
const status = {
  state: "idle", providers: "configured", answer: "ready", mic_consent: true, ptt_registered: true,
  last_outcome: null, failure_stage: null, failure_kind: null, stt_model: "ready", tts_model: "ready",
};
const noFlags = { stt_over: false, answer_over: false, tts_over: false, turn_over: false };

type Spec = [string, number];
/** A live reply for turn 1 built from (event, t_ms) pairs; the clock reads `now` ms after the press. */
function live(specs: Spec[], now: number, over: Partial<typeof noFlags> = {}, state = "answering", extra: Record<string, unknown> = {}) {
  return {
    state, elapsed_ms_in_state: 0, live_mic_level: 0, turn: 1,
    events: specs.map(([event, t]) => ({ turn: 1, event, t_ms: t, ago_ms: now - t })),
    budget: { ...noFlags, ...over }, game_data: "fresh", failure_stage: null, failure_kind: null, ...extra,
  };
}
const steps = (view: ReturnType<typeof deriveTurn>) => Object.fromEntries(view!.steps.map((s) => [s.id, `${s.state}:${s.ms}`]));

test("the shared fixture parses and the parser rejects drift", () => {
  const parsed = parseVoiceLive(fixture);
  assert.ok(parsed);
  assert.equal(parsed.turn, 3);
  assert.equal(parseVoiceLive({ ...fixture, extra: 1 }), null);
  assert.equal(parseVoiceLive({ ...fixture, state: "ready" }), null);
  assert.equal(parseVoiceLive({ ...fixture, live_mic_level: 101 }), null);
  assert.equal(parseVoiceLive({ ...fixture, live_mic_level: -1 }), null);
  assert.equal(parseVoiceLive({ ...fixture, game_data: "cloud" }), null);
  assert.equal(parseVoiceLive({ ...fixture, failure_stage: "net" }), null);
  assert.equal(parseVoiceLive({ ...fixture, budget: { ...noFlags, extra: true } }), null);
  assert.equal(parseVoiceLive({ ...fixture, budget: { ...noFlags, stt_over: "no" } }), null);
  assert.equal(parseVoiceLive({ ...fixture, events: [{ turn: 1, event: "transcript", t_ms: 0, ago_ms: 0 }] }), null);
  assert.equal(parseVoiceLive({ ...fixture, events: [{ turn: 1, event: "press", t_ms: 0, ago_ms: 0, text: "hi" }] }), null);
  assert.equal(parseVoiceLive({ ...fixture, events: Array.from({ length: 33 }, () => fixture.events[1]) }), null);
  assert.equal(parseVoiceLive(null), null);
  assert.equal(parseVoiceLive([]), null);
});

test("the level clamps to 0..100 and bad input reads as silence", () => {
  assert.equal(clampLevel(55.4), 55);
  assert.equal(clampLevel(-5), 0);
  assert.equal(clampLevel(400), 100);
  assert.equal(clampLevel(Number.NaN), 0);
  assert.equal(clampLevel("70"), 0);
  assert.equal(clampLevel(undefined), 0);
});

test("pipeline: nothing before a turn, waiting steps after the press", () => {
  assert.equal(deriveTurn(parseVoiceLive({ ...fixture, turn: 0, events: [] })!), null);
  const pressed = deriveTurn(parseVoiceLive(live([["press", 0]], 300, {}, "preparing"))!)!;
  assert.deepEqual(steps(pressed), { press: "active:300", listen: "waiting:null", stt: "waiting:null", answer: "waiting:null", speak: "waiting:null" });
  assert.equal(pressed.active, true);
  assert.equal(pressed.micClosed, false);
});

test("pipeline: listening shows a running time and the mic open", () => {
  const view = deriveTurn(parseVoiceLive(live([["press", 0], ["mic_open", 120]], 2_620, {}, "listening"))!)!;
  assert.deepEqual(steps(view), { press: "done:120", listen: "active:2500", stt: "waiting:null", answer: "waiting:null", speak: "waiting:null" });
  assert.equal(view.micClosed, false);
});

test("pipeline: each stage turns done with its own milliseconds", () => {
  const specs: Spec[] = [["press", 0], ["mic_open", 100], ["release", 2_100], ["stt_start", 2_100], ["stt_done", 3_000], ["answer_start", 3_000]];
  const answering = deriveTurn(parseVoiceLive(live(specs, 4_000, {}, "answering"))!)!;
  assert.deepEqual(steps(answering), { press: "done:100", listen: "done:2000", stt: "done:900", answer: "active:1000", speak: "waiting:null" });
  assert.equal(answering.micClosed, true);
  const speaking = deriveTurn(parseVoiceLive(live([...specs, ["answer_done", 4_200], ["tts_first_audio", 4_700]], 5_000, {}, "speaking"))!)!;
  assert.deepEqual(steps(speaking), { press: "done:100", listen: "done:2000", stt: "done:900", answer: "done:1200", speak: "active:500" });
  const done = deriveTurn(parseVoiceLive(live([...specs, ["answer_done", 4_200], ["tts_first_audio", 4_700], ["speak_end", 6_000]], 6_100, {}, "idle"))!)!;
  assert.deepEqual(steps(done), { press: "done:100", listen: "done:2000", stt: "done:900", answer: "done:1200", speak: "done:500" });
  assert.equal(done.end, "completed");
  assert.equal(done.active, false);
  assert.equal(done.totalMs, 6_000);
  assert.equal(done.totalOver, false);
});

test("pipeline: a failure marks the host's stage failed and later steps wait", () => {
  const specs: Spec[] = [["press", 0], ["mic_open", 100], ["release", 2_000], ["stt_start", 2_000], ["failed", 7_100]];
  const view = deriveTurn(parseVoiceLive(live(specs, 7_200, { stt_over: true }, "idle", { failure_stage: "stt", failure_kind: "timeout" }))!)!;
  assert.deepEqual(steps(view), { press: "done:100", listen: "done:1900", stt: "failed:5100", answer: "waiting:null", speak: "waiting:null" });
  assert.equal(view.steps.find((s) => s.id === "stt")!.over, true);
  assert.equal(view.end, "failed");
  assert.equal(view.failureStage, "stt");
  const line = failureLine(view, "th")!;
  assert.match(line.stage, /ถอดเสียง/);
  assert.match(line.reason, /นานเกินไป/);
  // A capture failure before the mic opened is the press step.
  const capture = deriveTurn(parseVoiceLive(live([["press", 0], ["failed", 80]], 100, {}, "idle", { failure_stage: "capture", failure_kind: "device_missing" }))!)!;
  assert.equal(capture.steps[0]!.state, "failed");
  assert.match(failureLine(capture, "th")!.reason, /ไม่พบไมโครโฟน/);
  assert.equal(failureLine(deriveTurn(parseVoiceLive(live(specs.slice(0, 2), 300, {}, "listening"))!)!, "th"), null);
});

test("pipeline: preempt, cancel and a short press stop the open step instead of failing it", () => {
  const speaking: Spec[] = [["press", 0], ["mic_open", 50], ["release", 900], ["stt_start", 900], ["stt_done", 1_500], ["answer_start", 1_500], ["answer_done", 2_000]];
  const preempted = deriveTurn(parseVoiceLive(live([...speaking, ["preempt", 2_600]], 2_700, {}, "preparing"))!)!;
  assert.equal(preempted.end, "preempted");
  assert.equal(preempted.steps.find((s) => s.id === "speak")!.state, "cancelled");
  assert.equal(preempted.steps.find((s) => s.id === "stt")!.state, "done");
  assert.equal(preempted.micClosed, true);
  const short = deriveTurn(parseVoiceLive(live([["press", 0], ["mic_open", 60], ["short_input", 160]], 200, {}, "idle"))!)!;
  assert.equal(short.end, "short_input");
  assert.equal(short.steps.find((s) => s.id === "listen")!.state, "cancelled");
  const cancelled = deriveTurn(parseVoiceLive(live([["press", 0], ["cancel", 50]], 60, {}, "idle"))!)!;
  assert.equal(cancelled.end, "cancelled");
  assert.equal(cancelled.steps[0]!.state, "cancelled");
});

test("pipeline: only events of the latest turn count", () => {
  const raw = live([["press", 0], ["mic_open", 100]], 500, {}, "listening");
  raw.events.unshift({ turn: 0, event: "consent_off", t_ms: 0, ago_ms: 9_000 }, { turn: 0, event: "stt_ready", t_ms: 0, ago_ms: 8_000 });
  const view = deriveTurn(parseVoiceLive(raw)!)!;
  assert.equal(view.steps[0]!.state, "done");
  const old = { ...raw, turn: 2 };
  assert.equal(deriveTurn(parseVoiceLive(old)!), null);
});

test("budgets: ok and over per stage and for the 15 s cap, pending before a stage has a time", () => {
  assert.deepEqual([BUDGET_MS.stt, BUDGET_MS.answer, BUDGET_MS.ttsFirstAudio, BUDGET_MS.turnCap], [5_000, 6_000, 3_000, 15_000]);
  const specs: Spec[] = [["press", 0], ["mic_open", 100], ["release", 1_000], ["stt_start", 1_000], ["stt_done", 6_000], ["answer_start", 6_000], ["answer_done", 12_100],
    ["tts_first_audio", 15_200], ["speak_end", 16_000]];
  // The host flags say what the host measured; the model also judges the milliseconds it shows.
  const rows = budgetRows(deriveTurn(parseVoiceLive(live(specs, 16_050, { answer_over: true, turn_over: true }, "idle"))!)!);
  const byId = Object.fromEntries(rows.map((r) => [r.id, r.status]));
  assert.deepEqual(byId, { stt: "ok", answer: "over", ttsFirstAudio: "over", turn: "over" });
  const within = budgetRows(deriveTurn(parseVoiceLive(live(specs.slice(0, 4), 3_000, {}, "transcribing"))!)!);
  assert.equal(within.find((r) => r.id === "stt")!.status, "ok");
  assert.equal(within.find((r) => r.id === "answer")!.status, "pending");
  assert.equal(within.find((r) => r.id === "answer")!.ms, null);
  // Exactly on the limit is still ok; the host flag alone also makes a row over.
  const edge = budgetRows(deriveTurn(parseVoiceLive(live([["press", 0], ["mic_open", 0], ["release", 0], ["stt_start", 0], ["stt_done", 5_000]], 5_000, {}, "answering"))!)!);
  assert.equal(edge.find((r) => r.id === "stt")!.status, "ok");
  const flagged = budgetRows(deriveTurn(parseVoiceLive(live([["press", 0], ["mic_open", 0], ["release", 0], ["stt_start", 0], ["stt_done", 100]], 100, { stt_over: true }, "answering"))!)!);
  assert.equal(flagged.find((r) => r.id === "stt")!.status, "over");
});

test("chip: consent off and key off come first and point at Settings", () => {
  const off = dockChip({ ...status, mic_consent: false }, "th");
  assert.equal(off.tone, "consent_off");
  assert.equal(off.needsSettings, true);
  assert.match(off.text, /ยังไม่ได้อนุญาตไมโครโฟน/);
  assert.match(off.hint!, /ปุ่มลัด/);
  const keyOff = dockChip({ ...status, ptt_registered: false }, "th");
  assert.equal(keyOff.tone, "ptt_off");
  assert.equal(keyOff.needsSettings, true);
  assert.match(keyOff.text, /ปิดอยู่/);
  assert.match(dockChip({ ...status, mic_consent: false }, "en").hint!, /Hotkeys/);
});

test("chip: ready shows the key, then loading, unavailable, stopped, busy, failed and unknown", () => {
  const ready = dockChip(status, "th");
  assert.deepEqual([ready.tone, ready.needsSettings], ["ready", false]);
  assert.match(ready.hint!, /Ctrl\+Alt\+V/);
  assert.match(dockChip(status, "en", "Ctrl+Shift+Q").hint!, /Ctrl\+Shift\+Q/);
  assert.equal(dockChip({ ...status, stt_model: "loading" }, "th").tone, "loading");
  assert.equal(dockChip({ ...status, tts_model: "loading" }, "th").tone, "loading");
  assert.equal(dockChip({ ...status, state: "unavailable", providers: "unavailable" }, "th").tone, "unavailable");
  assert.equal(dockChip({ ...status, state: "stopped" }, "th").tone, "stopped");
  assert.equal(dockChip({ ...status, state: "listening" }, "th").tone, "busy");
  const failed = dockChip({ ...status, last_outcome: "failed", failure_kind: "timeout", failure_stage: "stt" }, "th");
  assert.equal(failed.tone, "failed");
  assert.match(failed.hint!, /นานเกินไป/);
  assert.equal(dockChip(null, "th").tone, "unknown");
});

test("polling: none while hidden, fast when armed or busy, slow otherwise", () => {
  const liveIdle = parseVoiceLive({ ...fixture, state: "idle" });
  const liveBusy = parseVoiceLive({ ...fixture, state: "listening" });
  assert.equal(pollIntervalMs({ visible: false, status, live: liveBusy }), null);
  assert.equal(pollIntervalMs({ visible: true, status, live: liveIdle }), LIVE_POLL_FAST_MS);
  assert.equal(pollIntervalMs({ visible: true, status: { ...status, mic_consent: false, ptt_registered: false }, live: liveIdle }), LIVE_POLL_SLOW_MS);
  assert.equal(pollIntervalMs({ visible: true, status: { ...status, mic_consent: false, ptt_registered: true }, live: liveIdle }), LIVE_POLL_FAST_MS);
  assert.equal(pollIntervalMs({ visible: true, status: { ...status, mic_consent: false, ptt_registered: false }, live: liveBusy }), LIVE_POLL_FAST_MS);
  assert.equal(pollIntervalMs({ visible: true, status: null, live: null }), LIVE_POLL_SLOW_MS);
  assert.ok(LIVE_POLL_FAST_MS <= 250);
});

test("dock mode: opens for a running turn, lingers, honours pin and a viewer collapse", () => {
  const idle = { busy: false, sinceEndMs: null, pinned: false, dismissed: false };
  assert.equal(dockExpanded(idle), false);
  assert.equal(dockExpanded({ ...idle, busy: true }), true);
  assert.equal(dockExpanded({ ...idle, sinceEndMs: RESULT_LINGER_MS - 1 }), true);
  assert.equal(dockExpanded({ ...idle, sinceEndMs: RESULT_LINGER_MS }), false);
  assert.equal(dockExpanded({ ...idle, busy: true, dismissed: true }), false);
  assert.equal(dockExpanded({ ...idle, pinned: true, dismissed: true }), true);
});

test("event log: newest first, at most the row limit, closed names and relative times", () => {
  const parsed = parseVoiceLive(fixture)!;
  const rows = eventLogRows(parsed.events, "th");
  assert.equal(rows.length, parsed.events.length);
  assert.equal(rows[0]!.label, VOICE_HUD_COPY.th.events.answer_start);
  assert.equal(rows[0]!.ago, "1 วิ ที่แล้ว");
  assert.equal(rows[0]!.inTurn, "+4000 ms");
  assert.equal(rows.at(-1)!.inTurn, null);
  const many = Array.from({ length: 32 }, (_, i) => ({ turn: 1, event: "press" as const, t_ms: i, ago_ms: 1_000 - i }));
  assert.equal(eventLogRows(many, "en").length, EVENT_LOG_ROWS);
  assert.equal(formatAgo(200, "en"), "just now");
  assert.equal(formatAgo(125_000, "en"), "2 min ago");
  // Every event name the parser accepts has a label in both languages.
  for (const name of Object.keys(VOICE_HUD_COPY.th.events)) assert.ok((VOICE_HUD_COPY.en.events as Record<string, string>)[name], name);
});

test("text is demo-gated: no last turn means no text, a last turn shows it", () => {
  assert.deepEqual(resultView(null, "th"), { heard: null, answer: null, micLine: null });
  const last = { mic_ms: 2_400, peak_pct: 61, short_input: false, transcript: "hello", answer: "ok then", stt_ms: 800, answer_ms: 1_000, tts_first_audio_ms: 500 };
  const view = resultView(last, "th");
  assert.equal(view.heard, '"hello"');
  assert.equal(view.answer, "ok then");
  assert.match(view.micLine!, /2\.4/);
  assert.match(view.micLine!, /61%/);
  assert.match(resultView({ ...last, transcript: "" }, "th").heard!, /ไม่ได้ยิน/);
  // Nothing in the HUD model's own copy or the live reply carries a transcript field.
  assert.equal(Object.keys(fixture).some((key) => /text|transcript|answer_text/.test(key)), false);
});

test("controller: reads the closed commands, never calls anything else, and drops bad replies", async () => {
  const calls: string[] = [];
  const invoke = async (cmd: string) => {
    calls.push(cmd);
    if (cmd === "voice_status") return status;
    if (cmd === "voice_live") return fixture;
    if (cmd === "voice_last_turn") return null;
    throw new Error("unexpected");
  };
  const controller = createVoiceHudController(invoke);
  assert.deepEqual(await controller.loadStatus(), status);
  assert.equal((await controller.loadLive())!.turn, 3);
  assert.equal(await controller.loadLastTurn(), null);
  assert.deepEqual(calls, ["voice_status", "voice_live", "voice_last_turn"]);
  const broken = createVoiceHudController(async () => { throw new Error("CAPABILITY_UNAVAILABLE"); });
  assert.equal(await broken.loadLive(), null);
  assert.equal(await broken.loadStatus(), null);
  const drift = createVoiceHudController(async () => ({ ...fixture, surprise: true }));
  assert.equal(await drift.loadLive(), null);
});
