import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const model = await import("../src/voiceModel.ts");
const {
  parseVoiceStatus, parsePttReply, voiceChip, describeVoiceError, createVoiceController, VOICE_COPY,
  parseLastTurn, lastTurnView, outcomeLine, PTT_KEY_CHOICES, pttKeyOptions,
} = model;

const base = {
  state: "unavailable", providers: "unavailable", answer: "unavailable", mic_consent: false, ptt_registered: false,
  last_outcome: null, failure_stage: null, failure_kind: null, stt_model: "cold", tts_model: "cold",
};
const ptt = { enabled: false, binding: "Ctrl+Alt+V", registered: false, error_code: null };

/** Recording stand-in for the Tauri invoke bridge: replies by command name, logs every call. */
function fakeInvoke(replies: Record<string, unknown | ((args: unknown) => unknown)>) {
  const calls: Array<{ cmd: string; args: unknown }> = [];
  const invoke = async (cmd: string, args?: unknown) => {
    calls.push({ cmd, args });
    const reply = replies[cmd];
    const value = typeof reply === "function" ? (reply as (a: unknown) => unknown)(args) : reply;
    if (value instanceof Error) throw value;
    return value;
  };
  return { invoke, calls };
}

test("status parser accepts the host reply and rejects drift", () => {
  assert.deepEqual(parseVoiceStatus(base), base);
  assert.equal(parseVoiceStatus({ ...base, extra: 1 }), null);
  assert.equal(parseVoiceStatus({ ...base, state: "ready" }), null);
  assert.equal(parseVoiceStatus({ ...base, providers: "cloud" }), null);
  assert.equal(parseVoiceStatus({ ...base, mic_consent: "yes" }), null);
  assert.equal(parseVoiceStatus({ ...base, failure_kind: "boom" }), null);
  assert.equal(parseVoiceStatus({ ...base, stt_model: "warm" }), null);
  const { stt_model: _model, ...noModel } = base;
  assert.equal(parseVoiceStatus(noModel), null);
  for (const model of ["cold", "loading", "ready"]) assert.notEqual(parseVoiceStatus({ ...base, stt_model: model }), null);
  assert.equal(parseVoiceStatus({ ...base, tts_model: "warm" }), null);
  const { tts_model: _tts, ...noTts } = base;
  assert.equal(parseVoiceStatus(noTts), null);
  for (const model of ["cold", "loading", "ready"]) assert.notEqual(parseVoiceStatus({ ...base, tts_model: model }), null);
  assert.equal(parseVoiceStatus(null), null);
  assert.deepEqual(parsePttReply(ptt), ptt);
  assert.equal(parsePttReply({ ...ptt, binding: "" }), null);
});

test("status parser accepts the exact reply shape the Rust host serialises (shared fixture)", () => {
  const fixture = JSON.parse(readFileSync(new URL("../../../fixtures/voice-status-reply.json", import.meta.url), "utf8"));
  assert.notEqual(parseVoiceStatus(fixture), null, "the host reply must parse, or the consent switch stays disabled");
  assert.deepEqual(parseVoiceStatus({ ...fixture, answer: "ready" })?.answer, "ready");
  assert.equal(parseVoiceStatus({ ...fixture, answer: "maybe" }), null);
  const { answer: _dropped, ...without } = fixture;
  assert.equal(parseVoiceStatus(without), null);
});

test("unavailable renders honest text and never a ready chip", () => {
  for (const locale of ["th", "en"] as const) {
    const chip = voiceChip(parseVoiceStatus(base), locale);
    assert.equal(chip.tone, "unavailable");
    assert.equal(chip.text, VOICE_COPY[locale].chipUnavailable);
    assert.notEqual(chip.text, VOICE_COPY[locale].chipReady);
  }
  // Unknown host reply is "unknown", also never ready.
  assert.equal(voiceChip(null, "en").tone, "unknown");
  // State idle with providers unavailable is still not ready.
  assert.notEqual(voiceChip({ ...base, state: "idle" }, "en").tone, "ready");
  // Consent and a registered key alone do not make it ready either.
  assert.notEqual(voiceChip({ ...base, mic_consent: true, ptt_registered: true }, "en").tone, "ready");
  // Ready only when the host says idle with configured providers.
  assert.equal(voiceChip({ ...base, state: "idle", providers: "configured" }, "en").tone, "ready");
});

test("busy states and failures map to their own labels", () => {
  const configured = { ...base, providers: "configured" };
  assert.equal(voiceChip({ ...configured, state: "preparing" }, "en").tone, "busy");
  assert.equal(voiceChip({ ...configured, state: "listening" }, "en").tone, "busy");
  const failed = voiceChip({ ...configured, state: "idle", last_outcome: "failed", failure_stage: "capture", failure_kind: "permission_denied" }, "en");
  assert.equal(failed.tone, "failed");
  assert.match(failed.detail ?? "", /Windows/);
});

test("consent toggle cannot enable without accepting the disclosure", async () => {
  const { invoke, calls } = fakeInvoke({ voice_set_mic_consent: true });
  const controller = createVoiceController(invoke);
  const result = await controller.setConsent(true, false);
  assert.equal(result.kind, "needs_disclosure");
  assert.equal(calls.length, 0, "no host call without acceptance");
  const accepted = await controller.setConsent(true, true);
  assert.deepEqual(accepted, { kind: "ok", enabled: true });
  assert.deepEqual(calls, [{ cmd: "voice_set_mic_consent", args: { enabled: true, consentAccepted: true } }]);
});

test("withdrawing consent needs no disclosure and always reaches the host", async () => {
  const { invoke, calls } = fakeInvoke({ voice_set_mic_consent: false });
  const result = await createVoiceController(invoke).setConsent(false, false);
  assert.deepEqual(result, { kind: "ok", enabled: false });
  assert.deepEqual(calls[0]?.args, { enabled: false, consentAccepted: false });
});

test("host refusal and non-boolean replies give safe errors", async () => {
  const refused = fakeInvoke({ voice_set_mic_consent: new Error("CONSENT_REQUIRED") });
  const r1 = await createVoiceController(refused.invoke).setConsent(true, true);
  assert.equal(r1.kind, "error");
  const odd = fakeInvoke({ voice_set_mic_consent: { weird: 1 } });
  const r2 = await createVoiceController(odd.invoke).setConsent(true, true);
  assert.equal(r2.kind, "error");
});

test("errors render a safe message and never echo unknown text", () => {
  for (const locale of ["th", "en"] as const) {
    assert.equal(describeVoiceError("CONSENT_REQUIRED", locale), VOICE_COPY[locale].errors.CONSENT_REQUIRED);
    assert.match(describeVoiceError("PTT_HOTKEY_REGISTER_FAILED:1409", locale), /1409/);
    const unsafe = describeVoiceError("C:\\Users\\someone\\secret.txt said hello world", locale);
    assert.equal(unsafe, VOICE_COPY[locale].errorGeneric);
    assert.equal(describeVoiceError(new Error("boom <b>x</b>") as unknown as string, locale), VOICE_COPY[locale].errorGeneric);
  }
});

test("PTT switch calls ptt_hotkey_set with the current binding and surfaces host status", async () => {
  const { invoke, calls } = fakeInvoke({
    ptt_hotkey_set: (args: unknown) => ({ ...ptt, ...(args as object), registered: true }),
  });
  const result = await createVoiceController(invoke).setPtt(true, "Ctrl+Alt+V");
  assert.equal(result.kind, "ok");
  assert.deepEqual(calls[0], { cmd: "ptt_hotkey_set", args: { enabled: true, binding: "Ctrl+Alt+V" } });
  const failing = fakeInvoke({ ptt_hotkey_set: new Error("PTT_HOTKEY_TURN_ACTIVE") });
  const bad = await createVoiceController(failing.invoke).setPtt(true, "Ctrl+Alt+V");
  assert.equal(bad.kind, "error");
  const withCode = fakeInvoke({ ptt_hotkey_set: { ...ptt, enabled: true, error_code: "PTT_HOTKEY_REGISTER_FAILED:1409" } });
  const res = await createVoiceController(withCode.invoke).setPtt(true, "Ctrl+Alt+V");
  assert.equal(res.kind, "ok");
  if (res.kind === "ok") assert.equal(res.reply.error_code, "PTT_HOTKEY_REGISTER_FAILED:1409");
});

test("PTT key choices are closed and preserve an existing host binding", () => {
  const choices = ["Ctrl+Alt+V", "Ctrl+Space"];
  assert.deepEqual(PTT_KEY_CHOICES, choices);
  assert.deepEqual(pttKeyOptions(null), choices);
  assert.deepEqual(pttKeyOptions("Ctrl+Space"), choices);
  assert.deepEqual(pttKeyOptions("Ctrl+Alt+V"), choices);
  assert.deepEqual(pttKeyOptions("Ctrl+Alt+P"), ["Ctrl+Alt+P", ...choices]);
  assert.equal(pttKeyOptions("Ctrl+Alt+P").filter((key) => key === "Ctrl+Alt+P").length, 1);
});

test("PTT key selection sends Ctrl+Space for enabled and disabled states", async () => {
  const { invoke, calls } = fakeInvoke({
    ptt_hotkey_set: (args: unknown) => ({ ...ptt, ...(args as { enabled: boolean; binding: string }) }),
  });
  const controller = createVoiceController(invoke);
  assert.equal((await controller.setPtt(true, "Ctrl+Space")).kind, "ok");
  assert.equal((await controller.setPtt(false, "Ctrl+Space")).kind, "ok");
  assert.deepEqual(calls, [
    { cmd: "ptt_hotkey_set", args: { enabled: true, binding: "Ctrl+Space" } },
    { cmd: "ptt_hotkey_set", args: { enabled: false, binding: "Ctrl+Space" } },
  ]);
});

test("PTT registration refusal keeps host state and uses locale-specific error copy", async () => {
  const code = "PTT_HOTKEY_REGISTER_FAILED:1409";
  const reply = { ...ptt, enabled: true, binding: "Ctrl+Space", registered: false, error_code: code };
  const returned = await createVoiceController(fakeInvoke({ ptt_hotkey_set: reply }).invoke)
    .setPtt(true, "Ctrl+Space");
  assert.equal(returned.kind, "ok");
  if (returned.kind === "ok") {
    assert.equal(returned.reply.registered, false);
    for (const locale of ["th", "en"] as const) {
      assert.equal(describeVoiceError(returned.reply.error_code, locale), `${VOICE_COPY[locale].errors.PTT_HOTKEY_REGISTER_FAILED} (${code})`);
    }
  }

  const refused = await createVoiceController(fakeInvoke({ ptt_hotkey_set: new Error(code) }).invoke)
    .setPtt(true, "Ctrl+Space");
  assert.equal(refused.kind, "error");
  if (refused.kind === "error") {
    for (const locale of ["th", "en"] as const) {
      assert.notEqual(describeVoiceError(refused.reason, locale), VOICE_COPY[locale].errorGeneric);
    }
  }
});

test("PTT cross-reservation has specific Thai and English error copy", () => {
  for (const locale of ["th", "en"] as const) {
    const message = describeVoiceError("PTT_HOTKEY_RESERVED_BY_OTHER", locale);
    assert.equal(message, VOICE_COPY[locale].errors.PTT_HOTKEY_RESERVED_BY_OTHER);
    assert.notEqual(message, VOICE_COPY[locale].errorGeneric);
    assert.ok(VOICE_COPY[locale].pttKeyLabel.length > 0);
    assert.ok(VOICE_COPY[locale].pttKeyHelp.length > 0);
    assert.ok(VOICE_COPY[locale].errors.PTT_HOTKEY_RESERVED_BY_OTHER.length > 0);
  }
});

test("load reads status and ptt; a failing host leaves both unknown", async () => {
  const good = fakeInvoke({ voice_status: base, ptt_hotkey_get: ptt });
  assert.deepEqual(await createVoiceController(good.invoke).load(), { status: base, ptt });
  const bad = fakeInvoke({ voice_status: new Error("CAPABILITY_UNAVAILABLE"), ptt_hotkey_get: { nope: 1 } });
  assert.deepEqual(await createVoiceController(bad.invoke).load(), { status: null, ptt: null });
});

test("copy covers both locales with the disclosure points and no cloud toggle", () => {
  for (const locale of ["th", "en"] as const) {
    const c = VOICE_COPY[locale];
    assert.ok(c.disclosurePoints.length >= 4);
    assert.ok(c.accept.length > 0 && c.withdrawHint.length > 0);
    assert.ok(!/cloud|คลาวด์/i.test(c.consentToggle + c.pttToggle));
  }
  assert.deepEqual(Object.keys(VOICE_COPY.th).sort(), Object.keys(VOICE_COPY.en).sort());
});

test("component is mounted next to the hotkey settings and shows no speech or transcript", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /<VoiceSettings locale=\{displayLocale\} \/>/);
  const source = readFileSync(new URL("../src/VoiceSettings.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(source, /transcript|dangerouslySetInnerHTML/i);
  assert.match(source, /aria-modal|<Dialog/);
});

test("settings uses a closed host-bound PTT select and reports registration only from host state", () => {
  const source = readFileSync(new URL("../src/VoiceSettings.tsx", import.meta.url), "utf8");
  assert.match(source, /<select\b[\s\S]*?pttKeyOptions\(ptt\?\.binding \?\? null\)/);
  assert.match(source, /value=\{ptt\?\.binding \?\? ""\}/);
  assert.match(source, /disabled=\{saving \|\| ptt === null\}/);
  assert.match(source, /aria-label=\{copy\.pttKeyLabel\}/);
  assert.doesNotMatch(source, /<input\b[^>]*type=["']text["']/i);
  assert.match(source, /controller\.setPtt\(ptt\?\.enabled === true, binding\)/);
  assert.match(source, /await reload\(\)/);
  assert.match(source, /<kbd>\{ptt\.binding\}<\/kbd> · \{pttStatus\}/);
  assert.match(source, /ptt\.registered \? copy\.pttActive : copy\.pttInactive/);
  assert.equal((source.match(/copy\.pttActive/g) ?? []).length, 1);
});

const turn = {
  mic_ms: 3200, peak_pct: 41, short_input: false, transcript: "ซื้ออะไรดี", answer: "ซื้อ BKB",
  stt_ms: 820, answer_ms: 1900, tts_first_audio_ms: 600,
};

test("configured but never pressed says ready-on-first-press, not 'not installed'", () => {
  const idle = { ...base, state: "idle", providers: "configured", mic_consent: true, ptt_registered: true };
  const chip = voiceChip(idle, "th");
  assert.equal(chip.tone, "ready");
  assert.equal(chip.text, "พร้อม · จะโหลดโมเดลตอนกดครั้งแรก");
  assert.doesNotMatch(chip.text + (chip.detail ?? ""), /ยังไม่ได้ติดตั้ง/);
  // After a press the plain ready text returns; unconfigured keeps the old text.
  assert.equal(voiceChip({ ...idle, last_outcome: "completed" }, "th").text, VOICE_COPY.th.chipReady);
  assert.equal(voiceChip(base, "th").detail, VOICE_COPY.th.chipUnavailableDetail);
  // A failed press with the parts unavailable no longer claims "not installed".
  const failed = voiceChip({ ...base, last_outcome: "failed", failure_stage: "capture", failure_kind: "device_missing" }, "th");
  assert.equal(failed.detail, VOICE_COPY.th.chipUnavailableFailedDetail);
});

test("model warm-up shows loading, then ready, and a cold or failed host keeps the old chips", () => {
  const idle = { ...base, state: "idle", providers: "configured", mic_consent: true, ptt_registered: true };
  const loading = voiceChip({ ...idle, stt_model: "loading" }, "th");
  assert.equal(loading.text, "กำลังโหลดโมเดล...");
  assert.equal(loading.tone, "busy");
  assert.equal(voiceChip({ ...idle, stt_model: "ready", tts_model: "ready" }, "th").text, "พร้อม");
  assert.equal(voiceChip({ ...idle, stt_model: "ready", tts_model: "ready" }, "th").tone, "ready");
  assert.equal(voiceChip({ ...idle, stt_model: "ready", tts_model: "ready" }, "en").text, "Ready");
  assert.equal(voiceChip({ ...idle, stt_model: "cold" }, "th").text, VOICE_COPY.th.chipReadyFirst);
  // A failed last turn still wins, and an unavailable host never claims a loading or ready model.
  assert.equal(voiceChip({ ...idle, stt_model: "ready", last_outcome: "failed", failure_kind: "timeout", failure_stage: "stt" }, "th").tone, "failed");
  assert.equal(voiceChip({ ...base, stt_model: "loading" }, "th").tone, "unavailable");
});

test("settings shows loading until BOTH the speech and the voice model are ready, then ready", () => {
  const idle = { ...base, state: "idle", providers: "configured", mic_consent: true, ptt_registered: true };
  const loadingText = "กำลังโหลดโมเดล...";
  // Either model still loading keeps the loading chip, whatever the other says.
  for (const [stt, tts] of [["loading", "loading"], ["ready", "loading"], ["loading", "ready"], ["cold", "loading"], ["loading", "cold"]]) {
    const chip = voiceChip({ ...idle, stt_model: stt, tts_model: tts }, "th");
    assert.equal(chip.text, loadingText, `${stt}/${tts}`);
    assert.equal(chip.tone, "busy", `${stt}/${tts}`);
  }
  // Ready only when both are ready; one ready and one cold (e.g. the voice gave up) is not "ready".
  assert.equal(voiceChip({ ...idle, stt_model: "ready", tts_model: "ready" }, "th").text, "พร้อม");
  assert.equal(voiceChip({ ...idle, stt_model: "ready", tts_model: "ready" }, "en").text, "Ready");
  assert.equal(voiceChip({ ...idle, stt_model: "ready", tts_model: "cold" }, "th").text, VOICE_COPY.th.chipReadyFirst);
  assert.equal(voiceChip({ ...idle, stt_model: "cold", tts_model: "ready" }, "th").text, VOICE_COPY.th.chipReadyFirst);
  // A failed last turn still wins; an unavailable host never claims a loading TTS model.
  assert.equal(voiceChip({ ...idle, stt_model: "ready", tts_model: "loading", last_outcome: "failed", failure_kind: "timeout", failure_stage: "tts" }, "th").tone, "failed");
  assert.equal(voiceChip({ ...base, tts_model: "loading" }, "th").tone, "unavailable");
});

test("every busy state shows its Thai label and a hint", () => {
  const labels = { preparing: "กำลังเตรียม", listening: "กำลังฟัง", transcribing: "กำลังถอดเสียง", answering: "กำลังคิดคำตอบ", speaking: "กำลังพูด" };
  for (const [state, label] of Object.entries(labels)) {
    const chip = voiceChip({ ...base, providers: "configured", state }, "th");
    assert.equal(chip.text, label);
    assert.ok(chip.detail && chip.detail.length > 0);
  }
  assert.match(voiceChip({ ...base, providers: "configured", state: "preparing" }, "th").detail ?? "", /10-20/);
});

test("last outcome names the failing stage and reason in plain Thai", () => {
  assert.equal(outcomeLine({ ...base, last_outcome: null }, "th"), null);
  assert.equal(outcomeLine(null, "th"), null);
  const done = outcomeLine({ ...base, last_outcome: "completed" }, "th");
  assert.equal(done?.failed, false);
  const failed = outcomeLine({ ...base, last_outcome: "failed", failure_stage: "stt", failure_kind: "timeout" }, "th");
  assert.equal(failed?.failed, true);
  assert.match(failed?.text ?? "", /ขั้นถอดเสียง/);
  assert.match(failed?.text ?? "", /ใช้เวลานานเกินไป/);
  assert.match(outcomeLine({ ...base, last_outcome: "mic_consent_off" }, "th")?.text ?? "", /ยังไม่ได้อนุญาต/);
});

test("last turn parser is exact and null (outside demo mode) hides the panel", () => {
  assert.deepEqual(parseLastTurn(turn), turn);
  assert.equal(parseLastTurn(null), null);
  assert.equal(parseLastTurn({ ...turn, extra: 1 }), null);
  assert.equal(parseLastTurn({ ...turn, mic_ms: -1 }), null);
  assert.equal(parseLastTurn({ ...turn, transcript: 5 }), null);
  const { answer: _gone, ...without } = turn;
  assert.equal(parseLastTurn(without), null);
});

test("last turn view shows audio level, transcript, answer and timings; empty STT is explained", () => {
  const view = lastTurnView(turn, "th");
  assert.match(view.mic, /3\.2 วินาที/);
  assert.match(view.mic, /41%/);
  assert.equal(view.heard, 'ได้ยินว่า: "ซื้ออะไรดี"');
  assert.equal(view.answer, "คำตอบ: ซื้อ BKB");
  assert.match(view.times ?? "", /ถอดเสียง 820 ms/);
  assert.match(view.times ?? "", /คิดคำตอบ 1,900 ms/);
  assert.match(view.times ?? "", /เสียงแรกพร้อม 600 ms/);
  const empty = lastTurnView({ ...turn, transcript: "", answer: null, answer_ms: null, tts_first_audio_ms: null }, "th");
  assert.match(empty.heard, /ไม่ได้ยินเป็นคำพูด \(เสียงสั้นหรือเบาเกินไป\)/);
  assert.match(empty.mic, /3\.2 วินาที/, "audio arrival is shown even when STT is empty");
  assert.match(lastTurnView({ ...turn, peak_pct: 0 }, "th").mic, /เงียบสนิท/);
  assert.match(lastTurnView({ ...turn, short_input: true, mic_ms: null, peak_pct: null }, "th").mic, /กดสั้นเกินไป/);
});

test("controller polls the status and the last turn separately; the status never carries text", async () => {
  const { invoke, calls } = fakeInvoke({ voice_status: base, voice_last_turn: turn });
  const controller = createVoiceController(invoke);
  assert.deepEqual(await controller.loadStatus(), base);
  assert.deepEqual(await controller.loadLastTurn(), turn);
  assert.deepEqual(calls.map((call) => call.cmd), ["voice_status", "voice_last_turn"]);
  // Outside demo mode the host returns null; a failing call also hides the panel.
  assert.equal(await createVoiceController(fakeInvoke({ voice_last_turn: null }).invoke).loadLastTurn(), null);
  assert.equal(await createVoiceController(fakeInvoke({ voice_last_turn: new Error("x") }).invoke).loadLastTurn(), null);
  // A status that grows a text field is rejected, so transcripts cannot leak through it.
  assert.equal(parseVoiceStatus({ ...base, transcript: "hello" }), null);
});

test("the section polls every 500 ms only while visible and stops on unmount", () => {
  const source = readFileSync(new URL("../src/VoiceSettings.tsx", import.meta.url), "utf8");
  assert.match(source, /VOICE_POLL_MS = 500/);
  assert.match(source, /document\.visibilityState !== "visible"/);
  assert.match(source, /clearInterval/);
});
