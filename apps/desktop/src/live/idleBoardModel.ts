// Live Idle Board model (UI-002 amended by DEC-LIVE-IDLE-BOARD-20261216; UX-SPEC section 4.0.1).
// Pure: every input is data the app already holds, and an unknown input stays unknown (checking text, an em dash or an
// explicit unavailable message), never a fabricated ready state, zero or placeholder hero.
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { allModesScopeLabel, formatDuration, type MatchHistory } from "../overview/overviewModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { displayHeroName } from "../deck/heroName.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { deriveLaunchView, type SteamStatus } from "../steam/model.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { gsiCopy, type GsiPhase } from "../shell/gsiSetupModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { pregameDashboardModel } from "./pregameDashboardModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import type { LastFinishedMatchView } from "./postGameSummaryModel.ts";

type Locale = "th" | "en";

// ---------------------------------------------------------------- layout selector

/** The centred Live field is either the ten-card field (draft, pregame, live, post-game summary) or the Idle Board. */
export type LiveFieldKind = "field" | "idle";

/**
 * Idle phases are none, unsupported, unknown (no phase), host lost, and any phase after the post-game summary was closed.
 * Draft, pregame, live and post_game otherwise keep the ten-card field, and a summary that is visible
 * (post_game, or a deliberate reopen from the last-match card) keeps the field too.
 */
export function liveFieldKind(input: { phase: string | null; hostLost: boolean; showPostGame: boolean; summaryClosed?: boolean }): LiveFieldKind {
  if (input.hostLost) return "idle";
  if (input.showPostGame) return "field";
  if (input.summaryClosed) return "idle";
  return input.phase === "draft" || input.phase === "pregame" || input.phase === "live" || input.phase === "post_game" ? "field" : "idle";
}

// ---------------------------------------------------------------- copy

const COPY = {
  th: {
    boardLabel: "บอร์ดรอแมตช์",
    headline: {
      checking: { title: "กำลังตรวจสถานะ…", sentence: "กำลังอ่านสถานะ Steam และ Dota 2" },
      host_lost: { title: "ระบบหลักไม่ตอบ", sentence: "ค่าที่เห็นเป็นข้อมูลล่าสุดที่ได้รับ" },
      steam_missing: { title: "ไม่พบ Steam", sentence: "เปิด Steam แล้วลองใหม่" },
      gsi_missing: { title: "ยังไม่ได้ติดตั้งไฟล์เชื่อมต่อ Dota 2", sentence: "Kohbor ต้องใช้ไฟล์นี้เพื่อรู้ว่าแมตช์เริ่มเมื่อไร" },
      dota_closed: { title: "Dota 2 ยังไม่เปิด", sentence: "กดเริ่มเมื่อพร้อมเล่น" },
      dota_unknown: { title: "ตรวจสถานะ Dota 2 ไม่ได้", sentence: "ยังไม่ทราบว่า Dota 2 เปิดอยู่หรือไม่" },
      launching: { title: "กำลังเปิด Dota 2…", sentence: "Steam กำลังเปิดเกม รอสักครู่" },
      gsi_restart: { title: "ติดตั้งแล้ว — ปิดแล้วเปิด Dota 2 ใหม่หนึ่งครั้ง", sentence: "ข้อมูลจากเกมจะเริ่มเข้ามาหลังเปิดเกมใหม่" },
      gsi_stale: { title: "ข้อมูลจากเกมหยุดมาแล้ว", sentence: "ตรวจการเชื่อมต่อที่หน้าสถานะ" },
      gsi_problem: { title: "การเชื่อมต่อมีปัญหา", sentence: "ตรวจการเชื่อมต่อที่หน้าสถานะ" },
      game_loading: { title: "กำลังโหลดเกม", sentence: "Dota 2 กำลังโหลด รอสักครู่" },
      ready: { title: "พร้อมแล้ว — รอเริ่มแมตช์", sentence: "Dota 2 เปิดอยู่และรับข้อมูลจากเกมได้" },
    },
    startDota: "เริ่ม Dota 2",
    openStatus: "ไปหน้าสถานะ",
    dimLabel: "ข้อมูลล่าสุดที่ได้รับ",
    lastMatch: "แมตช์ล่าสุด",
    openSummary: "ดูสรุปเต็ม",
    openInsights: "เปิดใน Insights",
    win: "ชนะ",
    loss: "แพ้",
    resultUnknown: "— ไม่ทราบ",
    kda: "K/D/A",
    emptyMatch: "ยังไม่มีแมตช์ที่บันทึก",
    emptyMatchHint: "เล่น Dota 2 หนึ่งแมตช์ แล้ว Kohbor จะบันทึกผลไว้ในเครื่องนี้ (ต้องตั้งค่า GSI ก่อน)",
    historyUnavailable: "อ่านประวัติแมตช์ในเครื่องไม่ได้",
    replayHint: "ยังไม่มีรีเพลย์ของแมตช์นี้ — ดาวน์โหลดใน Dota 2 หรือเปิดการดึงอัตโนมัติ ที่ ตั้งค่า → รีเพลย์และ AI",
    today: "วันนี้",
    matchCount: (n: number) => `${n} แมตช์`,
    noMatchToday: "วันนี้ยังไม่มีแมตช์",
    openOverview: "ดูทั้งหมดที่ภาพรวม",
    packNone: "ยังไม่ได้เลือกแพ็กเสียง — เสียงประกาศจะยังไม่เล่น",
    packNotReady: "แพ็กเสียงยังไม่พร้อม — เสียงประกาศอาจยังไม่เล่น",
    packUnreadable: "อ่านรายการแพ็กเสียงไม่ได้",
    openPacks: "ไปที่แพ็กเสียง",
    retry: "ลองอีกครั้ง",
    loading: "กำลังโหลด…",
    justNow: "เมื่อครู่",
    minutesAgo: (n: number) => `เมื่อ ${n} นาทีก่อน`,
    hoursAgo: (n: number) => `เมื่อ ${n} ชั่วโมงก่อน`,
  },
  en: {
    boardLabel: "Waiting-for-match board",
    headline: {
      checking: { title: "Checking status…", sentence: "Reading the Steam and Dota 2 status" },
      host_lost: { title: "The host is not responding", sentence: "The values shown are the last ones received" },
      steam_missing: { title: "Steam not found", sentence: "Open Steam and try again" },
      gsi_missing: { title: "The Dota 2 connection file is not installed", sentence: "Kohbor needs this file to know when a match starts" },
      dota_closed: { title: "Dota 2 is closed", sentence: "Press start when you are ready to play" },
      dota_unknown: { title: "Dota 2 status unknown", sentence: "It is not known whether Dota 2 is running" },
      launching: { title: "Launching Dota 2…", sentence: "Steam is opening the game, please wait" },
      gsi_restart: { title: "Installed — restart Dota 2 once", sentence: "Game data starts arriving after the restart" },
      gsi_stale: { title: "Game data stopped arriving", sentence: "Check the connection on the Status page" },
      gsi_problem: { title: "The connection has a problem", sentence: "Check the connection on the Status page" },
      game_loading: { title: "Loading the game", sentence: "Dota 2 is loading, please wait" },
      ready: { title: "Ready — waiting for a match", sentence: "Dota 2 is running and sending game data" },
    },
    startDota: "Start Dota 2",
    openStatus: "Open Status",
    dimLabel: "Last received data",
    lastMatch: "Last match",
    openSummary: "View full summary",
    openInsights: "Open in Insights",
    win: "Win",
    loss: "Loss",
    resultUnknown: "— unknown",
    kda: "K/D/A",
    emptyMatch: "No matches recorded yet",
    emptyMatchHint: "Play one Dota 2 match and Kohbor will record the result on this computer (GSI must be set up first)",
    historyUnavailable: "Local match history is unavailable",
    replayHint: "No replay for this match yet — download it in Dota 2 or turn on automatic fetching in Settings → Replay & AI",
    today: "Today",
    matchCount: (n: number) => n === 1 ? "1 match" : `${n} matches`,
    noMatchToday: "No matches today",
    openOverview: "See all in Overview",
    packNone: "No announcer pack is selected — announcements will not play",
    packNotReady: "The announcer pack is not ready — announcements may not play",
    packUnreadable: "The pack list could not be read",
    openPacks: "Go to sound packs",
    retry: "Retry",
    loading: "Loading…",
    justNow: "just now",
    minutesAgo: (n: number) => `${n} min ago`,
    hoursAgo: (n: number) => `${n} h ago`,
  },
} as const;

export function idleBoardCopy(locale: Locale) {
  return COPY[locale];
}

// ---------------------------------------------------------------- view types

export type IdleHeadlineKind = keyof typeof COPY.th.headline;
export type IdleTone = "accent" | "warning" | "stale" | "line";
export type IdleActionKind = "start_dota" | "install_gsi" | "open_status";

export interface IdleBoardInput {
  locale: Locale;
  now: Date;
  hostLost: boolean;
  /** GSI intake phase from the host status, or null while no status has arrived. */
  gsi: GsiPhase | null;
  steam: SteamStatus | null;
  /** The launcher has a request in flight or is waiting for the next Steam status. */
  launchBusy: boolean;
  historyState: "loading" | "ok" | "failed";
  history: MatchHistory | null;
  /** The host-owned last-finished-match record (survives phase changes and restarts). */
  hostRecord: LastFinishedMatchView | null;
  replay: { ready: boolean; matchKey: string | null } | null;
  pack: { listing: "loading" | "ok" | "unreadable" | "failed"; active: boolean; media: "ready" | "not_ready" | "unavailable" | null };
  /** The setup checklist offers install or Start Dota 2: the board keeps its headline without the button. */
  setupActionShown?: boolean;
}

export interface IdleAction {
  kind: IdleActionKind;
  label: string;
  disabled: boolean;
  reason: string | null;
}

export interface LastMatchView {
  state: "loading" | "empty" | "unavailable" | "ready";
  source: "host" | "history" | null;
  matchKey: string | null;
  /** The hero id behind heroName, for the portrait; null shows the neutral tile. */
  heroId: string | null;
  heroName: string;
  result: "win" | "loss" | null;
  resultLabel: string;
  kda: string;
  duration: string;
  ageText: string;
  /** Past about one day: the card shows the date and a dashed border (a display convention, not a threshold). */
  stale: boolean;
  /** Only a host record can reopen the full summary. */
  canOpenSummary: boolean;
  insights: { kind: "ready"; matchKey: string } | { kind: "hint"; text: string };
  emptyMessage: string | null;
  emptyHint: string | null;
  unavailableMessage: string | null;
}

export interface TodayView {
  state: "loading" | "unavailable" | "none_today" | "ready";
  matches: number | null;
  wins: number | null;
  losses: number | null;
  winRate: number | null;
  scopeLabel: string | null;
  message: string | null;
}

export interface PackLineView {
  kind: "no_pack" | "media_not_ready" | "unreadable";
  text: string;
  retry: boolean;
}

export interface IdleBoardView {
  headline: { kind: IdleHeadlineKind; tone: IdleTone; title: string; sentence: string; loading: boolean };
  action: IdleAction | null;
  dimmed: boolean;
  dimLabel: string | null;
  lastMatch: LastMatchView;
  today: TodayView;
  pack: PackLineView | null;
}

// ---------------------------------------------------------------- headline (first applicable state wins)

function headlineKind(input: IdleBoardInput): IdleHeadlineKind {
  const { steam, gsi } = input;
  if (input.hostLost) return "host_lost";
  if (steam === null || gsi === null) return "checking";
  if (steam.steam_running === false) return "steam_missing";
  if (gsi === "not_installed") return "gsi_missing";
  if (input.launchBusy || steam.launch_pending || steam.minimap_state === "launching") return "launching";
  if (steam.dota_running === false) return "dota_closed";
  if (steam.dota_running === null) return "dota_unknown";
  // Dota 2 is running from here on: only now can GSI waiting, stale or a problem be reported.
  if (gsi === "waiting_restart") return "gsi_restart";
  if (gsi === "stale") return "gsi_stale";
  if (gsi === "problem") return "gsi_problem";
  if (gsi === "starting") return "checking";
  // minimap_state "loading" only means Dota is running with no match phase (main menu, lobby, after a match): that is the ready state.
  // Only "first_frame" (a match is starting) is a game loading, and the field layout normally takes over before it shows here.
  if (steam.minimap_state === "first_frame") return "game_loading";
  return "ready";
}

const TONE: Record<IdleHeadlineKind, IdleTone> = {
  checking: "line", host_lost: "warning", steam_missing: "stale", gsi_missing: "warning", dota_closed: "line", dota_unknown: "line",
  launching: "line", gsi_restart: "warning", gsi_stale: "warning", gsi_problem: "warning", game_loading: "line", ready: "accent",
};

function actionFor(kind: IdleHeadlineKind, input: IdleBoardInput): IdleAction | null {
  const text = COPY[input.locale];
  if (input.setupActionShown && (kind === "gsi_missing" || kind === "dota_closed" || kind === "launching")) return null;
  switch (kind) {
    case "gsi_missing":
      return { kind: "install_gsi", label: gsiCopy(input.locale).action, disabled: false, reason: null };
    case "dota_closed":
    case "launching": {
      const view = deriveLaunchView(input.steam, input.launchBusy, input.locale);
      // While launching the button is always disabled; the launcher's own reason text is reused when it has one.
      const launching = kind === "launching";
      return { kind: "start_dota", label: text.startDota, disabled: launching || !view.enabled,
        reason: view.reason ?? (launching ? (input.locale === "th" ? "กำลังเปิดอยู่" : "Launch pending") : null) };
    }
    case "gsi_stale":
    case "gsi_problem":
      return { kind: "open_status", label: text.openStatus, disabled: false, reason: null };
    default:
      return null;
  }
}

// ---------------------------------------------------------------- last match

function heroLabel(hero: string | null): string {
  if (hero === null) return "—";
  const numeric = hero.match(/^opendota_hero_id_([1-9][0-9]*)$/)?.[1];
  if (numeric) return `#${numeric}`;
  const shown = displayHeroName(hero);
  // An id that is not an internal hero key comes back unchanged: that is not a name, so it stays unknown.
  return shown === null || shown.name === shown.rawId ? "—" : shown.name;
}

function ageOf(endedAtSeconds: number, now: Date, locale: Locale): { text: string; stale: boolean } {
  const nowSeconds = Math.floor(now.getTime() / 1000);
  if (!Number.isFinite(endedAtSeconds) || endedAtSeconds <= 0 || endedAtSeconds > nowSeconds) return { text: "—", stale: false };
  const elapsed = nowSeconds - endedAtSeconds;
  const text = COPY[locale];
  if (elapsed < 60) return { text: text.justNow, stale: false };
  if (elapsed < 3600) return { text: text.minutesAgo(Math.floor(elapsed / 60)), stale: false };
  if (elapsed < 86_400) return { text: text.hoursAgo(Math.floor(elapsed / 3600)), stale: false };
  const date = new Date(endedAtSeconds * 1000).toLocaleDateString(locale === "th" ? "th-TH-u-ca-gregory" : "en-GB", { day: "2-digit", month: "2-digit", year: "numeric" });
  return { text: date, stale: true };
}

const statText = (value: number | null) => value === null ? "—" : String(value);

function lastMatchView(input: IdleBoardInput): LastMatchView {
  const text = COPY[input.locale];
  const base: LastMatchView = {
    state: "empty", source: null, matchKey: null, heroId: null, heroName: "—", result: null, resultLabel: text.resultUnknown, kda: "— / — / —", duration: "—",
    ageText: "—", stale: false, canOpenSummary: false, insights: { kind: "hint", text: text.replayHint },
    emptyMessage: null, emptyHint: null, unavailableMessage: null,
  };
  const resultLabel = (result: "win" | "loss" | null) => result === "win" ? text.win : result === "loss" ? text.loss : text.resultUnknown;
  const record = input.hostRecord;
  const entries = input.history?.entries.filter(entry => entry.source === "kohbor").slice().sort((a, b) => b.endedAt - a.endedAt) ?? [];
  const insightsFor = (matchKey: string | null): LastMatchView["insights"] =>
    matchKey !== null && input.replay?.ready === true && input.replay.matchKey === matchKey
      ? { kind: "ready", matchKey } : { kind: "hint", text: text.replayHint };
  if (record) {
    const age = ageOf(record.endedAt, input.now, input.locale);
    const values = record.endValues;
    return { ...base, state: "ready", source: "host", matchKey: record.matchKey, heroId: values.heroId, heroName: heroLabel(values.heroId), result: values.result,
      resultLabel: resultLabel(values.result), kda: `${statText(values.kills)} / ${statText(values.deaths)} / ${statText(values.assists)}`,
      duration: formatDuration(values.durationSeconds), ageText: age.text, stale: age.stale, canOpenSummary: true, insights: insightsFor(record.matchKey) };
  }
  if (input.historyState === "loading") return { ...base, state: "loading" };
  if (input.historyState === "failed" || input.history === null) return { ...base, state: "unavailable", unavailableMessage: text.historyUnavailable };
  const newest = entries[0];
  if (!newest) return { ...base, state: "empty", emptyMessage: text.emptyMatch, emptyHint: text.emptyMatchHint };
  const age = ageOf(newest.endedAt, input.now, input.locale);
  return { ...base, state: "ready", source: "history", matchKey: newest.matchKey, heroId: newest.hero, heroName: heroLabel(newest.hero), result: newest.result,
    resultLabel: resultLabel(newest.result), kda: `${statText(newest.kills)} / ${statText(newest.deaths)} / ${statText(newest.assists)}`,
    duration: formatDuration(newest.durationS), ageText: age.text, stale: age.stale, canOpenSummary: false, insights: insightsFor(newest.matchKey) };
}

// ---------------------------------------------------------------- today, pack

function todayView(input: IdleBoardInput): TodayView {
  const text = COPY[input.locale];
  const empty: TodayView = { state: "loading", matches: null, wins: null, losses: null, winRate: null, scopeLabel: null, message: null };
  if (input.historyState === "loading") return empty;
  if (input.historyState === "failed" || input.history === null) return { ...empty, state: "unavailable", message: text.historyUnavailable };
  const dashboard = pregameDashboardModel(input.history, input.now, input.locale);
  const today = dashboard.today;
  if (today.matches === 0) return { ...empty, state: "none_today", message: text.noMatchToday };
  return { state: "ready", matches: today.matches, wins: today.wins, losses: today.losses, winRate: today.winRate,
    scopeLabel: dashboard.scopeLabel ?? allModesScopeLabel(input.locale), message: null };
}

function packLine(input: IdleBoardInput): PackLineView | null {
  const text = COPY[input.locale];
  if (input.hostLost) return null;
  const { listing, active, media } = input.pack;
  if (listing === "failed" || listing === "unreadable") return { kind: "unreadable", text: text.packUnreadable, retry: true };
  if (listing !== "ok") return null;
  if (!active) return { kind: "no_pack", text: text.packNone, retry: false };
  if (media === "not_ready") return { kind: "media_not_ready", text: text.packNotReady, retry: false };
  return null;
}

export function idleBoardModel(input: IdleBoardInput): IdleBoardView {
  const kind = headlineKind(input);
  const copy = COPY[input.locale].headline[kind];
  return {
    headline: { kind, tone: TONE[kind], title: copy.title, sentence: copy.sentence, loading: kind === "checking" },
    action: actionFor(kind, input),
    dimmed: kind === "host_lost",
    dimLabel: kind === "host_lost" ? COPY[input.locale].dimLabel : null,
    lastMatch: lastMatchView(input),
    today: todayView(input),
    pack: packLine(input),
  };
}
