import assert from "node:assert/strict";
import test, { after, before } from "node:test";
import { createServer, type ViteDevServer } from "vite";

let server: ViteDevServer;
let profileRowFromEntry: (entry: any) => any;
let profileRows: (entries: any) => any[];
before(async () => {
  server = await createServer({ root: new URL("..", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"), appType: "custom", server: { middlewareMode: true, hmr: false, watch: null }, logLevel: "silent", optimizeDeps: { noDiscovery: true } });
  ({ profileRowFromEntry, profileRows } = await server.ssrLoadModule("/src/analytics/profileRows.ts") as any);
});
after(async () => { await server?.close(); });

// Synthetic library entries (source evidence for AC-UI-041 to AC-UI-044); the shapes follow ReplayLibraryEntry.
const entry = (patch: Record<string, unknown> = {}) => ({
  match_key: null, match_id: "m1", source: "dota_replays_folder", engine_version: "e", parse_time_unix_ms: 1, status: { state: "ready" }, bundle_bytes: 1, storage_bytes: 1,
  created_at_unix_ms: 1, match_date_utc: null, own_hero: null, duration_s: null, patch: null, bundle_hash: null, ...patch,
}) as any;

test("a row takes time, hero and result from the same helpers as the Matches list", () => {
  const row = profileRowFromEntry(entry({ own_hero: "npc_dota_hero_axe", duration_s: 2400, patch: "7.37e", match_date_utc: "2026-12-01T10:00:00Z", local_history: { result: "win", kills: 1, deaths: 2, assists: 3, ended_at_unix_s: 1800000000 } }));
  assert.deepEqual(row, { matchId: "m1", dateMs: 1800000000000, ownHero: "npc_dota_hero_axe", result: "win", durationS: 2400, patch: "7.37e", state: "ready" });
});

test("without local history the bundle identity gives hero and result, and the date falls back to the replay date", () => {
  const row = profileRowFromEntry(entry({ match_date_utc: "2026-12-01T10:00:00Z", bundle_identity: { own_hero: "npc_dota_hero_lion", result: "loss" } }));
  assert.equal(row.ownHero, "npc_dota_hero_lion");
  assert.equal(row.result, "loss");
  assert.equal(row.dateMs, Date.parse("2026-12-01T10:00:00Z"));
});

test("a hero the owner chose by hand is used when the list has none; everything else unknown stays null, never zero or a default", () => {
  assert.equal(profileRowFromEntry(entry({ own_hero: "npc_dota_hero_axe" })).ownHero, "npc_dota_hero_axe");
  const row = profileRowFromEntry(entry({ status: { state: "parsing" } }));
  assert.deepEqual(row, { matchId: "m1", dateMs: null, ownHero: null, result: null, durationS: null, patch: null, state: "parsing" });
  assert.deepEqual(profileRows(null), []);
  assert.equal(profileRows([entry(), entry({ match_id: "m2" })]).length, 2);
});
