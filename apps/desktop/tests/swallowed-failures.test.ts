import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  buildCommandFailedPayload,
  createUiStateLogger,
  isUiLogHostSafe,
} from "../src/logs/frontend.ts";
import { createAdviceController } from "../src/adviceModel.ts";
import { AUDIO_FAILURE_ACTIONS, createAudioPrefsClient } from "../src/audioPrefs.ts";

const siteFiles = [
  { file: "shell/AccountFlyout.tsx", pairs: [["account", "sign_in"], ["account", "sign_out"]] },
  { file: "shell/updateStatusStore.ts", pairs: [["update", "status_poll"], ["update", "status_refresh"]] },
  { file: "main.tsx", pairs: [["enemy_timers", "start"], ["enemy_timers", "set_level"], ["enemy_timers", "reset"]] },
  { file: "live/useLastSeen.ts", pairs: [["last_seen", "clear"]] },
  { file: "packs/BoosterCard.tsx", pairs: [["packs", "booster_test"]] },
  { file: "packs/PackLibrary.tsx", pairs: [["packs", "audition"]] },
  { file: "adviceModel.ts", pairs: [], callbackActions: ["cancel"] },
  { file: "audioPrefs.ts", pairs: [], callbackActions: AUDIO_FAILURE_ACTIONS },
] as const;

const sourceOf = (file: string) => readFileSync(new URL(`../src/${file}`, import.meta.url), "utf8");

test("command_failed emits the fixed action payload for each failed command", () => {
  const payload = buildCommandFailedPayload({ surface: "account", action: "sign_in" });
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const logger = createUiStateLogger((command, args) => { calls.push({ command, args }); return Promise.resolve(); }, () => 0);

  logger("command_failed", payload);
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0], { command: "log_frontend", args: {
    level: "info", module: "ui", msg: "command.failed",
    fields: { ...payload, ui_event: "command.failed" },
  } });
  assert.ok(isUiLogHostSafe(calls[0]?.args));

  logger("command_failed", payload);
  assert.equal(calls.length, 2, "identical command failures are actions and are never deduplicated");
});

test("every approved surface and action pair is host safe", () => {
  for (const { pairs } of siteFiles) {
    for (const [surface, action] of pairs) {
      const payload = buildCommandFailedPayload({ surface, action });
      assert.ok(isUiLogHostSafe({ level: "info", module: "ui", msg: "command.failed",
        fields: { ...payload, ui_event: "command.failed" } }), `${surface}/${action}`);
    }
  }
});

test("injected failure callbacks keep every pure-module catch attached", () => {
  for (const { file, callbackActions = [] } of siteFiles) {
    if (callbackActions.length === 0) continue;
    const source = sourceOf(file);
    const pattern = file === "adviceModel.ts"
      ? /onFailure\?\.\("([^"]+)"\)/g
      : /(?:ports|this\.client)\.reportFailure\?\.\("([^"]+)"\)/g;
    const actual = [...source.matchAll(pattern)].map((match) => match[1]);
    assert.equal(actual.length, callbackActions.length, `${file} callback count`);
    assert.deepEqual(actual, callbackActions, `${file} failure actions`);
  }
});

test("injected failure reporters preserve best-effort advice cancel and prefs unknown state", async () => {
  const adviceCalls: string[] = [];
  await createAdviceController(async () => { throw new Error("x"); }, (action) => adviceCalls.push(action)).cancel();
  assert.deepEqual(adviceCalls, ["cancel"]);
  await createAdviceController(async () => { throw new Error("x"); }).cancel();

  const audioCalls: string[] = [];
  const client = createAudioPrefsClient({
    invoke: async () => { throw new Error("x"); },
    listen: async () => () => {},
    reportFailure: (action) => audioCalls.push(action),
  });
  assert.equal(await client.get(), null);
  assert.deepEqual(audioCalls, ["prefs_invoke"]);
});

test("injected failure action values are host safe", () => {
  for (const [surface, action] of [
    ...AUDIO_FAILURE_ACTIONS.map((action) => ["audio", action] as const),
    ["advice", "cancel"] as const,
  ]) {
    const payload = buildCommandFailedPayload({ surface, action });
    assert.ok(isUiLogHostSafe({ level: "info", module: "ui", msg: "command.failed",
      fields: { ...payload, ui_event: "command.failed" } }), `${surface}/${action}`);
  }
});

test("pure modules stay logger-free and impure callers wire their approved surfaces", () => {
  const advice = sourceOf("adviceModel.ts");
  const audio = sourceOf("audioPrefs.ts");
  assert.doesNotMatch(advice, /import .*?["'](?:\.\/logs|[^"']*logs\/frontend)["']/);
  assert.doesNotMatch(audio, /import .*?["'](?:\.\/logs|[^"']*logs\/frontend)["']/);

  assert.match(sourceOf("AdviceSettings.tsx"), /logUiState\("command_failed",\s*\{\s*surface:\s*"advice",\s*action\s*\}\)/);
  assert.match(sourceOf("runtime.ts"), /logUiState\("command_failed",\s*\{\s*surface:\s*"audio",\s*action\s*\}\)/);
});

test("command_failed remains attached to each listed swallow site with literal fields", () => {
  for (const { file, pairs } of siteFiles) {
    const source = sourceOf(file);
    const calls = [...source.matchAll(/logUiState\("command_failed",\s*\{([^}]*)\}\)/g)];
    assert.equal(calls.length, pairs.length, `${file} call-site count`);
    const actual = calls.map((call) => {
      const match = /^\s*surface:\s*"([^"]+)"\s*,\s*action:\s*"([^"]+)"\s*$/.exec(call[1] ?? "");
      assert.ok(match, `${file} must pass string literals for surface and action`);
      return [match[1], match[2]];
    });
    assert.deepEqual(actual, pairs, `${file} surface/action pairs`);
  }
});

test("protected catch sites do not gain command_failed logging", () => {
  for (const file of [
    "orb/OrbStage.tsx",
    "orb/OrbSettings.tsx",
    "analytics/AnalyticsPage.tsx",
    "account/useGateLocale.ts",
    "settings/useTopbarReaderSetting.ts",
    "live/collection.ts",
  ]) {
    assert.doesNotMatch(sourceOf(file), /logUiState\("command_failed"/, file);
  }

  const audioPrefs = sourceOf("audioPrefs.ts");
  assert.ok(audioPrefs.includes("this.operationQueue = result.catch(() => {});"));
  const main = sourceOf("main.tsx");
  assert.ok(main.includes("void emitOverlayReady().catch(() => {});"));
  assert.ok(main.includes("void emitOverlayVisibility(visible).catch(() => {});"));
  const lastSeen = sourceOf("live/useLastSeen.ts");
  assert.ok(lastSeen.includes("try { return typeof window === \"undefined\" ? null : window.localStorage; } catch { return null; }"));
});
