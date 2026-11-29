import type { ReplayLibraryEntry, ReplayStatus } from "./replayLibraryClient";
import type { MatchBundle } from "./matchBundle";
import { replayPackForPatch, type ReplayPatchData } from "./replayPack.mjs";

export interface ReplayMetadata {
  matchDate: number | null;
  ownHero: string | null;
  heroNames: string[];
  durationS: number | null;
}

export interface ReplayListCopy {
  states: {
    available: string;
    queued: string;
    parsing: string;
    ready: string;
    evicted: string;
    needs_pack: string;
    failed: (reason: string) => string;
  };
  source: { dota: string; manual: string };
  unknown: string;
  noDate: string;
  dateAdded: (date: string) => string;
  duration: (duration: string) => string;
  heroes: (names: string[]) => string;
}

export interface ReplayListItem {
  matchId: string;
  status: ReplayStatus;
  statusLabel: string;
  canOpen: boolean;
  canParse: boolean;
  showReparse: boolean;
  canReparse: boolean;
  bundleSchema: "3.0" | "3.1" | "3.2" | "3.3" | null;
  sourceLabel: string;
  addedDateLabel: string;
  matchDateLabel: string;
  heroesLabel: string;
  durationLabel: string;
}

const dateLocale = (locale: "th" | "en") => locale === "th" ? "th-TH-u-ca-gregory" : "en-US";
const matchDateTimeZone = "Asia/Bangkok";

export type ReplayDateFilter = "all" | "today" | "7days" | "30days" | "specific";
export type ReplayResultFilter = "all" | "win" | "loss";

export function replayEntryTimeMs(entry: ReplayLibraryEntry): number | null {
  const linkedSeconds = entry.local_history?.ended_at_unix_s;
  if (typeof linkedSeconds === "number" && Number.isFinite(linkedSeconds)) return linkedSeconds * 1000;
  const parsed = entry.match_date_utc ? Date.parse(entry.match_date_utc) : NaN;
  return Number.isFinite(parsed) ? parsed : null;
}

export function replayEntryHero(entry: ReplayLibraryEntry): string | null {
  if (entry.local_history) return entry.own_hero ?? null;
  return entry.bundle_identity?.own_hero ?? null;
}

export function replayEntryResult(entry: ReplayLibraryEntry): "win" | "loss" | null {
  return entry.local_history?.result ?? entry.bundle_identity?.result ?? null;
}

export function formatReplayMatchDate(timestampMs: number, locale: "th" | "en", includeTime = false): string {
  const options: Intl.DateTimeFormatOptions = {
    dateStyle: "medium",
    ...(includeTime ? { timeStyle: "short" as const } : {}),
    timeZone: matchDateTimeZone,
  };
  return new Intl.DateTimeFormat(locale === "th" ? "th-TH" : "en-US", options).format(new Date(timestampMs));
}

export function formatReplayMatchTime(timestampMs: number, locale: "th" | "en"): string {
  return new Intl.DateTimeFormat(locale === "th" ? "th-TH" : "en-US", {
    hour: "2-digit", minute: "2-digit", timeZone: matchDateTimeZone,
  }).format(new Date(timestampMs));
}

function replayDayKey(timestampMs: number): string {
  const parts = new Intl.DateTimeFormat("en-CA", {
    year: "numeric", month: "2-digit", day: "2-digit", timeZone: matchDateTimeZone,
  }).formatToParts(new Date(timestampMs));
  const part = (type: string) => parts.find(value => value.type === type)?.value ?? "";
  return `${part("year")}-${part("month")}-${part("day")}`;
}

export function groupReplayMatches(
  entries: readonly ReplayLibraryEntry[],
  options: { dateFilter: ReplayDateFilter; resultFilter: ReplayResultFilter; specificDay: string; now: number; unknownDay: string },
): Array<{ dateKey: string | null; label: string; entries: ReplayLibraryEntry[] }> {
  const today = replayDayKey(options.now);
  const cutoff = options.dateFilter === "7days" ? options.now - 7 * 24 * 60 * 60 * 1000
    : options.dateFilter === "30days" ? options.now - 30 * 24 * 60 * 60 * 1000 : null;
  const selected = entries.flatMap((entry, index) => {
    const time = replayEntryTimeMs(entry);
    const day = time === null ? null : replayDayKey(time);
    if (options.resultFilter !== "all" && replayEntryResult(entry) !== options.resultFilter) return [];
    if (options.dateFilter === "today" && day !== today) return [];
    if (options.dateFilter === "specific" && day !== options.specificDay) return [];
    if (cutoff !== null && (time === null || time < cutoff || time > options.now)) return [];
    return [{ entry, index, time, day }];
  });
  selected.sort((left, right) => {
    if (left.day === null || right.day === null) return left.day === right.day ? left.index - right.index : left.day === null ? 1 : -1;
    return (right.time ?? 0) - (left.time ?? 0) || left.index - right.index;
  });
  const grouped = new Map<string | null, typeof selected>();
  for (const row of selected) grouped.set(row.day, [...(grouped.get(row.day) ?? []), row]);
  const keys = [...grouped.keys()].sort((left, right) => left === null ? 1 : right === null ? -1 : right.localeCompare(left));
  return keys.map(dateKey => {
    const rows = grouped.get(dateKey) ?? [];
    const time = rows[0]?.time;
    return {
      dateKey,
      label: time === null || time === undefined ? options.unknownDay : formatReplayMatchDate(time, "th"),
      entries: rows.map(row => row.entry),
    };
  });
}

export function replayStatusLabel(status: ReplayStatus, copy: ReplayListCopy["states"]): string {
  switch (status.state) {
    case "available": return copy.available;
    case "queued": return copy.queued;
    case "parsing": return copy.parsing;
    case "ready": return copy.ready;
    case "evicted": return copy.evicted;
    case "needs_pack": return copy.needs_pack;
    case "failed": return copy.failed(status.reason);
  }
}

export function replayListViewModel(
  entries: readonly ReplayLibraryEntry[],
  metadata: Readonly<Record<string, ReplayMetadata>>,
  copy: ReplayListCopy,
  locale: "th" | "en",
  statusOverrides: Readonly<Record<string, ReplayStatus>> = {},
): ReplayListItem[] {
  const formatter = new Intl.DateTimeFormat(dateLocale(locale), { year: "numeric", month: "short", day: "numeric" });
  return entries.map(entry => {
    const detail = metadata[entry.match_id];
    let status = statusOverrides[entry.match_id] ?? entry.status;
    const packLookup = replayPackForPatch(entry.patch);
    if (status.state === "ready" && packLookup.state === "needs_pack") status = { state: "needs_pack" };
    const added = new Date(entry.created_at_unix_ms);
    const addedLabel = Number.isFinite(added.getTime()) ? formatter.format(added) : copy.unknown;
    const matchDateMs = replayEntryTimeMs(entry) ?? detail?.matchDate;
    const matchDate = matchDateMs === null || matchDateMs === undefined || !Number.isFinite(matchDateMs)
      ? copy.unknown : formatReplayMatchDate(matchDateMs, locale);
    const durationS = entry.duration_s ?? detail?.durationS;
    const duration = durationS === null || durationS === undefined
      ? copy.unknown : copy.duration(formatDuration(durationS));
    const ownHero = replayEntryHero(entry) ?? detail?.ownHero ?? null;
    const ownHeroSlug = ownHero?.replace(/^npc_dota_hero_/, "") ?? null;
    const ownHeroName = ownHeroSlug
      ? (packLookup.state === "ready" ? packLookup.pack.hero_names[ownHeroSlug] : undefined)
        ?? ownHeroSlug.replaceAll("_", " ")
      : null;
    const heroNames = ownHeroName ? [ownHeroName] : [];
    return {
      matchId: entry.match_id,
      status,
      statusLabel: replayStatusLabel(status, copy.states),
      canOpen: entry.status.state === "ready"
        && packLookup.state === "ready"
        && status.state !== "needs_pack",
      canParse: entry.status.state === "available" || entry.status.state === "failed"
        || (entry.status.state === "evicted" && entry.source_exists === true),
      showReparse: entry.status.state === "ready",
      canReparse: entry.status.state === "ready"
        && entry.source_exists === true
        && status.state !== "queued"
        && status.state !== "parsing",
      bundleSchema: entry.bundle_schema ?? null,
      sourceLabel: entry.source === "dota_replays_folder" ? copy.source.dota : copy.source.manual,
      addedDateLabel: copy.dateAdded(addedLabel),
      matchDateLabel: matchDate,
      heroesLabel: heroNames.length ? copy.heroes(heroNames) : copy.unknown,
      durationLabel: duration,
    };
  });
}

export function replayMetadataFromBundle(bundle: MatchBundle, pack: ReplayPatchData | null): ReplayMetadata {
  const meta = bundle.match.meta;
  const endTime = isRecord(meta) && typeof meta.end_time_utc === "string" ? Date.parse(meta.end_time_utc) : NaN;
  const heroes = Array.isArray(bundle.match.heroes) ? bundle.match.heroes : [];
  const markedOwn = heroes.find(value => isRecord(value) && (value.own === true || value.is_own === true));
  const ownHeroValue = isRecord(meta) && typeof meta.own_hero === "string"
    ? meta.own_hero
    : isRecord(markedOwn) && typeof markedOwn.id === "string" ? markedOwn.id : null;
  const ownHero = typeof ownHeroValue === "string" && ownHeroValue.startsWith("npc_dota_hero_")
    ? ownHeroValue : null;
  const heroNames = [...new Set(heroes.flatMap(value => {
    if (!isRecord(value) || typeof value.id !== "string") return [];
    const slug = value.id.replace(/^npc_dota_hero_/, "");
    return [pack?.hero_names[slug] ?? slug.replaceAll("_", " ")];
  }))];
  return {
    matchDate: Number.isFinite(endTime) ? endTime : null,
    ownHero,
    heroNames,
    durationS: bundle.durationS,
  };
}

function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "";
  const whole = Math.floor(seconds);
  const hours = Math.floor(whole / 3600);
  const minutes = Math.floor((whole % 3600) / 60);
  const remainder = whole % 60;
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${String(remainder).padStart(2, "0")}`
    : `${minutes}:${String(remainder).padStart(2, "0")}`;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
