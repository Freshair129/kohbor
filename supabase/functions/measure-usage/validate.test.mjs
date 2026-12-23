// node --test --test-isolation=none supabase/functions/measure-usage/validate.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { BOUNDS, CONTROLS, ENUMS, EVENTS, MODELS, parseRequest } from "./validate.ts";

const spec = JSON.parse(readFileSync(new URL("../../../docs/data/measure-usage-events.json", import.meta.url), "utf8"));
const base = { time: "2026-12-24T10:00Z", installation_id: "a".repeat(32), consent_version: 1, context: { app_version: "0.4.0-alpha.9", channel: "alpha" } };
const ev = (event, data) => ({ event, ...base, data });
const ai = {
  day: "2026-12-24", surface: "analytics_chat", route: "byok_cloud", provider: "anthropic", model: "other",
  actions: 2, calls: 5, calls_failed: 1, calls_cancelled: 0, input_tokens: 41200, output_tokens: 900,
  cache_read_tokens: null, cache_write_tokens: null, reasoning_tokens: null, cost_nano_usd: 210000000, cost_complete: true,
  digest_tokens_est: 3000, history_tokens_est: 100, tool_calls: { get_lane: 2 }, duration_ms: { median: 900, p95: 2000 },
  first_byte_ms_median: 300, prompt_version: "3",
};

test("the code mirrors the spec", () => {
  assert.deepEqual(ENUMS, spec.enums);
  assert.deepEqual(EVENTS, spec.events);
  assert.deepEqual(BOUNDS, spec.bounds);
  assert.deepEqual([...CONTROLS], spec.controls);
  assert.deepEqual([...MODELS], spec.models);
});

test("accepts the closed list", () => {
  for (const [name, data] of [
    ["active_day", { day: "2026-12-24" }], ["app_run", { minutes: 42 }], ["first_run", { day: "2026-12-01" }],
    ["page_day", { day: "2026-12-24", page: "live", seconds: 60, controls: {} }],
    ["module_day", { day: "2026-12-24", modules: { voice: "off", gsi: "on" } }], ["ai_usage_day", ai],
  ]) assert.ok(parseRequest(ev(name, data)), name);
  assert.ok(parseRequest({ kind: "consent", installation_id: base.installation_id, purpose: "P-USAGE", state: "granted", consent_version: 1, time: base.time }));
  assert.ok(parseRequest({ kind: "delete", installation_id: base.installation_id, purpose: "P-USAGE" }));
});

test("rejects anything outside it", () => {
  for (const bad of [
    ev("active_day", { day: "2026-13-01" }), ev("active_day", { day: "2026-12-24", hero: "x" }), ev("app_run", { minutes: 0 }),
    ev("page_day", { day: "2026-12-24", page: "live", seconds: 60, controls: { "packs.install": 1 } }),
    ev("page_day", { day: "2026-12-24", page: "secret", seconds: 60, controls: {} }),
    ev("module_day", { day: "2026-12-24", modules: { voice: "maybe" } }),
    ev("ai_usage_day", { ...ai, model: "my-local-model" }), ev("ai_usage_day", { ...ai, provider: "https://x" }),
    ev("ai_usage_day", { ...ai, calls: 4, calls_failed: 0 }), ev("ai_usage_day", { ...ai, calls_failed: 6 }),
    ev("ai_usage_day", { ...ai, question: "?" }), ev("constructor", { day: "2026-12-24" }),
    { ...ev("app_run", { minutes: 1 }), ip: "1.2.3.4" }, { kind: "delete", installation_id: base.installation_id, purpose: "P-HEALTH" },
  ]) assert.equal(parseRequest(bad), null, JSON.stringify(bad).slice(0, 120));
});
