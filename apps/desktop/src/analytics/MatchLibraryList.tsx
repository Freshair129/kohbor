import type { Locale } from "../copy";
import { ANALYTICS_MATCH_LIST_COPY } from "../copy";
import { BUNDLED } from "../replay/bundledIcons";
import { clock } from "../replay/coach";
import type { ReplayLibraryEntry, ReplayStatus } from "../replay/replayLibraryClient";
import {
  formatReplayMatchDate, formatReplayMatchTime, replayEntryHero, replayEntryResult, replayEntryTimeMs,
  type ReplayDateFilter, type ReplayResultFilter, type groupReplayMatches,
} from "../replay/replayLibraryModel";
import { analyticsReplayAction, UNKNOWN_VALUE } from "./analyticsModel";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);

export function thaiDate(entry: ReplayLibraryEntry | null, locale: Locale): string {
  const timestamp = entry ? replayEntryTimeMs(entry) : null;
  return timestamp === null ? UNKNOWN_VALUE : formatReplayMatchDate(timestamp, locale, true);
}

export function displayHeroName(value: string | null | undefined): string {
  if (!value) return UNKNOWN_VALUE;
  return value.replace(/^npc_dota_hero_/, "").split("_").filter(Boolean)
    .map(part => part[0]!.toLocaleUpperCase() + part.slice(1)).join(" ") || UNKNOWN_VALUE;
}

export function statusText(status: ReplayStatus, locale: Locale) {
  const labels: Record<ReplayStatus["state"], [string, string]> = {
    available: ["ยังไม่วิเคราะห์", "Not parsed"], queued: ["รอคิว", "Queued"], parsing: ["กำลังวิเคราะห์", "Parsing"],
    ready: ["พร้อมดู", "Ready to view"], needs_pack: ["ยังไม่มีข้อมูลประกอบ", "Required data unavailable"], failed: ["วิเคราะห์ไม่สำเร็จ", "Parsing failed"],
    evicted: ["นำข้อมูลรีเพลย์ออกแล้ว", "Replay data removed"],
  };
  const label = labels[status.state]; return locale === "th" ? label[0] : label[1];
}

/** What a row can do. The overlay and the Profile Matches view (UI-041) hand in the same host actions. */
export interface MatchLibraryActions {
  onOpen: (entry: ReplayLibraryEntry) => void;
  onParse: (entry: ReplayLibraryEntry) => void;
  onReparse: (entry: ReplayLibraryEntry) => void;
  onPin: (entry: ReplayLibraryEntry) => void;
  onRemove: (entry: ReplayLibraryEntry) => void;
}

export interface MatchLibraryFilters {
  dateFilter: ReplayDateFilter;
  resultFilter: ReplayResultFilter;
  specificDay: string;
  onDateFilter: (value: ReplayDateFilter) => void;
  onResultFilter: (value: ReplayResultFilter) => void;
  onSpecificDay: (value: string) => void;
}

/** Why a value on a row is "—" (UI-041): shown as the tooltip of that value. */
export type MatchRowReasons = Readonly<Record<string, { hero: string | null; result: string | null; duration: string | null }>>;

/** The filters and the day-grouped rows of the match library: one component for the match list overlay and the Profile Matches view. */
export function MatchLibraryList({ locale, groups, count, selectedId, filters, actions, reasons }: {
  locale: Locale;
  groups: ReturnType<typeof groupReplayMatches>;
  count: number;
  selectedId: string | null;
  filters: MatchLibraryFilters;
  actions: MatchLibraryActions;
  reasons?: MatchRowReasons;
}) {
  return <>
    <div className="analytics-match-list-filters">
      <div className="analytics-library-filters" role="group" aria-label={ANALYTICS_MATCH_LIST_COPY.filterByDay}>
        {(["all", "today", "7days", "30days"] as const).map(value => <button key={value} type="button" aria-pressed={filters.dateFilter === value}
          onClick={() => filters.onDateFilter(value)}>{value === "all" ? ANALYTICS_MATCH_LIST_COPY.dateFilters.all
            : value === "today" ? ANALYTICS_MATCH_LIST_COPY.dateFilters.today
              : value === "7days" ? ANALYTICS_MATCH_LIST_COPY.dateFilters.sevenDays : ANALYTICS_MATCH_LIST_COPY.dateFilters.thirtyDays}</button>)}
        <label className="analytics-match-date-filter">{ANALYTICS_MATCH_LIST_COPY.dateFilters.specific}
          <input type="date" aria-label={ANALYTICS_MATCH_LIST_COPY.datePicker} value={filters.specificDay}
            onChange={event => { const value = event.currentTarget.value; filters.onSpecificDay(value); filters.onDateFilter(value ? "specific" : "all"); }} />
        </label>
      </div>
      <div className="analytics-library-filters" role="group" aria-label={ANALYTICS_MATCH_LIST_COPY.filterByResult}>
        {(["win", "loss", "all"] as const).map(value => <button key={value} type="button" aria-pressed={filters.resultFilter === value}
          onClick={() => filters.onResultFilter(value)}>{ANALYTICS_MATCH_LIST_COPY.resultFilters[value]}</button>)}
      </div>
      <p className="analytics-match-list-count" role="status">{ANALYTICS_MATCH_LIST_COPY.count(count)}</p>
    </div>
    <div className="analytics-match-list" role="list" aria-label={ANALYTICS_MATCH_LIST_COPY.title}>
      <div className="analytics-match-list-columns" aria-hidden="true">
        <span>{ANALYTICS_MATCH_LIST_COPY.columns.time}</span><span />
        <span>{ANALYTICS_MATCH_LIST_COPY.columns.hero}</span>
        <span>{ANALYTICS_MATCH_LIST_COPY.columns.result}</span>
        <span>{ANALYTICS_MATCH_LIST_COPY.columns.duration}</span>
        <span>{ANALYTICS_MATCH_LIST_COPY.columns.status}</span>
        <span>{ANALYTICS_MATCH_LIST_COPY.columns.actions}</span>
      </div>
      {groups.length === 0 && <p className="analytics-data-message">{ANALYTICS_MATCH_LIST_COPY.noMatches}</p>}
      {groups.map(group => <section className="analytics-match-day" key={group.dateKey ?? "unknown-day"}>
        <h3>{group.label}</h3>
        {group.entries.map(entry => {
          const heroId = replayEntryHero(entry);
          const heroIcon = heroId ? BUNDLED.icons.get(`hero:${heroId.replace(/^npc_dota_hero_/, "").toLowerCase()}`) : null;
          const matchResult = replayEntryResult(entry);
          const timestamp = replayEntryTimeMs(entry);
          const action = analyticsReplayAction(entry.status);
          const heroName = heroId ? displayHeroName(heroId) : ANALYTICS_MATCH_LIST_COPY.unknownHero;
          const why = reasons?.[entry.match_id];
          return <article className="analytics-match-row" key={entry.match_id} role="listitem" data-selected={entry.match_id === selectedId}>
            <button type="button" className="analytics-match-row-open" aria-label={`${ANALYTICS_MATCH_LIST_COPY.open} · ${thaiDate(entry, locale)} · ${heroName}`}
              onClick={() => actions.onOpen(entry)}>
              <time>{timestamp === null ? ANALYTICS_MATCH_LIST_COPY.unknownTime : formatReplayMatchTime(timestamp, locale)}</time>
              <span className="analytics-match-row-hero-icon" aria-hidden="true">{heroIcon ? <img src={heroIcon} alt="" /> : "?"}</span>
              <strong title={heroId ? undefined : why?.hero ?? undefined}>{heroName}</strong>
              <span className="analytics-match-row-result" data-result={matchResult ?? "unknown"} title={matchResult ? undefined : why?.result ?? undefined}>{matchResult ? ANALYTICS_MATCH_LIST_COPY.result[matchResult] : ANALYTICS_MATCH_LIST_COPY.result.unknown}</span>
              <span title={entry.duration_s === null ? why?.duration ?? undefined : undefined}>{entry.duration_s === null ? ANALYTICS_MATCH_LIST_COPY.unknownDuration : clock(entry.duration_s)}</span>
              <span className="analytics-match-row-status">{statusText(entry.status, locale)}</span>
            </button>
            <div className="analytics-match-row-actions">
              {action === "reparse" ? <button type="button" disabled={entry.source_exists !== true}
                title={entry.source_exists === true ? ANALYTICS_MATCH_LIST_COPY.reparseTitle(entry.bundle_schema ?? "ไม่ทราบ") : ANALYTICS_MATCH_LIST_COPY.sourceMissing}
                onClick={() => actions.onReparse(entry)}>
                {ANALYTICS_MATCH_LIST_COPY.reparse}</button>
                : action && <button type="button" onClick={() => actions.onParse(entry)}>
                  {action === "retry" ? ANALYTICS_MATCH_LIST_COPY.retry : ANALYTICS_MATCH_LIST_COPY.parse}</button>}
              <button type="button" onClick={() => actions.onPin(entry)}>{entry.pinned ? t(locale, "เลิกปักหมุด", "Unpin") : t(locale, "เก็บไว้", "Keep")}</button>
              <button type="button" onClick={() => actions.onRemove(entry)}>{ANALYTICS_MATCH_LIST_COPY.remove}</button>
            </div>
          </article>;
        })}
      </section>)}
    </div>
  </>;
}
