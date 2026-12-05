import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const model = await import("../src/adviceModel.ts");
const { parseAdviceReply, adviceView, createAdviceController, ADVICE_COPY, ADVICE_MAX_CHARS } = model;

/** Recording stand-in for the Tauri invoke bridge (same convention as voice-settings.test.ts). */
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

test("the reply parser accepts only the closed shapes", () => {
  assert.deepEqual(parseAdviceReply({ status: "ready", language: "en", text: "Buy a ward" }),
    { status: "ready", language: "en", text: "Buy a ward" });
  assert.deepEqual(parseAdviceReply({ status: "unavailable", reason: "not_configured" }),
    { status: "unavailable", reason: "not_configured" });
  assert.deepEqual(parseAdviceReply({ status: "cancelled", reason: "critical_preempt" }),
    { status: "cancelled", reason: "critical_preempt" });
  assert.deepEqual(parseAdviceReply({ status: "too_long" }), { status: "too_long" });
  assert.deepEqual(parseAdviceReply({ status: "empty" }), { status: "empty" });
  assert.equal(parseAdviceReply({ status: "ready", language: "en" }), null);
  assert.equal(parseAdviceReply({ status: "ready", language: "en", text: "" }), null);
  assert.equal(parseAdviceReply({ status: "ready", language: "en", text: "x", extra: 1 }), null);
  assert.equal(parseAdviceReply({ status: "unavailable", reason: "boom" }), null);
  assert.equal(parseAdviceReply({ status: "unavailable", reason: "timeout", text: "leak" }), null);
  assert.equal(parseAdviceReply({ status: "cancelled", reason: "x" }), null);
  assert.equal(parseAdviceReply({ status: "maybe" }), null);
  assert.equal(parseAdviceReply(null), null);
  assert.equal(parseAdviceReply("ready"), null);
});

test("unavailable and unknown never show advice text, in both languages", () => {
  for (const locale of ["th", "en"] as const) {
    const c = ADVICE_COPY[locale];
    const unavailable = adviceView({ kind: "reply", reply: { status: "unavailable", reason: "unavailable" } }, locale);
    assert.equal(unavailable.tone, "unavailable");
    assert.equal(unavailable.text, c.unavailable.unavailable);
    assert.equal(unavailable.answer, null);
    assert.equal(adviceView({ kind: "error", reason: "SECRET raw error" }, locale).text.includes("SECRET"), false);
    assert.equal(adviceView({ kind: "error", reason: "x" }, locale).answer, null);
    assert.equal(adviceView({ kind: "invalid" }, locale).answer, null);
    assert.equal(adviceView(null, locale).tone, "idle");
    const ready = adviceView({ kind: "reply", reply: { status: "ready", language: "en", text: "Buy a ward" } }, locale);
    assert.equal(ready.tone, "ready");
    assert.equal(ready.answer, "Buy a ward");
  }
});

test("every unavailable, cancelled and refusal state has Thai and English copy", () => {
  const reasons = ["unavailable", "not_configured", "preparing", "missing_model", "timeout"];
  const cancels = ["critical_preempt", "superseded", "user_cancel"];
  for (const locale of ["th", "en"] as const) {
    const c = ADVICE_COPY[locale];
    for (const r of reasons) assert.ok((c.unavailable as Record<string, string>)[r]?.length > 0, `${locale} ${r}`);
    for (const r of cancels) assert.ok((c.cancelled as Record<string, string>)[r]?.length > 0, `${locale} ${r}`);
    assert.ok(c.tooLong.length > 0 && c.askButton.length > 0 && c.cancelButton.length > 0);
  }
  assert.match(ADVICE_COPY.th.askButton, /[฀-๿]/);
});

test("request sends only the trimmed question (or null) and parses the reply", async () => {
  const { invoke, calls } = fakeInvoke({ advice_request: { status: "ready", language: "th", text: "ซื้อวอร์ด" } });
  const c = createAdviceController(invoke);
  const out = await c.request("  what next  ");
  assert.deepEqual(calls, [{ cmd: "advice_request", args: { question: "what next" } }]);
  assert.equal(out.kind, "reply");
  await c.request("   ");
  assert.deepEqual(calls[1], { cmd: "advice_request", args: { question: null } });
});

test("an over-long question is refused locally and the host is not called", async () => {
  const { invoke, calls } = fakeInvoke({ advice_request: { status: "ready", language: "en", text: "x" } });
  const c = createAdviceController(invoke);
  const out = await c.request("a".repeat(ADVICE_MAX_CHARS + 1));
  assert.deepEqual(out, { kind: "reply", reply: { status: "too_long" } });
  assert.equal(calls.length, 0);
});

test("a host failure or a drifted reply becomes a safe state without raw text", async () => {
  const failing = createAdviceController(fakeInvoke({ advice_request: new Error("CAPABILITY_UNAVAILABLE") }).invoke);
  const e = await failing.request("q");
  assert.equal(e.kind, "error");
  const drift = createAdviceController(fakeInvoke({ advice_request: { status: "ready", language: "en", text: "t", more: 1 } }).invoke);
  assert.deepEqual(await drift.request("q"), { kind: "invalid" });
});

test("cancel calls advice_cancel and never throws", async () => {
  const { invoke, calls } = fakeInvoke({ advice_cancel: null });
  await createAdviceController(invoke).cancel();
  assert.deepEqual(calls, [{ cmd: "advice_cancel", args: undefined }]);
  await createAdviceController(fakeInvoke({ advice_cancel: new Error("x") }).invoke).cancel();
});

test("the renderer bound equals the host bound", () => {
  const rust = readFileSync(new URL("../src-tauri/src/voice/manual_advice.rs", import.meta.url), "utf8");
  const m = /MAX_ADVICE_REQUEST_CHARS: usize = (\d+);/.exec(rust);
  assert.ok(m, "host constant not found");
  assert.equal(ADVICE_MAX_CHARS, Number(m[1]));
});

test("the component is mounted next to VoiceSettings and uses only the bridge and model", () => {
  const app = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
  assert.match(app, /<VoiceSettings locale=\{displayLocale\} \/><AdviceSettings locale=\{displayLocale\} \/>/);
  const comp = readFileSync(new URL("../src/AdviceSettings.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(comp, /console\.|localStorage|sessionStorage|fetch\(/);
});
