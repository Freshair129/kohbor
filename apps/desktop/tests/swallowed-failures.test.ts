import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  buildCommandFailedPayload,
  createUiStateLogger,
  isUiLogHostSafe,
} from "../src/logs/frontend.ts";

const siteFiles = [
  { file: "shell/AccountFlyout.tsx", pairs: [["account", "sign_in"], ["account", "sign_out"]] },
  { file: "shell/updateStatusStore.ts", pairs: [["update", "status_poll"], ["update", "status_refresh"]] },
  { file: "main.tsx", pairs: [["enemy_timers", "start"], ["enemy_timers", "set_level"], ["enemy_timers", "reset"]] },
  { file: "live/useLastSeen.ts", pairs: [["last_seen", "clear"]] },
  { file: "packs/BoosterCard.tsx", pairs: [["packs", "booster_test"]] },
  { file: "packs/PackLibrary.tsx", pairs: [["packs", "audition"]] },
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
    // Pure modules that node tests import directly (no Tauri/log imports allowed): left untouched on purpose.
    "audioPrefs.ts",
    "adviceModel.ts",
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
