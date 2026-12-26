// node --test --test-isolation=none supabase/functions/support-ticket/validate.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MAX_IMAGE, SPEC, decodeImage, parseRequest } from "./validate.ts";
import { handle } from "./handler.ts";
import { handleAdmin } from "../support-admin/handler.ts";
import { runPrune } from "../support-prune/run.ts";

const spec = JSON.parse(readFileSync(new URL("../../../docs/data/support-ticket-fields.json", import.meta.url), "utf8"));
const migration = readFileSync(new URL("../../sql/20261224020000_support_tickets.sql", import.meta.url), "utf8");

const ticket = { report_ref: "KBR-7K3M9Q", type: "bug", area: "audio", title: "No alert", body: "The alert did not play.", app_version: "0.4.0-alpha.9", locale: "en", consent_version: 1 };
const diagnostics = {
  commit: "abc123def", channel: "alpha", windows_build: "26100", game_phase: "idle", gsi: "listening", capture: "idle", update: "unknown",
  recent_errors: [{ module: "audio", event: "device_lost", count: 2, last_minute: "2026-12-24T10:31Z" }],
};
const png = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1]).toString("base64");
const ref = "0f0f0f0f-0000-4000-8000-000000000001";

test("the code mirrors the field list file", () => {
  for (const key of Object.keys(SPEC)) {
    if (key === "recent_errors") continue;
    assert.deepEqual(SPEC[key], spec[key], key);
  }
  for (const key of Object.keys(SPEC.recent_errors)) assert.deepEqual(SPEC.recent_errors[key], spec.recent_errors[key], key);
  assert.deepEqual(Object.keys(ticket).filter((k) => k !== "consent_version").sort(), [...spec.core_fields].sort());
  // every form area has a row in the migration
  for (const area of spec.areas) assert.ok(migration.includes(`('${area}', `), area);
});

test("accepts the closed list", () => {
  for (const ok of [
    { action: "create", ticket }, { action: "create", ticket, diagnostics },
    { action: "create", ticket: { ...ticket, body: "ก".repeat(4000) } },
    { action: "attach", ticket_no: "KBT-0001", position: 3, mime: "image/png", data_base64: png },
    { action: "list" }, { action: "get", ticket_no: "KBT-10000" }, { action: "delete", ticket_no: "KBT-0001" },
    { action: "reply", ticket_no: "KBT-0001", message_ref: ref, body: "x" },
    { action: "reopen", ticket_no: "KBT-0001", message_ref: ref, body: "x" },
  ]) assert.ok(parseRequest(ok), JSON.stringify(ok).slice(0, 100));
});

test("rejects anything outside it", () => {
  const row = diagnostics.recent_errors[0];
  for (const bad of [
    null, [], { action: "drop" }, { action: "list", user: "x" }, { action: "create" },
    { action: "create", ticket: { ...ticket, installation_id: "a" } }, { action: "create", ticket, diagnostics: null },
    { action: "create", ticket: { ...ticket, area: "governance" } }, { action: "create", ticket: { ...ticket, title: "  ab " } },
    { action: "create", ticket: { ...ticket, body: "ก".repeat(4001) } }, { action: "create", ticket: { ...ticket, body: "nul \u0000 inside" } },
    { action: "create", ticket: { ...ticket, consent_version: 2 } },
    { action: "create", ticket, diagnostics: { ...diagnostics, match_id: "1" } },
    { action: "create", ticket, diagnostics: { ...diagnostics, gsi: "C:\\Users\\me" } },
    { action: "create", ticket, diagnostics: { ...diagnostics, recent_errors: [{ ...row, message: "token" }] } },
    { action: "create", ticket, diagnostics: { ...diagnostics, recent_errors: Array(21).fill(row) } },
    { action: "attach", ticket_no: "KBT-0001", position: 4, mime: "image/png", data_base64: png },
    { action: "attach", ticket_no: "KBT-0001", position: 1, mime: "image/gif", data_base64: png },
    { action: "get", ticket_no: "1" }, { action: "reply", ticket_no: "KBT-0001", message_ref: "x", body: "x" },
  ]) assert.equal(parseRequest(bad), null, JSON.stringify(bad)?.slice(0, 120));
});

// A newer app may know a name this server does not. The ticket is kept; the name itself is dropped.
test("an unknown but well-formed module or event is stored as other", async () => {
  const row = diagnostics.recent_errors[0];
  const rows = (...r) => ({ action: "create", ticket, diagnostics: { ...diagnostics, recent_errors: r } });
  for (const [sent, stored] of [
    [{ ...row, event: "secret" }, { ...row, event: "other" }],
    [{ ...row, module: "somchai_pc" }, { ...row, module: "other" }],
    [{ ...row, module: "somchai_pc", event: "a".repeat(64) }, { ...row, module: "other", event: "other" }],
  ]) assert.deepEqual(parseRequest(rows(sent))?.diagnostics.recent_errors, [stored]);

  let args;
  const deps = fake({ support_allowed: true, support_create: (a) => { args = a; return { status: "ok", ticket_no: "KBT-0001", created: true }; } });
  const a = await send(deps, rows(row, { ...row, event: "somchai_secret" }));
  assert.equal(a.status, 200);
  assert.deepEqual(args.p_diagnostics.recent_errors, [row, { ...row, event: "other" }]);
  assert.ok(!JSON.stringify([args, a]).includes("somchai"));

  // Anything that is not shaped like a name still rejects the whole request, as does a bad row.
  for (const name of ["", "Secret", "two words", "a-b", "a.b", "1abc", "_abc", "abc\n", "C:\\Users\\me", "me@example.com", "ก", "a".repeat(65), 7, null, ["audio"]]) {
    for (const key of ["module", "event"]) assert.equal(parseRequest(rows({ ...row, [key]: name })), null, `${key} ${JSON.stringify(name)}`);
  }
  for (const bad of [{ event: "secret", message: "x" }, { event: "secret", count: 0 }, { event: "secret", last_minute: "now" }]) {
    assert.equal(parseRequest(rows({ ...row, ...bad })), null, JSON.stringify(bad));
  }
  // Every listed name has that shape, so the shape rule never turns a listed name away.
  for (const listed of [...spec.recent_errors.modules, ...spec.recent_errors.events]) assert.match(listed, /^[a-z][a-z0-9_]{0,63}$/);
});

test("images: magic bytes and size", () => {
  assert.equal(decodeImage(png, "image/png").length, 9);
  assert.equal(decodeImage(png, "image/jpeg"), "bad_request");
  assert.equal(decodeImage("!!!!", "image/png"), "bad_request");
  const big = Buffer.alloc(MAX_IMAGE + 1);
  big.set([0xff, 0xd8, 0xff]);
  assert.equal(decodeImage(big.toString("base64"), "image/jpeg"), "size");
  assert.equal(decodeImage(big.subarray(0, MAX_IMAGE).toString("base64"), "image/jpeg").length, MAX_IMAGE);
});

function fake(answers, extra = {}) {
  const calls = [];
  return {
    calls,
    async rpc(name, args) {
      calls.push([name, args]);
      const a = answers[name];
      if (a instanceof Error) throw a;
      return typeof a === "function" ? a(args) : a;
    },
    async upload(path) { calls.push(["upload", path]); return true; },
    async remove(paths) { calls.push(["remove", paths]); return true; },
    async sign(path) { return `https://signed.example/${path}`; },
    ...extra,
  };
}
const send = (deps, body) => { const s = JSON.stringify(body); return handle("user-1", s, Buffer.byteLength(s), deps); };
const names = (deps) => deps.calls.map((c) => c[0]);

test("uninvited accounts and oversized bodies are refused", async () => {
  const deps = fake({ support_allowed: false });
  assert.deepEqual((await send(deps, { action: "list" })).body, { error: "not_invited" });
  assert.equal((await send(deps, { action: "create", ticket: { ...ticket, body: "x".repeat(40000) } })).status, 413);
});

test("create sends its own hash, and database answers map to HTTP", async () => {
  let shas = [];
  const deps = fake({ support_allowed: true, support_create: (a) => { shas.push(a.p_sha); return { status: "ok", ticket_no: "KBT-0001", created: true }; } });
  assert.deepEqual((await send(deps, { action: "create", ticket, diagnostics })).body, { ticket_no: "KBT-0001", created: true });
  await send(deps, { action: "create", ticket, diagnostics: Object.fromEntries(Object.entries(diagnostics).reverse()) });
  await send(deps, { action: "create", ticket });
  assert.equal(shas[0], shas[1], "key order does not matter");
  assert.notEqual(shas[0], shas[2]);
  const limit = await send(fake({ support_allowed: true, support_create: { status: "limit" } }), { action: "create", ticket });
  assert.equal(limit.status, 429);
  assert.ok(Number(limit.headers["Retry-After"]) > 0);
  assert.equal((await send(fake({ support_allowed: true, support_reply: { status: "too_late" } }), { action: "reopen", ticket_no: "KBT-0001", message_ref: ref, body: "x" })).status, 409);
  assert.equal((await send(fake({ support_allowed: true, support_list: new Error("down") }), { action: "list" })).status, 503);
});

test("attach frees the position when the upload fails and removes an object whose row went away", async () => {
  const body = { action: "attach", ticket_no: "KBT-0001", position: 1, mime: "image/png", data_base64: png };
  const reserve = { support_allowed: true, support_attach_reserve: { status: "ok", path: "1/a.png", reserved: true } };
  const down = fake(reserve, { upload: async () => false });
  assert.equal((await send(down, body)).status, 503);
  assert.ok(names(down).includes("support_attach_abort"));
  const gone = fake({ ...reserve, support_attach_confirm: false });
  assert.equal((await send(gone, body)).status, 404);
  assert.ok(names(gone).includes("remove"));
  assert.ok(names(gone).indexOf("support_orphan_add") < names(gone).indexOf("remove"), "recorded before removal");
  const silent = fake({ ...reserve, support_attach_confirm: new Error("down") });
  assert.equal((await send(silent, body)).status, 503);
  assert.ok(names(silent).indexOf("support_orphan_add") >= 0 && names(silent).indexOf("support_orphan_add") < names(silent).indexOf("remove"));
  assert.equal((await send(fake({ ...reserve, support_attach_confirm: true }), body)).status, 200);
});

test("a confirmed image is not uploaded again", async () => {
  const deps = fake({ support_allowed: true, support_attach_reserve: { status: "ok", path: "1/a.png", reserved: false, confirmed: true } });
  const a = await send(deps, { action: "attach", ticket_no: "KBT-0001", position: 1, mime: "image/png", data_base64: png });
  assert.deepEqual([a.status, a.body], [200, { ok: true }]);
  assert.deepEqual(names(deps), ["support_allowed", "support_attach_reserve"]);
});

test("a deleted reference and a reopen over the open-ticket limit are refused", async () => {
  const gone = await send(fake({ support_allowed: true, support_create: { status: "deleted" } }), { action: "create", ticket });
  assert.deepEqual([gone.status, gone.body], [409, { error: "deleted" }]);
  const full = await send(fake({ support_allowed: true, support_reply: { status: "limit" } }), { action: "reopen", ticket_no: "KBT-0001", message_ref: ref, body: "x" });
  assert.equal(full.status, 429);
  assert.ok(Number(full.headers["Retry-After"]) > 0);
});

test("delete removes the objects at once", async () => {
  const deps = fake({ support_allowed: true, support_delete: { status: "ok", paths: ["1/a.png"] } });
  assert.equal((await send(deps, { action: "delete", ticket_no: "KBT-0001" })).status, 200);
  assert.deepEqual(names(deps), ["support_allowed", "support_delete", "remove", "support_orphans_done"]);
});

test("admin: closed list, forbidden, rule reasons and signed image", async () => {
  const forbidden = fake({ support_admin_list: Object.assign(new Error("rpc"), { code: "42501" }) });
  assert.equal((await handleAdmin("u", { action: "list" }, forbidden)).status, 403);
  const deps = fake({
    support_admin_update: { status: "conflict", reason: "need_domain" },
    support_admin_image: { status: "ok", path: "1/a.png" },
    support_admin_delete: { status: "ok", paths: ["1/a.png"] },
  });
  for (const bad of [
    { action: "list", q: 1 }, { action: "update", ticket_no: "KBT-0001" }, { action: "update", ticket_no: "KBT-0001", title: "x" },
    { action: "update", ticket_no: "KBT-0001", status: null }, { action: "reply", ticket_no: "KBT-0001", body: "x", visibility: "all" },
    { action: "delete_user", user: "x" },
  ]) assert.equal((await handleAdmin("u", bad, deps)).status, 400, JSON.stringify(bad));
  assert.deepEqual((await handleAdmin("u", { action: "update", ticket_no: "KBT-0001", status: "triaged", domain: null }, deps)).body, { error: "conflict", reason: "need_domain" });
  assert.deepEqual((await handleAdmin("u", { action: "image", ticket_no: "KBT-0001", position: 1 }, deps)).body, { url: "https://signed.example/1/a.png" });
  assert.equal((await handleAdmin("u", { action: "delete", ticket_no: "KBT-0001" }, deps)).status, 200);
});

test("prune removes orphan objects until none are left", async () => {
  let batches = [["a", "b"], []];
  const deps = fake({ support_prune: { tickets: 1 }, support_orphans_list: () => batches.shift() });
  assert.deepEqual(await runPrune(deps), { pruned: { tickets: 1 }, removed: 2, complete: true });
});
