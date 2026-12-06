import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const model = await import("../src/voiceModel.ts");
const {
  parseVoiceStatus, parsePttReply, voiceChip, describeVoiceError, createVoiceController, VOICE_COPY,
} = model;

const base = {
  state: "unavailable", providers: "unavailable", answer: "unavailable", mic_consent: false, ptt_registered: false,
  last_outcome: null, failure_stage: null, failure_kind: null,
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
