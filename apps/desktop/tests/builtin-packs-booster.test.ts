import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (context.parentURL?.includes("/apps/desktop/src/")
      && specifier.startsWith(".")
      && !/\.[a-z0-9]+$/iu.test(specifier)) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const { parseMediaPackSummaries } = await import("../src/mediaPackSummaries.ts");
const { mapPackSummaries } = await import("../src/packs/model.ts");
const { deriveStoreLibrary } = await import("../src/store/storeModel.ts");
const { parseBoosterStatus, boosterToggleAllowed } = await import("../src/packs/boosterModel.ts");
const { boosterCopy } = await import("../src/copy.ts");

const row = (installId: string, builtin: unknown) => ({
  install_id: installId, package_id: "voice-pack", revision: 1, active: false, pending: false,
  display_name: "Pack", problem: null, cover_url: null, event_count: 1, binding_count: 1, variant_count: 1,
  banner_count: 0, bindings: [{ event_id: "hero_kill", tier: null, selection: null, variant_count: 1, banner_count: 0 }],
  authority_class: "local_import", publisher_claim: null, installed_at: null, size_bytes: null, game_id: "dota2",
  presentation: null, equipped_slot: null, pack_kind: "basic", builtin,
});

test("1.3.0 summaries carry the built-in flag and 1.2.0 rows default to not built in", () => {
  const parsed = parseMediaPackSummaries({ schema_version: "1.3.0", records: [row("ins_0000000001", true), row("ins_0000000002", false)] });
  assert.ok(parsed);
  const packs = mapPackSummaries(parsed!);
  assert.deepEqual(packs.map(pack => pack.builtin), [true, false]);
  assert.equal(packs[0]!.authorityClass, "local_import", "built in is a label, not a publisher authority");
  const { builtin: _drop, ...legacy } = row("ins_0000000003", true);
  const older = parseMediaPackSummaries({ schema_version: "1.2.0", records: [legacy] });
  assert.equal(mapPackSummaries(older!)[0]!.builtin, false);
});

test("1.3.0 rejects a missing or non-boolean built-in flag and 1.2.0 rejects the extra key", () => {
  const { builtin: _drop, ...missing } = row("ins_0000000001", true);
  assert.equal(parseMediaPackSummaries({ schema_version: "1.3.0", records: [missing] }), null);
  assert.equal(parseMediaPackSummaries({ schema_version: "1.3.0", records: [row("ins_0000000001", "yes")] }), null);
  assert.equal(parseMediaPackSummaries({ schema_version: "1.2.0", records: [row("ins_0000000001", true)] }), null);
});

test("built-in packs never appear in the store library", () => {
  const parsed = parseMediaPackSummaries({ schema_version: "1.3.0", records: [row("ins_0000000001", true), row("ins_0000000002", false)] });
  const library = deriveStoreLibrary(mapPackSummaries(parsed!));
  assert.deepEqual(library.map(item => item.installId), ["ins_0000000002"]);
});

const status = {
  schema_version: "1.0.0", enabled: false, gain_db: 6, max_gain_db: 12, available: true, reason: null,
  sounds: ["blink", "arcane"], custom_wav: null, recommended_gsi: { throttle: 0.1, buffer: 0 },
};

test("booster status parses strictly and the switch follows availability", () => {
  const parsed = parseBoosterStatus(status);
  assert.equal(parsed?.gainDb, 6);
  assert.deepEqual(parsed?.recommendedGsi, { throttle: 0.1, buffer: 0 });
  assert.equal(boosterToggleAllowed(parsed), true);
  const unavailable = parseBoosterStatus({ ...status, available: false, reason: "GAME_NOT_FOUND", sounds: [] });
  assert.equal(boosterToggleAllowed(unavailable), false, "cannot enable without the game sound");
  assert.equal(boosterToggleAllowed({ ...unavailable!, enabled: true }), true, "turning off is always allowed");
  assert.equal(parseBoosterStatus({ ...status, gain_db: 40 }), null);
  assert.equal(parseBoosterStatus({ ...status, sounds: ["other"] }), null);
  assert.equal(parseBoosterStatus({ ...status, reason: "C:\path" }), null);
  assert.equal(boosterToggleAllowed(null), false);
});

test("booster copy exists in Thai and English with every host reason", () => {
  for (const locale of ["th", "en"] as const) {
    const text = boosterCopy(locale);
    for (const reason of ["GAME_NOT_FOUND", "VPK_UNREADABLE", "BLINK_SOUND_UNREADABLE", "CAPABILITY_UNAVAILABLE"]) {
      assert.ok(text.reasons[reason], `${locale} ${reason}`);
    }
    assert.match(text.latency(0.1, 0), /0\.1/u);
  }
  assert.match(boosterCopy("th").title, /Blink/u);
});
