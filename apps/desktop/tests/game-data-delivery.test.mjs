import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  DELIVERY_REJECTED_CODES, deliveryDate, deliveryRow, deliveryRunning, deliveryStamp, deliveryState,
  disclosureDue, parseDeliveryView,
} from "../src/gamedata/deliveryModel.mjs";
import { GAME_DATA_DELIVERY_COPY } from "../src/copy.ts";

const source = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

const raw = (over = {}) => ({
  build: 6997, enabled: true, disclosure_seen: true, host: "x", set: "none", phase: "idle", code: null,
  fetched_files: 0, fetched_bytes: 0, failed_files: 0, fetched_at: null, ...over,
});
const view = (over = {}) => parseDeliveryView(raw(over));

test("the host view is read strictly and anything else is unknown", () => {
  assert.equal(parseDeliveryView(null), null);
  assert.equal(parseDeliveryView([]), null);
  assert.equal(parseDeliveryView("idle"), null);
  for (const bad of [
    { build: "6997" }, { build: -1 }, { enabled: "yes" }, { disclosure_seen: 1 }, { set: "everything" }, { phase: "paused" },
    { code: 5 }, { code: "Network Error!" }, { fetched_files: null }, { fetched_bytes: 1.5 }, { failed_files: -2 }, { fetched_at: "now" },
  ]) assert.equal(parseDeliveryView(raw(bad)), null, JSON.stringify(bad));
  const ok = parseDeliveryView(raw({ set: "cache", fetched_at: 1767225600, fetched_files: 58 }));
  assert.equal(ok.set, "cache");
  assert.equal(ok.fetchedAt, 1767225600);
  assert.equal(ok.disclosureSeen, true);
  assert.equal(parseDeliveryView(raw()).fetchedAt, null);
});

test("each host state maps to exactly one page state, and no state claims data the host did not report", () => {
  assert.equal(deliveryState(null).kind, "unknown");
  assert.equal(deliveryState(view({ set: "installer" })).kind, "installer");
  assert.equal(deliveryState(view({ set: "installer", phase: "loading" })).kind, "installer");
  const cache = deliveryState(view({ set: "cache", fetched_at: 1767225600, phase: "done" }));
  assert.deepEqual([cache.kind, cache.fetchedAt, cache.retry], ["downloaded", 1767225600, false]);
  assert.equal(deliveryState(view({ phase: "loading" })).kind, "downloading");
  assert.equal(deliveryState(view({ phase: "waiting_match" })).kind, "waiting");
  assert.equal(deliveryState(view({ set: "partial", phase: "loading" })).kind, "downloading");
  assert.equal(deliveryState(view({ enabled: false, code: "switched_off" })).kind, "off");
  assert.equal(deliveryState(view({ enabled: false })).kind, "off");
  assert.deepEqual(deliveryState(view({ code: "no_data_key" })), { kind: "unavailable", code: "no_data_key", retry: false, fetchedAt: null });
  assert.deepEqual(deliveryState(view({ phase: "failed", code: "manifest_missing" })), { kind: "not_published", code: "manifest_missing", retry: false, fetchedAt: null });
  assert.equal(deliveryState(view()).kind, "none");
});

test("failures offer a retry and keep their reason code; refused files are told apart from network failures", () => {
  for (const code of ["network", "timeout", "http_error", "too_large", "not_sent", "store_failed", "file_missing"]) {
    const state = deliveryState(view({ phase: "failed", code }));
    assert.deepEqual([state.kind, state.code, state.retry], ["failed", code, true], code);
  }
  for (const code of DELIVERY_REJECTED_CODES) {
    const state = deliveryState(view({ phase: "failed", code }));
    assert.deepEqual([state.kind, state.code, state.retry], ["rejected", code, true], code);
  }
  for (const code of ["bad_signature", "file_hash", "file_size", "not_png", "lower_sequence", "other_build", "manifest_contract", "cache_changed"]) {
    assert.ok(DELIVERY_REJECTED_CODES.has(code), code);
  }
  assert.equal(DELIVERY_REJECTED_CODES.has("network"), false);
  // A held set is not hidden by a later failure.
  const kept = deliveryState(view({ set: "cache", fetched_at: 5, phase: "failed", code: "network" }));
  assert.equal(kept.kind, "downloaded");
});

test("the row says nothing the page can already say better", () => {
  const row = (v, textAvailable = false) => deliveryRow(deliveryState(v), textAvailable);
  assert.deepEqual(row(view({ phase: "loading" })), { message: "downloading", action: null });
  assert.deepEqual(row(view({ phase: "waiting_match" })), { message: "waiting", action: null });
  assert.deepEqual(row(view({ phase: "failed", code: "timeout" })), { message: "failed", action: "retry" });
  assert.deepEqual(row(view({ phase: "failed", code: "bad_signature" })), { message: "rejected", action: "retry" });
  assert.deepEqual(row(view({ phase: "failed", code: "manifest_missing" })), { message: "not_published", action: null });
  assert.deepEqual(row(view({ enabled: false, code: "switched_off" })), { message: "off", action: "settings" });
  // With a text set already in use, names are not unit ids, so the "off" sentence would be false.
  assert.deepEqual(row(view({ enabled: false, code: "switched_off" }), true), { message: null, action: null });
  // Nothing requested in this build, the installer's set, or no answer: the page keeps its own row.
  for (const v of [view({ code: "no_data_key" }), view({ set: "installer" }), view({ set: "cache", fetched_at: 3 }), null, view()]) {
    assert.deepEqual(row(v), { message: null, action: null });
  }
});

test("the first-view disclosure is due only while a download can happen and was not acknowledged", () => {
  assert.equal(disclosureDue(view({ disclosure_seen: false })), true);
  assert.equal(disclosureDue(view({ disclosure_seen: false, phase: "loading" })), true);
  assert.equal(disclosureDue(view({ disclosure_seen: true })), false);
  assert.equal(disclosureDue(view({ disclosure_seen: false, enabled: false })), false);
  assert.equal(disclosureDue(view({ disclosure_seen: false, code: "no_data_key" })), false);
  assert.equal(disclosureDue(view({ disclosure_seen: false, set: "installer" })), false);
  assert.equal(disclosureDue(null), false);
});

test("the read stamp moves when delivered files may have changed and holds while a round runs", () => {
  const idle = view();
  const running = view({ phase: "loading" });
  const running2 = view({ phase: "loading", fetched_files: 12, fetched_bytes: 9000 });
  assert.equal(deliveryStamp(running), deliveryStamp(running2));
  const done = view({ set: "cache", phase: "done", fetched_at: 1767225600, fetched_files: 58 });
  assert.notEqual(deliveryStamp(done), deliveryStamp(running));
  assert.notEqual(deliveryStamp(done), deliveryStamp(idle));
  assert.equal(deliveryStamp(done), deliveryStamp(view({ set: "cache", phase: "done", fetched_at: 1767225600, fetched_files: 58 })));
  assert.notEqual(deliveryStamp(done), deliveryStamp(view({ set: "cache", phase: "done", fetched_at: 1767225700, fetched_files: 58 })));
  assert.equal(deliveryRunning(running), true);
  assert.equal(deliveryRunning(view({ phase: "waiting_match" })), true);
  assert.equal(deliveryRunning(idle), false);
  assert.equal(deliveryRunning(null), false);
});

test("a failed image download with names in use does not claim names come from unit ids", () => {
  const text = GAME_DATA_DELIVERY_COPY;
  for (const locale of ["th", "en"]) {
    assert.ok(text[locale].failedImages("network").includes("network"));
    assert.notEqual(text[locale].failedImages("network"), text[locale].failed("network"));
  }
  assert.match(source("../src/gamedata/DeliveryRow.tsx"), /textAvailable \? text\.failedImages/);
});

test("a code with a digit is still read, and the stamp tells apart two rounds of the same set", () => {
  assert.equal(view({ code: "x2_check" }).code, "x2_check");
  const a = view({ set: "partial", fetched_at: 7, fetched_files: 2, fetched_bytes: 100, failed_files: 1 });
  const b = view({ set: "partial", fetched_at: 7, fetched_files: 4, fetched_bytes: 300, failed_files: 1 });
  assert.notEqual(deliveryStamp(a), deliveryStamp(b));
  const hook = source("../src/gamedata/useGameDataDelivery.ts");
  assert.match(hook, /epoch\.current \+= 1/);
});

test("the fetch date is a local calendar date or nothing", () => {
  assert.match(deliveryDate(1767225600), /^\d{4}-\d{2}-\d{2}$/);
  assert.equal(deliveryDate(null), null);
  assert.equal(deliveryDate(0), null);
  assert.equal(deliveryDate(-5), null);
  assert.equal(deliveryDate(1.5), null);
});

test("delivery wording exists in Thai and English with matching parts and shows reason codes untranslated", () => {
  assert.deepEqual(Object.keys(GAME_DATA_DELIVERY_COPY.th).sort(), Object.keys(GAME_DATA_DELIVERY_COPY.en).sort());
  for (const locale of ["th", "en"]) {
    const text = GAME_DATA_DELIVERY_COPY[locale];
    assert.ok(text.failed("network").includes("network"));
    assert.ok(text.rejected("bad_signature").includes("bad_signature"));
    assert.ok(text.notPublished(6997).includes("6997"));
    assert.ok(text.downloadedOn("2026-12-22").includes("2026-12-22"));
    // The disclosure names what the server sees and the way out.
    assert.match(text.disclosure, locale === "th" ? /IP/ : /IP address/);
    for (const key of ["label", "disclosure", "retry", "openSettings", "saveFailed", "noKey"]) assert.ok(text[key].length > 0, `${locale}.${key}`);
  }
});

test("sources use only the three host commands, send no address, and never inject markup", () => {
  const client = source("../src/gamedata/deliveryClient.ts");
  for (const command of ["gamedata_delivery_get", "gamedata_delivery_refresh", "gamedata_delivery_prefs_set"]) assert.match(client, new RegExp(command));
  assert.doesNotMatch(client, /https?:\/\//);
  assert.doesNotMatch(client, /fetch\(/);
  const files = ["DeliveryRow.tsx", "useGameDataDelivery.ts", "deliveryClient.ts"].map((name) => source(`../src/gamedata/${name}`))
    .concat(source("../src/settings/GameDataDeliverySetting.tsx"));
  for (const file of files) assert.doesNotMatch(file, /dangerouslySetInnerHTML|localStorage/);
  // The page asks for text and images again only through the delivery stamp.
  const page = source("../src/gamedata/GameDataPage.tsx");
  assert.match(page, /textForSession\(stamp\)/);
  // Text read for an older set is not the answer: the "no text" and status rows wait for the current stamp.
  assert.match(page, /textStamp === delivery\.stamp/);
  assert.match(page, /stamp: delivery\.stamp/);
  assert.match(source("../src/gamedata/useCreepPortrait.ts"), /sources\.stamp/);
  // The Settings switch writes the acknowledgement together with the switch, and the hook never requests by itself.
  assert.match(source("../src/settings/GameDataDeliverySetting.tsx"), /setPrefs\(\{ enabled, disclosure_seen: true \}\)/);
  assert.equal((source("../src/gamedata/useGameDataDelivery.ts").match(/client\.refresh\(/g) ?? []).length, 1);
});
