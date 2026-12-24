import assert from "node:assert/strict";
import { test } from "node:test";
import { allModesScopeLabel, EMPTY_HISTORY, type HistoryEntry, type MatchHistory } from "../src/overview/overviewModel.ts";

// Live Idle Board model (UI-002 amended by DEC-LIVE-IDLE-BOARD-20261216). Synthetic inputs only:
// a pass here is a source-class result, never native or live evidence.

const model = await import("../src/live/idleBoardModel.ts").catch(() => null);

const NOW = new Date(2026, 11, 16, 12, 0, 0);
const sec = (date: Date) => Math.floor(date.getTime() / 1000);

const steam = (patch: Record<string, unknown> = {}) => ({
  steam_running: true, dota_running: true, persona_name: null, gsi: "receiving", game_phase: "none",
  launch_pending: false, minimap_state: "hero_selection", ...patch,
});

function entry(patch: Partial<HistoryEntry> = {}): HistoryEntry {
  return { matchKey: "k1", source: "kohbor", hero: "npc_dota_hero_axe", result: "win", end: "completed", kills: 4, deaths: 1, assists: 8,
    durationS: 1800, endedAt: sec(new Date(2026, 11, 16, 11, 0, 0)), matchType: "unknown", ...patch };
}
const historyWith = (entries: HistoryEntry[]): MatchHistory => ({ ...EMPTY_HISTORY, entries, recorded: entries.length });
const hostRecord = (patch: Record<string, unknown> = {}, end: Record<string, unknown> = {}) => ({
  epoch: 7, matchKey: "hash-7", endedAt: sec(new Date(2026, 11, 16, 11, 30, 0)),
  endValues: { heroId: "npc_dota_hero_lina", result: "loss", kills: 2, deaths: 5, assists: 6, lastHits: null, denies: null, gpm: null, xpm: null,
    durationSeconds: 2100, radiantScore: null, direScore: null, ...end }, ...patch,
});

function input(patch: Record<string, unknown> = {}) {
  return {
    locale: "th", now: NOW, hostLost: false, hostKnown: true, gsi: "receiving", steam: steam(), launchBusy: false,
    historyState: "ok", history: EMPTY_HISTORY, hostRecord: null, replay: null,
    pack: { listing: "ok", active: true, media: "ready" },
    ...patch,
  };
}
const view = (patch: Record<string, unknown> = {}) => model!.idleBoardModel(input(patch) as never);

test("model module exists", () => assert.ok(model, "idleBoardModel is implemented"));

// ---- headline: one case per sub-state and the priority order of the design ----

test("C7 ready: Dota running, GSI receiving, nothing else to do", () => {
  const v = view();
  assert.equal(v.headline.kind, "ready");
  assert.equal(v.headline.tone, "accent");
  assert.equal(v.headline.title, "พร้อมแล้ว — รอเริ่มแมตช์");
  assert.equal(v.action, null);
});

test("C6 loading game: only when the minimap has its first frame coming", () => {
  const v = view({ steam: steam({ minimap_state: "first_frame" }) });
  assert.equal(v.headline.kind, "game_loading");
  assert.equal(v.headline.title, "กำลังโหลดเกม");
  assert.equal(v.action, null);
});

test("C6 fix: Dota running at the menu (minimap loading, no match phase) is ready, not loading", () => {
  const v = view({ steam: steam({ minimap_state: "loading" }) });
  assert.equal(v.headline.kind, "ready");
  assert.equal(v.headline.title, "พร้อมแล้ว — รอเริ่มแมตช์");
  assert.equal(v.action, null);
});

test("C5 GSI stale or problem while Dota runs: go to the status page", () => {
  const stale = view({ gsi: "stale" });
  assert.equal(stale.headline.kind, "gsi_stale");
  assert.equal(stale.headline.tone, "warning");
  assert.equal(stale.action?.kind, "open_status");
  assert.equal(stale.action?.label, "ไปหน้าสถานะ");
  const problem = view({ gsi: "problem" });
  assert.equal(problem.headline.kind, "gsi_problem");
  assert.equal(problem.headline.title, "การเชื่อมต่อมีปัญหา");
  assert.equal(problem.action?.kind, "open_status");
});

test("C4 installed, restart Dota once: no action", () => {
  const v = view({ gsi: "waiting_restart" });
  assert.equal(v.headline.kind, "gsi_restart");
  assert.equal(v.headline.title, "ติดตั้งแล้ว — ปิดแล้วเปิด Dota 2 ใหม่หนึ่งครั้ง");
  assert.equal(v.action, null);
});

test("C3 Dota closed: start Dota 2 through the launcher view", () => {
  const v = view({ steam: steam({ dota_running: false }) });
  assert.equal(v.headline.kind, "dota_closed");
  assert.equal(v.headline.title, "Dota 2 ยังไม่เปิด");
  assert.deepEqual({ kind: v.action?.kind, label: v.action?.label, disabled: v.action?.disabled }, { kind: "start_dota", label: "เริ่ม Dota 2", disabled: false });
});

test("C3b launching: same button disabled with the launcher reason", () => {
  for (const patch of [{ steam: steam({ dota_running: false, launch_pending: true }) }, { steam: steam({ dota_running: false }), launchBusy: true },
    { steam: steam({ dota_running: false, minimap_state: "launching" }) }]) {
    const v = view(patch);
    assert.equal(v.headline.kind, "launching");
    assert.equal(v.headline.title, "กำลังเปิด Dota 2…");
    assert.equal(v.action?.kind, "start_dota");
    assert.equal(v.action?.disabled, true);
    assert.ok(v.action?.reason, "launcher reason text is shown");
  }
});

test("C2 GSI file missing: primary action installs it (even while Dota is closed)", () => {
  const v = view({ gsi: "not_installed", steam: steam({ dota_running: false }) });
  assert.equal(v.headline.kind, "gsi_missing");
  assert.equal(v.headline.title, "ยังไม่ได้ติดตั้งไฟล์เชื่อมต่อ Dota 2");
  assert.equal(v.action?.kind, "install_gsi");
  assert.equal(v.action?.label, "ตั้งค่า GSI / ติดตั้งไฟล์เชื่อมต่อ Dota 2");
});

test("C1 Steam missing: no action, hint only", () => {
  const v = view({ steam: steam({ steam_running: false, dota_running: false }), gsi: "not_installed" });
  assert.equal(v.headline.kind, "steam_missing");
  assert.equal(v.headline.title, "ไม่พบ Steam");
  assert.equal(v.headline.tone, "stale");
  assert.equal(v.action, null);
});

test("C0 host lost beats everything and dims the last received values", () => {
  const v = view({ hostLost: true, steam: steam({ steam_running: false }), gsi: "not_installed" });
  assert.equal(v.headline.kind, "host_lost");
  assert.equal(v.headline.title, "ระบบหลักไม่ตอบ");
  assert.equal(v.headline.tone, "warning");
  assert.equal(v.action, null);
  assert.equal(v.dimmed, true);
  assert.equal(v.dimLabel, "ข้อมูลล่าสุดที่ได้รับ");
  assert.equal(view().dimmed, false);
  assert.equal(view().dimLabel, null);
});

test("GSI waiting while Dota is closed is never a problem (C3, not C4/C5)", () => {
  for (const gsi of ["waiting_restart", "stale", "problem", "starting"]) {
    const v = view({ gsi, steam: steam({ dota_running: false }) });
    assert.equal(v.headline.kind, "dota_closed", `gsi=${gsi}`);
    assert.notEqual(v.headline.tone, "warning");
  }
});

test("priority: C1 beats C2/C3, C2 beats C3, C4/C5 beat C6, launching beats closed", () => {
  assert.equal(view({ steam: steam({ steam_running: false, dota_running: false }), gsi: "not_installed" }).headline.kind, "steam_missing");
  assert.equal(view({ gsi: "not_installed", steam: steam({ dota_running: false }) }).headline.kind, "gsi_missing");
  assert.equal(view({ gsi: "stale", steam: steam({ minimap_state: "loading" }) }).headline.kind, "gsi_stale");
  assert.equal(view({ gsi: "waiting_restart", steam: steam({ minimap_state: "loading" }) }).headline.kind, "gsi_restart");
  assert.equal(view({ steam: steam({ dota_running: false, launch_pending: true }), gsi: "stale" }).headline.kind, "launching");
});

test("unknown stays unknown: no status yet is a checking state, never a fabricated ready", () => {
  const first = view({ steam: null });
  assert.equal(first.headline.kind, "checking");
  assert.equal(first.headline.title, "กำลังตรวจสถานะ…");
  assert.equal(first.action, null);
  assert.equal(view({ hostKnown: false, gsi: null }).headline.kind, "checking");
  assert.equal(view({ gsi: null }).headline.kind, "checking");
  assert.equal(view({ gsi: "starting" }).headline.kind, "checking");
  const dotaUnknown = view({ steam: steam({ dota_running: null }) });
  assert.equal(dotaUnknown.headline.kind, "dota_unknown");
  assert.notEqual(dotaUnknown.headline.tone, "accent");
  assert.equal(dotaUnknown.action, null);
  const steamUnknown = view({ steam: steam({ steam_running: null }) });
  assert.notEqual(steamUnknown.headline.kind, "steam_missing");
});

test("the model never returns more than one primary action and English copy has the same keys", () => {
  const kinds = new Set<string>();
  for (const patch of [{}, { gsi: "stale" }, { gsi: "not_installed" }, { steam: steam({ dota_running: false }) }, { hostLost: true }]) {
    const v = view(patch);
    assert.ok(v.action === null || typeof v.action.kind === "string");
    kinds.add(v.headline.kind);
  }
  assert.ok(kinds.size >= 5);
  const th = model!.idleBoardCopy("th");
  const en = model!.idleBoardCopy("en");
  assert.deepEqual(Object.keys(th).sort(), Object.keys(en).sort());
  assert.deepEqual(Object.keys(th.headline).sort(), Object.keys(en.headline).sort());
  const english = view({ locale: "en", steam: steam({ dota_running: false }) });
  assert.equal(english.headline.title, "Dota 2 is closed");
  assert.equal(english.action?.label, "Start Dota 2");
});

// ---- last-match card ----

test("last match: the host record wins and reports its own result, never one inferred from kills", () => {
  const v = view({ hostRecord: hostRecord(), history: historyWith([entry()]) });
  assert.equal(v.lastMatch.state, "ready");
  assert.equal(v.lastMatch.source, "host");
  assert.equal(v.lastMatch.heroName, "Lina");
  assert.equal(v.lastMatch.result, "loss");
  assert.equal(v.lastMatch.kda, "2 / 5 / 6");
  assert.equal(v.lastMatch.duration, "35:00");
  assert.equal(v.lastMatch.canOpenSummary, true);
  const unknown = view({ hostRecord: hostRecord({}, { result: null, kills: 30, deaths: 0, assists: 0 }) });
  assert.equal(unknown.lastMatch.result, null);
  assert.equal(unknown.lastMatch.resultLabel, "— ไม่ทราบ");
});

test("last match: falls back to the newest Kohbor entry, never a provider row or the newest replay", () => {
  const v = view({ history: historyWith([
    entry({ matchKey: "provider", source: "opendota", hero: "npc_dota_hero_lina", endedAt: sec(new Date(2026, 11, 16, 11, 59)) }),
    entry({ matchKey: "older", endedAt: sec(new Date(2026, 11, 16, 9)) }),
    entry({ matchKey: "newest-local", hero: "npc_dota_hero_axe", endedAt: sec(new Date(2026, 11, 16, 10)) }),
  ]) });
  assert.equal(v.lastMatch.source, "history");
  assert.equal(v.lastMatch.matchKey, "newest-local");
  assert.equal(v.lastMatch.heroName, "Axe");
  // No host record means there is nothing the full summary could reopen.
  assert.equal(v.lastMatch.canOpenSummary, false);
  // A ready replay for a different match must not light up this card's Insights button.
  const other = view({ history: historyWith([entry({ matchKey: "newest-local" })]),
    replay: { ready: true, matchKey: "some-other-match", watcher: { state: "unknown", folder: "known", lastScanAtMs: null } } });
  assert.equal(other.lastMatch.insights.kind, "hint");
});

test("last match: empty, loading and unavailable history are explicit states", () => {
  const empty = view();
  assert.equal(empty.lastMatch.state, "empty");
  assert.equal(empty.lastMatch.emptyMessage, "ยังไม่มีแมตช์ที่บันทึก");
  assert.match(empty.lastMatch.emptyHint ?? "", /GSI/);
  assert.equal(view({ historyState: "loading", history: null }).lastMatch.state, "loading");
  const failed = view({ historyState: "failed", history: null });
  assert.equal(failed.lastMatch.state, "unavailable");
  assert.equal(failed.lastMatch.unavailableMessage, "อ่านประวัติแมตช์ในเครื่องไม่ได้");
  // A host record is still shown when only the history read failed.
  assert.equal(view({ historyState: "failed", history: null, hostRecord: hostRecord() }).lastMatch.state, "ready");
});

test("last match: unknown values stay em dashes, never zero or a placeholder hero", () => {
  const v = view({ hostRecord: hostRecord({}, { heroId: null, kills: null, deaths: null, assists: null, durationSeconds: null }) });
  assert.equal(v.lastMatch.heroName, "—");
  assert.equal(v.lastMatch.kda, "— / — / —");
  assert.equal(v.lastMatch.duration, "—");
  assert.doesNotMatch(JSON.stringify(v), /ไม่ทราบฮีโร่|Unknown hero/);
  const unrecognised = view({ hostRecord: hostRecord({}, { heroId: "garbage-id" }) });
  assert.equal(unrecognised.lastMatch.heroName, "—");
});

test("last match age: relative under a day, then the date with the stale (dashed) cue; no timer anywhere", () => {
  const ago = (ms: number) => ({ hostRecord: hostRecord({ endedAt: Math.floor((NOW.getTime() - ms) / 1000) }) });
  const age = (ms: number) => view(ago(ms)).lastMatch;
  assert.equal(age(20 * 1000).ageText, "เมื่อครู่");
  assert.equal(age(12 * 60 * 1000).ageText, "เมื่อ 12 นาทีก่อน");
  assert.equal(age(3 * 3600 * 1000).ageText, "เมื่อ 3 ชั่วโมงก่อน");
  assert.equal(age(3 * 3600 * 1000).stale, false);
  const day = age(26 * 3600 * 1000);
  assert.equal(day.stale, true);
  assert.match(day.ageText, /2026/);
  const english = view({ locale: "en", ...ago(12 * 60 * 1000) }).lastMatch;
  assert.equal(english.ageText, "12 min ago");
  // A timestamp in the future or an invalid one is unknown, never "just now".
  assert.equal(view({ hostRecord: hostRecord({ endedAt: sec(NOW) + 3600 }) }).lastMatch.ageText, "—");
  assert.equal(view({ hostRecord: hostRecord({ endedAt: 0 }) }).lastMatch.ageText, "—");
});

test("last match Insights button only for a ready bundle linked by the install-keyed hash", () => {
  const watcher = { state: "unknown", folder: "known", lastScanAtMs: null };
  const ready = view({ hostRecord: hostRecord(), replay: { ready: true, matchKey: "hash-7", watcher } }).lastMatch;
  assert.deepEqual(ready.insights, { kind: "ready", matchKey: "hash-7" });
  const notReady = view({ hostRecord: hostRecord(), replay: { ready: false, matchKey: "hash-7", watcher } }).lastMatch;
  assert.equal(notReady.insights.kind, "hint");
  assert.match((notReady.insights as { text: string }).text, /รีเพลย์/);
  const mismatch = view({ hostRecord: hostRecord(), replay: { ready: true, matchKey: "hash-OTHER", watcher } }).lastMatch;
  assert.equal(mismatch.insights.kind, "hint");
  const unknown = view({ hostRecord: hostRecord(), replay: null }).lastMatch;
  assert.equal(unknown.insights.kind, "hint");
});

// ---- today tile ----

test("today tile: local matches today, W/L, win rate, all-modes label; no yesterday or best hero", () => {
  const history = historyWith([
    entry({ matchKey: "a", endedAt: sec(new Date(2026, 11, 16, 11)), result: "win" }),
    entry({ matchKey: "b", endedAt: sec(new Date(2026, 11, 16, 10)), result: "win" }),
    entry({ matchKey: "c", endedAt: sec(new Date(2026, 11, 16, 9)), result: "loss" }),
    entry({ matchKey: "y", endedAt: sec(new Date(2026, 11, 15, 20)), result: "win" }),
    entry({ matchKey: "p", source: "opendota", endedAt: sec(new Date(2026, 11, 16, 8)), result: "win" }),
  ]);
  const v = view({ history });
  assert.equal(v.today.state, "ready");
  assert.deepEqual({ matches: v.today.matches, wins: v.today.wins, losses: v.today.losses, winRate: v.today.winRate }, { matches: 3, wins: 2, losses: 1, winRate: 66.7 });
  assert.equal(v.today.scopeLabel, allModesScopeLabel("th"));
  assert.equal("yesterday" in v.today, false);
  assert.equal("bestHeroThisWeek" in v, false);
  assert.doesNotMatch(JSON.stringify(v), /yesterday|เมื่อวาน|bestHero/i);
});

test("today tile: no match today, loading and unavailable are explicit, never zero-as-data", () => {
  const none = view({ history: historyWith([entry({ endedAt: sec(new Date(2026, 11, 14, 11)) })]) });
  assert.equal(none.today.state, "none_today");
  assert.equal(none.today.message, "วันนี้ยังไม่มีแมตช์");
  assert.equal(view().today.state, "none_today");
  assert.equal(view({ historyState: "loading", history: null }).today.state, "loading");
  const failed = view({ historyState: "failed", history: null });
  assert.equal(failed.today.state, "unavailable");
  assert.equal(failed.today.message, "อ่านประวัติแมตช์ในเครื่องไม่ได้");
});

// ---- pack blocker line ----

test("pack line appears only for a real blocker", () => {
  assert.equal(view().pack, null);
  const noPack = view({ pack: { listing: "ok", active: false, media: "ready" } });
  assert.equal(noPack.pack?.kind, "no_pack");
  assert.equal(noPack.pack?.text, "ยังไม่ได้เลือกแพ็กเสียง — เสียงประกาศจะยังไม่เล่น");
  const notReady = view({ pack: { listing: "ok", active: true, media: "not_ready" } });
  assert.equal(notReady.pack?.kind, "media_not_ready");
  const unreadable = view({ pack: { listing: "failed", active: false, media: null } });
  assert.equal(unreadable.pack?.kind, "unreadable");
  assert.equal(unreadable.pack?.text, "อ่านรายการแพ็กเสียงไม่ได้");
  assert.equal(unreadable.pack?.retry, true);
  assert.equal(view({ pack: { listing: "unreadable", active: false, media: null } }).pack?.kind, "unreadable");
});

test("pack line stays hidden while the list loads, when the media state is unknown, and when the host is lost", () => {
  assert.equal(view({ pack: { listing: "loading", active: false, media: null } }).pack, null);
  assert.equal(view({ pack: { listing: "ok", active: true, media: "unavailable" } }).pack, null);
  assert.equal(view({ pack: { listing: "ok", active: true, media: null } }).pack, null);
  assert.equal(view({ hostLost: true, pack: { listing: "ok", active: false, media: "not_ready" } }).pack, null);
});

test("the last-match view carries the hero id for the portrait, from the history entry too", () => {
  const view = model!.idleBoardModel({ locale: "th", now: new Date(2026, 11, 16, 12), hostLost: false, gsi: "receiving", steam: null,
    launchBusy: false, historyState: "ok", hostRecord: null, replay: null, pack: { listing: "ok", active: true, media: "ready" },
    history: { entries: [{ matchKey: "k1", source: "kohbor", hero: "npc_dota_hero_axe", result: "win", end: "completed", kills: 1,
      deaths: 1, assists: 1, durationS: 60, endedAt: 1, matchType: "unknown" }], recorded: 1 } } as never);
  assert.equal(view.lastMatch.heroId, "npc_dota_hero_axe");
});

// ---- layout selector (A/B/idle) ----

test("liveFieldKind: ten-card field only in draft, pregame, live, post_game; idle otherwise", () => {
  const kind = (phase: string | null, patch: Record<string, unknown> = {}) =>
    model!.liveFieldKind({ phase, hostLost: false, showPostGame: false, ...patch });
  for (const phase of ["draft", "pregame", "live", "post_game"]) assert.equal(kind(phase), "field", phase);
  for (const phase of ["none", "unsupported", "unknown", null]) assert.equal(kind(phase), "idle", String(phase));
  assert.equal(kind("none", { hostLost: true }), "idle");
  assert.equal(kind("live", { hostLost: true }), "idle");
  // A visible summary keeps the field (state B), including a deliberate reopen from the idle card.
  assert.equal(kind("none", { showPostGame: true }), "field");
  assert.equal(kind("post_game", { showPostGame: true }), "field");
  // A closed summary in none returns to the idle board.
  assert.equal(kind("none", { showPostGame: false }), "idle");
  // Closing the summary while the match has only just ended also shows the board.
  assert.equal(kind("post_game", { summaryClosed: true }), "idle");
  assert.equal(kind("live", { summaryClosed: true }), "idle");
});

test("the setup checklist removes only the three repeated actions, not the headline", () => {
  for (const patch of [{ gsi: "not_installed" }, { steam: steam({ dota_running: false }) }, { launchBusy: true }]) {
    const plain = view(patch);
    const shown = view({ ...patch, setupActionShown: true });
    assert.equal(shown.action, null);
    assert.ok(plain.action);
    assert.deepEqual(shown.headline, plain.headline);
  }
  assert.equal(view({ gsi: "stale", setupActionShown: true }).action?.kind, "open_status");
});
