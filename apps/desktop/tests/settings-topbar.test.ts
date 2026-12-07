import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { copy } from "../src/copy.ts";
import { SETTINGS_SECTIONS } from "../src/settings/settingsModel.ts";
import { topbarReaderEnabledFromHost } from "../src/settings/topbarReaderModel.ts";

const src = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");

test("top-bar reader setting accepts only the host's boolean result", () => {
  assert.equal(topbarReaderEnabledFromHost(true), true);
  assert.equal(topbarReaderEnabledFromHost(false), false);
  assert.equal(topbarReaderEnabledFromHost(undefined), true);
  assert.equal(topbarReaderEnabledFromHost({ topbar_reader_enabled: false }), true);
});

test("top-bar life reading has its own default-on host-persisted setting", () => {
  const section = SETTINGS_SECTIONS.find((entry) =>
    (entry.controlIds as readonly string[]).includes("topbarReader"));
  assert.ok(section, "top-bar reader control is registered");
  assert.ok((section.componentIds as readonly string[]).includes("topbarReader"), "top-bar setting renderer is registered separately");
  assert.equal(copy("th").shell.topbarReaderLabel, "อ่านแถบฮีโร่ด้านบนระหว่างเกม");
  assert.equal(copy("en").shell.topbarReaderLabel, "Read the in-game hero bar");

  const model = src("settings/topbarReaderModel.ts");
  const hook = src("settings/useTopbarReaderSetting.ts");
  const component = src("settings/TopbarReaderSetting.tsx");
  const settingsPage = src("settings/SettingsPage.tsx");
  assert.match(model, /TOPBAR_READER_DEFAULT_ENABLED\s*=\s*true/);
  assert.match(hook, /topbar_reader_setting_get/);
  assert.match(hook, /topbar_reader_setting_set/);
  assert.doesNotMatch(hook, /settings_get/);
  assert.doesNotMatch(hook, /localStorage/);
  assert.match(component, /อ่านแถบฮีโร่ด้านบนระหว่างเกม|topbarReaderLabel/);
  assert.match(settingsPage, /<TopbarReaderSetting\b/);
});
