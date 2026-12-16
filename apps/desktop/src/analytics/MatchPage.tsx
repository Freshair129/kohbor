import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { Locale } from "../copy";
import type { MatchBundle } from "../replay/matchBundle";
import { MatchHeaderBand, MatchScrubber, MatchTabBar, PerspectiveBar, StateNote, type HeaderHero, type ScrubberTick } from "./AnalyticsFrame";
import { BuildsTab, LanesTab } from "./BuildsLanesTabs";
import { FocusTab } from "./FocusTab";
import { GraphsTab, LogTab, MapsTab, OverviewTab, ScoreboardTab, type TabContext } from "./MatchTabs";
import { PerformanceTab, type PerformanceSource } from "./PerformanceTab";
import type { KnowledgeDigest } from "./knowledge";
import { buildEventLog, heroesForPerspective, type MatchTabId, type Perspective } from "./matchPageModel.mjs";
import { buildMatchSummaryViewModel } from "./knowledge/matchSummaryModel.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);

/**
 * UI-029 match page: header band, tab bar, one perspective and one hero selection shared by every tab, and one scrubber.
 * Playback is the existing replay workspace and is passed in as `playback`; it owns its own timeline.
 */
export function MatchPage({ locale, bundle, digest, loading, tab, onTab, ownHeroId, time, onSeek, onOpenInPlayback, calibration, dateText, playback, parseNote, performance = null, jungleHashLinked = false }: {
  locale: Locale;
  bundle: MatchBundle;
  digest: KnowledgeDigest | null;
  loading: boolean;
  tab: MatchTabId;
  onTab: (tab: MatchTabId) => void;
  ownHeroId: string | null;
  time: number;
  onSeek: (seconds: number) => void;
  onOpenInPlayback: (seconds: number) => void;
  calibration: TabContext["calibration"];
  dateText: string | null;
  playback: ReactNode;
  parseNote?: ReactNode;
  /** UI-037: the local library and a digest reader for the Performance tab. Absent = the tab has no earlier matches to read. */
  performance?: PerformanceSource | null;
  /** UI-040: the own-hero jungle section of the Focus tab needs to know the replay is linked to the user's own match. */
  jungleHashLinked?: boolean;
}) {
  const roster = useMemo<HeaderHero[]>(() => (digest?.heroes ?? []).filter(hero => typeof hero?.id === "string").map(hero => ({ id: hero.id, hero: hero.hero, side: hero.side, slot: hero.slot })), [digest]);
  const ownKnown = !!ownHeroId && roster.some(hero => hero.id === ownHeroId);
  const [perspective, setPerspective] = useState<Perspective>(ownKnown ? "me" : "all");
  const [selected, setSelected] = useState<string[]>(() => heroesForPerspective(roster, ownKnown ? "me" : "all", ownHeroId));
  const [range, setRange] = useState<[number, number] | null>(null);

  // The own hero or the roster arrives after the first paint: re-derive the selection once, not on every render.
  const rosterKey = roster.map(hero => hero.id).join("|");
  useEffect(() => {
    const next: Perspective = ownKnown ? "me" : "all";
    setPerspective(next);
    setSelected(heroesForPerspective(roster, next, ownHeroId));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rosterKey, ownHeroId]);

  const choosePerspective = (value: Perspective) => { setPerspective(value); setSelected(heroesForPerspective(roster, value, ownHeroId)); };
  const toggleHero = (id: string) => setSelected(current => (current.includes(id) ? current.filter(item => item !== id) : [...current, id]));
  const selectOne = (id: string) => setSelected([id]);

  const summary = useMemo(() => buildMatchSummaryViewModel(digest), [digest]);
  const ticks = useMemo<ScrubberTick[]>(() => buildEventLog(digest).events.map(event => ({ time: event.time, kind: event.kind, label: event.kind === "kill" ? "kill" : (event.name ?? event.kind) })), [digest]);
  const start = typeof bundle.match.t0 === "number" ? bundle.match.t0 : 0;
  const end = typeof bundle.match.t1 === "number" && bundle.match.t1 > start ? bundle.match.t1 : null;
  const metric = (value: { value: number | null }) => value.value;

  const ctx: TabContext = {
    locale, bundle, digest, loading, time, onSeek, onOpenInPlayback, range, ownHeroId, selectedHeroIds: selected, onSelectHero: selectOne, calibration,
  };
  return <div className="a01-matchpage" data-tab={tab}>
    <MatchHeaderBand locale={locale} heroes={roster} ownHeroId={ownHeroId}
      facts={{ winner: summary.header.winner, kills: { radiant: metric(summary.header.kills.radiant), dire: metric(summary.header.kills.dire) }, durationSeconds: summary.header.durationSeconds ?? bundle.durationS, patch: summary.header.patch ?? bundle.patch, dateText }} />
    <MatchTabBar locale={locale} tab={tab} onTab={onTab} />
    {parseNote}
    {roster.length > 0 && <PerspectiveBar locale={locale} perspective={perspective} onPerspective={choosePerspective} heroes={roster} selected={selected} onToggle={toggleHero} ownKnown={ownKnown} />}
    {!ownKnown && roster.length > 0 && <p className="a01-caption" role="note">{t(locale, "ยังไม่ทราบฮีโร่ของฉันในแมตช์นี้ — เลือกที่แถบด้านบน มุมมอง ฉัน/ทีมฉัน/ศัตรู จะใช้ได้หลังตั้งค่า", "Own hero not known for this match — set it in the top bar; Me / My team / Enemy open once it is set")}</p>}
    <div id="a01-tabpanel" role="tabpanel" aria-labelledby={`a01-tab-${tab}`} className="a01-panel" tabIndex={-1}>
      {tab === "playback" ? playback
        : tab === "overview" ? <OverviewTab ctx={ctx} />
          : tab === "scoreboard" ? <ScoreboardTab ctx={ctx} />
            : tab === "log" ? <LogTab ctx={ctx} />
              : tab === "graphs" ? <GraphsTab ctx={ctx} />
                : tab === "maps" ? <MapsTab ctx={ctx} />
                  : tab === "builds" ? <BuildsTab ctx={ctx} />
                    : tab === "lanes" ? <LanesTab ctx={ctx} />
                      : tab === "focus" ? <FocusTab ctx={ctx} jungleHashLinked={jungleHashLinked} />
                      : tab === "performance" ? <PerformanceTab ctx={ctx} source={performance} patch={summary.header.patch ?? bundle.patch ?? null} />
                      : <StateNote reason={t(locale, "ยังไม่เปิด / not open yet", "not open yet / ยังไม่เปิด")} />}
    </div>
    {tab !== "playback" && (end !== null
      ? <MatchScrubber locale={locale} start={start} end={end} time={time} onSeek={onSeek} range={range} onRange={setRange} ticks={ticks} />
      : <StateNote reason={t(locale, "ไม่ทราบช่วงเวลาของแมตช์ จึงไม่แสดงแถบเวลา", "Match time span unknown, so no scrubber")} />)}
  </div>;
}
