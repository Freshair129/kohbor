import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithOxc } from "vite";
import { EMPTY_HISTORY, type HistoryEntry, type MatchHistory } from "../src/overview/overviewModel.ts";

// Live Idle Board render tests (UI-002 amended, DEC-LIVE-IDLE-BOARD-20261216). Synthetic only: a rendered string is not
// native (WebView2) or live evidence, and it does not show layout, fonts or scrolling.

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.(?:[cm]?js|ts|mts|cts|json)$/.test(specifier)) {
      try { return nextResolve(`${specifier}.ts`, context); } catch { /* Try Node's normal resolver. */ }
    }
    return nextResolve(specifier, context);
  },
});

const requireFromApp = createRequire(import.meta.url);
const model = await import("../src/live/idleBoardModel.ts");

async function loadTsx(relative: string, exportsList: string[], resolve: (specifier: string) => unknown) {
  const path = fileURLToPath(new URL(relative, import.meta.url));
  const source = readFileSync(path, "utf8").replace(/^import "\.\/[\w-]+\.css";\s*$/gm, "");
  const transformed = await transformWithOxc(source, path, { lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false } });
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_m, bindings: string, specifier: string) => {
      const props = bindings.split(",").map((b) => b.trim()).filter(Boolean).map((b) => {
        const [imported, local] = b.split(/\s+as\s+/);
        return local ? `${imported}: ${local}` : imported;
      }).join(", ");
      return `const { ${props} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/\bexport\s+(function|const)\s+(\w+)/g, "$1 $2")
    + `\nmodule.exports = { ${exportsList.join(", ")} };`;
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} as Record<string, unknown> };
  wrapped(mod.exports, (specifier: string) => resolve(specifier) ?? requireFromApp(specifier), mod);
  return mod.exports;
}

const { IdleBoard } = await loadTsx("../src/live/IdleBoard.tsx", ["IdleBoard"], (specifier) => {
  if (specifier === "./idleBoardModel") return model;
  if (specifier === "../deck/HeroPortrait") return {
    HeroPortrait: ({ heroId, size }: { heroId: string | null; size: string }) =>
      React.createElement("span", { "data-portrait": heroId ?? "none", "data-size": size }),
  };
  return undefined;
}) as { IdleBoard: React.ComponentType<Record<string, unknown>> };

const NOW = new Date(2026, 11, 16, 12, 0, 0);
const sec = (date: Date) => Math.floor(date.getTime() / 1000);
const steam = (patch: Record<string, unknown> = {}) => ({
  steam_running: true, dota_running: true, persona_name: null, gsi: "receiving", game_phase: "none",
  launch_pending: false, minimap_state: "hero_selection", ...patch,
});
const entry = (patch: Partial<HistoryEntry> = {}): HistoryEntry => ({ matchKey: "k1", source: "kohbor", hero: "npc_dota_hero_axe", result: "win", end: "completed",
  kills: 4, deaths: 1, assists: 8, durationS: 1800, endedAt: sec(new Date(2026, 11, 16, 11)), matchType: "unknown", ...patch });
const historyWith = (entries: HistoryEntry[]): MatchHistory => ({ ...EMPTY_HISTORY, entries, recorded: entries.length });
const record = (patch: Record<string, unknown> = {}) => ({ epoch: 7, matchKey: "hash-7", endedAt: sec(new Date(2026, 11, 16, 11, 30)),
  endValues: { heroId: "npc_dota_hero_lina", result: "loss", kills: 2, deaths: 5, assists: 6, lastHits: null, denies: null, gpm: null, xpm: null,
    durationSeconds: 2100, radiantScore: null, direScore: null }, ...patch });

function build(patch: Record<string, unknown> = {}) {
  return model.idleBoardModel({ locale: "th", now: NOW, hostLost: false, gsi: "receiving", steam: steam(), launchBusy: false,
    historyState: "ok", history: EMPTY_HISTORY, hostRecord: null, replay: null, pack: { listing: "ok", active: true, media: "ready" }, ...patch } as never);
}
const noop = () => {};
function render(patch: Record<string, unknown> = {}, props: Record<string, unknown> = {}) {
  const locale = (patch.locale as string | undefined) ?? "th";
  return renderToStaticMarkup(React.createElement(IdleBoard, { view: build(patch), locale, busy: false, notice: null,
    onAction: noop, onOpenSummary: noop, onOpenInsights: noop, onOpenOverview: noop, onOpenPacks: noop, onRetryPacks: noop, ...props }));
}
const count = (html: string, pattern: RegExp) => (html.match(pattern) ?? []).length;

test("the idle board has no hero card, no unknown-hero placeholder and no match id", () => {
  for (const patch of [{}, { hostRecord: record() }, { history: historyWith([entry()]) }, { hostLost: true }, { historyState: "failed", history: null }]) {
    const html = render(patch);
    assert.doesNotMatch(html, /ไม่ทราบฮีโร่|Unknown hero|hero-card|live-hero|รอรีเพลย์/);
    assert.doesNotMatch(html, /hash-7/);
    assert.match(html, /data-testid="live-idle-board"/);
  }
});

test("the last-match card shows a portrait and today's line names the matches", () => {
  const html = render({ history: historyWith([entry({ endedAt: sec(NOW) - 600 })]) });
  assert.match(html, /data-portrait="npc_dota_hero_axe" data-size="lg"/);
  assert.match(html, /class="idle-today-value">1 แมตช์ · 1\/0 · /);
  assert.match(render({ hostRecord: record({ endValues: { ...record().endValues, heroId: null } }) }), /data-portrait="none"/);
});

test("headline is an announced status with one heading; the board is a labelled region", () => {
  const html = render();
  assert.match(html, /<section[^>]*aria-label="[^"]+"/);
  assert.equal(count(html, /<h2/g) >= 1, true);
  assert.match(html, /role="status"[^>]*>[\s\S]*พร้อมแล้ว — รอเริ่มแมตช์/);
  assert.match(html, /Dota 2 เปิดอยู่และรับข้อมูลจากเกมได้/);
  assert.match(html, /data-state="ready"/);
});

test("C3 renders exactly one primary button, first in tab order, with a visible-focus class and no positive tabindex", () => {
  const html = render({ steam: steam({ dota_running: false }) });
  assert.equal(count(html, /class="[^"]*idle-primary[^"]*"/g), 1);
  assert.match(html, /<button[^>]*type="button"[^>]*>เริ่ม Dota 2<\/button>/);
  const firstButton = html.match(/<button[^>]*>/)?.[0] ?? "";
  assert.match(firstButton, /idle-primary/);
  assert.doesNotMatch(html, /tabindex="[1-9]/);
  assert.doesNotMatch(html, /\sdisabled/);
});

test("C3b renders the primary button disabled and describes why", () => {
  const html = render({ steam: steam({ dota_running: false, launch_pending: true }) });
  const button = html.match(/<button[^>]*idle-primary[^>]*>/)?.[0] ?? "";
  assert.match(button, /disabled/);
  const describedBy = button.match(/aria-describedby="([^"]+)"/)?.[1];
  assert.ok(describedBy, "disabled button points at its reason");
  assert.match(html, new RegExp(`id="${describedBy}"[^>]*>กำลังเปิดอยู่`));
});

test("C2 offers the GSI install action, shows a busy state and a failure notice", () => {
  const idle = render({ gsi: "not_installed", steam: steam({ dota_running: false }) });
  assert.match(idle, /ตั้งค่า GSI \/ ติดตั้งไฟล์เชื่อมต่อ Dota 2/);
  const busy = render({ gsi: "not_installed", steam: steam({ dota_running: false }) }, { busy: true });
  assert.match(busy.match(/<button[^>]*idle-primary[^>]*>/)?.[0] ?? "", /aria-busy="true"/);
  const failed = render({ gsi: "not_installed", steam: steam({ dota_running: false }) }, { notice: "ติดตั้งไม่สำเร็จ" });
  assert.match(failed, /role="alert"[^>]*>ติดตั้งไม่สำเร็จ/);
});

test("C1, C4, C6, C7 render no primary button", () => {
  for (const patch of [{ steam: steam({ steam_running: false, dota_running: false }) }, { gsi: "waiting_restart" },
    { steam: steam({ minimap_state: "loading" }) }, {}, { hostLost: true }]) {
    assert.equal(count(render(patch), /idle-primary/g), 0);
  }
});

test("C5 sends the player to the status page", () => {
  const html = render({ gsi: "stale" });
  assert.match(html, />ไปหน้าสถานะ<\/button>/);
});

test("C0 dims the board and labels the values as the last received", () => {
  const html = render({ hostLost: true, hostRecord: record() });
  assert.match(html, /data-dimmed="true"/);
  assert.match(html, /ข้อมูลล่าสุดที่ได้รับ/);
  assert.match(html, /ระบบหลักไม่ตอบ/);
  assert.doesNotMatch(render(), /data-dimmed="true"|ข้อมูลล่าสุดที่ได้รับ/);
});

test("checking state is a busy status, not a fabricated ready", () => {
  const html = render({ steam: null, gsi: null });
  assert.match(html, /กำลังตรวจสถานะ/);
  assert.match(html, /aria-busy="true"/);
  assert.doesNotMatch(html, /พร้อมแล้ว/);
});

test("last-match card: host record shows hero, result, K/D/A, duration, age and the summary button", () => {
  const html = render({ hostRecord: record() });
  assert.match(html, /แมตช์ล่าสุด/);
  assert.match(html, /Lina/);
  assert.match(html, /แพ้/);
  assert.match(html, /2 \/ 5 \/ 6/);
  assert.match(html, /35:00/);
  assert.match(html, /เมื่อ 30 นาทีก่อน/);
  assert.match(html, />ดูสรุปเต็ม<\/button>/);
  assert.doesNotMatch(html, /idle-card-stale|data-stale="true"/);
});

test("last-match card: unknown result is an em-dash label, never a win or loss", () => {
  const html = render({ hostRecord: record({ endValues: { ...record().endValues, result: null, kills: 40 } }) });
  assert.match(html, /— ไม่ทราบ/);
  assert.doesNotMatch(html, />ชนะ<|>แพ้</);
});

test("last-match card: Insights button only with a ready linked bundle, otherwise a muted hint", () => {
  const watcher = { state: "unknown", folder: "known", lastScanAtMs: null };
  const ready = render({ hostRecord: record(), replay: { ready: true, matchKey: "hash-7", watcher } });
  assert.match(ready, />เปิดใน Insights<\/button>/);
  const hint = render({ hostRecord: record(), replay: { ready: false, matchKey: "hash-7", watcher } });
  assert.doesNotMatch(hint, /เปิดใน Insights/);
  assert.match(hint, /class="[^"]*idle-hint[^"]*"[^>]*>[^<]*รีเพลย์/);
});

test("last-match card: a history fallback has no summary button; a stale match is dashed with its date", () => {
  const html = render({ history: historyWith([entry({ endedAt: sec(new Date(2026, 11, 14, 20)) })]) });
  assert.doesNotMatch(html, /ดูสรุปเต็ม/);
  assert.match(html, /idle-card-stale/);
  assert.match(html, /data-stale="true"/);
  assert.match(html, /14\/12\/2026/);
});

test("empty, loading and unavailable history render explicit text, no example rows", () => {
  const empty = render();
  assert.match(empty, /ยังไม่มีแมตช์ที่บันทึก/);
  assert.match(empty, /วันนี้ยังไม่มีแมตช์/);
  const loading = render({ historyState: "loading", history: null });
  assert.match(loading, /aria-busy="true"/);
  assert.equal(count(loading, /class="idle-skeleton" role="status" aria-label="กำลังโหลด…"><span><\/span><span><\/span><span><\/span><\/div>/g), 2);
  const failed = render({ historyState: "failed", history: null });
  assert.equal(count(failed, /อ่านประวัติแมตช์ในเครื่องไม่ได้/g), 2);
});

test("today tile: counts, W/L, win rate, all-modes label, link to Overview; nothing from yesterday", () => {
  const history = historyWith([
    entry({ matchKey: "a", endedAt: sec(new Date(2026, 11, 16, 11)), result: "win" }),
    entry({ matchKey: "b", endedAt: sec(new Date(2026, 11, 16, 10)), result: "loss" }),
    entry({ matchKey: "y", endedAt: sec(new Date(2026, 11, 15, 20)), result: "win" }),
  ]);
  const html = render({ history });
  assert.match(html, /วันนี้/);
  assert.match(html, /2 แมตช์ · 1\/1 · 50%/);
  assert.match(html, /รวมทุกโหมด|ทุกโหมด/);
  assert.match(html, />ดูทั้งหมดที่ภาพรวม<\/button>/);
  assert.doesNotMatch(html, /เมื่อวาน|Yesterday|ฮีโร่ผลงานดีที่สุด/);
});

test("pack line renders only for a blocker, with its link or retry", () => {
  assert.doesNotMatch(render(), /idle-pack/);
  const noPack = render({ pack: { listing: "ok", active: false, media: "ready" } });
  assert.match(noPack, /ยังไม่ได้เลือกแพ็กเสียง — เสียงประกาศจะยังไม่เล่น/);
  assert.match(noPack, />ไปที่แพ็กเสียง<\/button>/);
  const failed = render({ pack: { listing: "failed", active: false, media: null } });
  assert.match(failed, /อ่านรายการแพ็กเสียงไม่ได้/);
  assert.match(failed, /ลองอีกครั้ง<\/button>/);
});

test("English copy renders the same structure", () => {
  const html = render({ locale: "en", steam: steam({ dota_running: false }), hostRecord: record() });
  assert.match(html, /Dota 2 is closed/);
  assert.match(html, />Start Dota 2<\/button>/);
  assert.match(html, /Last match/);
  assert.match(html, />View full summary<\/button>/);
  assert.match(html, /lang="en"|data-locale="en"/);
});
