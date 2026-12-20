import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { ANALYTICS_MATCH_LIST_COPY, type Locale } from "../copy";
import { gameModeName } from "../replay/matchBundle";
import type { ReplayLibraryEntry } from "../replay/replayLibraryClient";
import { groupReplayMatches, type ReplayDateFilter, type ReplayResultFilter } from "../replay/replayLibraryModel";
import { StateNote } from "./AnalyticsFrame";
import { MatchLibraryList, displayHeroName, type MatchLibraryActions, type MatchRowReasons } from "./MatchLibraryList";
import { PROFILE_VIEWS, type ProfileViewId } from "./matchPageModel.mjs";
import { profileRows } from "./profileRows";
import { ProfileActivityView, ProfileHeroesView, ProfileRecordsView, ScopeLine } from "./ProfileViews";
import { ProfileBreakdownView, ProfileOverviewView, ProfileTrendsView } from "./ProfileSummaryViews";
import { breakdownDigestCandidates, buildProfileBreakdown, buildProfileOverview, buildProfileTrends, trendsDigestCandidates } from "./profileSummaryModel.mjs";
import { buildProfileActivity, buildProfileHeroes, buildProfileMatches, buildProfileRecords, profileDigestCandidates } from "./profileViewsModel.mjs";

const t = (locale: Locale, th: string, en: string) => (locale === "th" ? th : en);
/** How many digests are asked of the host at once. The cost of reading many is measured, not tuned (owner 2026-11-30). */
const READ_AT_ONCE = 4;

/** Digests of the library matches, read through the host on request and kept for the session of the page (one per match and bundle). */
function useDigestCache(load: (matchId: string) => Promise<unknown | null>, entries: readonly ReplayLibraryEntry[]) {
  const cache = useRef(new Map<string, unknown | null>());
  const inflight = useRef(new Set<string>());
  const queue = useRef<Array<{ id: string; key: string }>>([]);
  const running = useRef(0);
  const mounted = useRef(true);
  const loadRef = useRef(load);
  loadRef.current = load;
  const [version, setVersion] = useState(0);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
  const keys = useMemo(() => new Map(entries.map(entry => [entry.match_id, `${entry.match_id}|${entry.bundle_hash ?? ""}`])), [entries]);
  const pump = useCallback(() => {
    while (running.current < READ_AT_ONCE && queue.current.length > 0) {
      const job = queue.current.shift()!;
      running.current += 1;
      loadRef.current(job.id).then(digest => digest ?? null, () => null).then(digest => {
        cache.current.set(job.key, digest);
        inflight.current.delete(job.key);
        running.current -= 1;
        if (mounted.current) setVersion(value => value + 1);
        pump();
      });
    }
  }, []);
  const request = useCallback((ids: readonly string[]) => {
    for (const id of ids) {
      const key = keys.get(id) ?? id;
      if (cache.current.has(key) || inflight.current.has(key)) continue;
      inflight.current.add(key);
      queue.current.push({ id, key });
    }
    pump();
  }, [keys, pump]);
  const digests = useMemo(() => {
    const out: Record<string, unknown | null> = {};
    for (const [id, key] of keys) if (cache.current.has(key)) out[id] = cache.current.get(key) ?? null;
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [keys, version]);
  return { digests, request };
}

export interface ProfileSectionProps {
  locale: Locale;
  entries: readonly ReplayLibraryEntry[];
  /** Reads one match's digest from the host (the same local command the Performance tab uses). Nothing leaves this PC. */
  loadDigest: (matchId: string) => Promise<unknown | null>;
  /** The Maps view (UI-035). It stays mounted while another view is open so its selection is kept. */
  mapsPanel: ReactNode;
  actions: Omit<MatchLibraryActions, "onOpen"> & { onPick: () => void };
  /** Opens that match page; going back returns here with the scope unchanged. */
  onOpenMatch: (matchId: string, view: ProfileViewId) => void;
}

/** Profile section: the view bar and the Overview, Matches, Heroes, Maps, Trends, Records, Activity and Breakdown views (UI-035, UI-041 to UI-044, UI-046 to UI-048). */
export function ProfileSection({ locale, entries, loadDigest, mapsPanel, actions, onOpenMatch }: ProfileSectionProps) {
  const [view, setView] = useState<ProfileViewId>("maps");
  const [patch, setPatch] = useState<string | null>(null);
  const [heroId, setHeroId] = useState<string | null>(null);
  const [dateFilter, setDateFilter] = useState<ReplayDateFilter>("all");
  const [resultFilter, setResultFilter] = useState<ReplayResultFilter>("all");
  const [specificDay, setSpecificDay] = useState("");
  const [openHero, setOpenHero] = useState<string | null>(null);
  const [trendMetric, setTrendMetric] = useState("netWorth");
  const [now, setNow] = useState(() => Date.now());
  const rows = useMemo(() => profileRows(entries), [entries]);
  const rowsById = useMemo(() => new Map(rows.map(row => [row.matchId, row])), [rows]);
  const entryById = useMemo(() => new Map(entries.map(entry => [entry.match_id, entry])), [entries]);
  const patches = useMemo(() => [...new Set(rows.map(row => row.patch).filter((value): value is string => !!value))].sort(), [rows]);
  const heroes = useMemo(() => [...new Set(rows.map(row => row.ownHero).filter((value): value is string => !!value))].sort(), [rows]);
  // A scope the library no longer holds (a removed match) falls back to "all" instead of showing an empty view.
  const activePatch = patch !== null && patches.includes(patch) ? patch : null;
  const activeHero = heroId !== null && heroes.includes(heroId) ? heroId : null;
  const { digests, request } = useDigestCache(loadDigest, entries);
  // Overview and Matches read library rows only. Heroes, Records and Trends read the digests of one patch; Breakdown reads those of every ready match in the scope.
  const wanted = useMemo(() => {
    if (view === "heroes" || view === "records") return profileDigestCandidates({ rows, patch: activePatch, heroId: activeHero });
    if (view === "trends") return trendsDigestCandidates({ rows, patch: activePatch, heroId: activeHero });
    if (view === "breakdown") return breakdownDigestCandidates({ rows, patch: activePatch, heroId: activeHero });
    return [];
  }, [view, rows, activePatch, activeHero]);
  const wantedKey = wanted.join("|");
  useEffect(() => { if (wanted.length > 0) request(wanted); }, [wantedKey, request]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (view === "matches") setNow(Date.now()); }, [view]);
  const zone = useMemo(() => Intl.DateTimeFormat().resolvedOptions().timeZone || "—", []);

  const open = (matchId: string) => onOpenMatch(matchId, view);
  const move = (event: KeyboardEvent, index: number) => {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft" && event.key !== "Home" && event.key !== "End") return;
    event.preventDefault();
    const built = PROFILE_VIEWS.map((item, i) => (item.built ? i : -1)).filter(i => i >= 0);
    const at = built.indexOf(index);
    const next = event.key === "Home" ? built[0]! : event.key === "End" ? built[built.length - 1]! : built[(at + (event.key === "ArrowRight" ? 1 : -1) + built.length) % built.length]!;
    setView(PROFILE_VIEWS[next]!.id);
  };

  const scopeBar = <div className="a01-profile-scope" role="group" aria-label={t(locale, "ขอบเขตของมุมมอง", "View scope")}>
    <label>{t(locale, "แพตช์", "Patch")}
      <select value={activePatch ?? ""} onChange={event => setPatch(event.currentTarget.value || null)}>
        <option value="">{t(locale, "ทุกแพตช์", "All patches")}</option>
        {patches.map(item => <option key={item} value={item}>{item}</option>)}
      </select></label>
    <label>{t(locale, "ฮีโร่", "Hero")}
      <select value={activeHero ?? ""} onChange={event => setHeroId(event.currentTarget.value || null)}>
        <option value="">{t(locale, "ฮีโร่ของฉันทุกตัว", "All my heroes")}</option>
        {heroes.map(item => <option key={item} value={item}>{displayHeroName(item)}</option>)}
      </select></label>
  </div>;

  let body: ReactNode = null;
  if (view === "overview") {
    const model = buildProfileOverview({ rows, patch: activePatch, heroId: activeHero });
    body = <><ScopeLine locale={locale} chip={model.chip} /><ProfileOverviewView locale={locale} model={model} onChooseHero={setHeroId} onOpenMatch={open} onOpenMaps={() => setView("maps")} /></>;
  } else if (view === "trends") {
    const model = buildProfileTrends({ rows, digests, patch: activePatch, heroId: activeHero });
    body = <><ScopeLine locale={locale} chip={model.chip} /><ProfileTrendsView locale={locale} model={model} metric={trendMetric} onMetric={setTrendMetric} onOpenMatch={open} /></>;
  } else if (view === "breakdown") {
    const model = buildProfileBreakdown({ rows, digests, patch: activePatch, heroId: activeHero });
    body = <><ScopeLine locale={locale} chip={model.chip} /><ProfileBreakdownView locale={locale} model={model} rowsById={rowsById} zone={zone} modeName={mode => (typeof mode === "number" ? gameModeName(mode) : mode)} onOpenMatch={open} /></>;
  } else if (view === "matches") {
    const model = buildProfileMatches({ rows, patch: activePatch, heroId: activeHero });
    const scoped = model.matchIds.flatMap(id => { const entry = entryById.get(id); return entry ? [entry] : []; });
    const groups = groupReplayMatches(scoped, { dateFilter, resultFilter, specificDay, now, unknownDay: ANALYTICS_MATCH_LIST_COPY.unknownDay });
    const reasons: MatchRowReasons = Object.fromEntries(model.rows.map(item => [item.matchId, { hero: item.heroReason, result: item.resultReason, duration: item.durationReason }]));
    body = <>
      <ScopeLine locale={locale} chip={model.chip} />
      {model.state === "empty"
        ? <StateNote reason={t(locale, "ยังไม่มีแมตช์ในขอบเขตนี้", "No match in this scope yet")} actionLabel={ANALYTICS_MATCH_LIST_COPY.addDem} onAction={actions.onPick} />
        : <MatchLibraryList locale={locale} groups={groups} count={groups.reduce((sum, group) => sum + group.entries.length, 0)} selectedId={null} reasons={reasons}
          actions={{ ...actions, onOpen: entry => open(entry.match_id) }}
          filters={{ dateFilter, resultFilter, specificDay, onDateFilter: setDateFilter, onResultFilter: setResultFilter, onSpecificDay: setSpecificDay }} />}
    </>;
  } else if (view === "heroes") {
    const model = buildProfileHeroes({ rows, digests, patch: activePatch, heroId: activeHero });
    body = <><ScopeLine locale={locale} chip={model.chip} /><ProfileHeroesView locale={locale} model={model} rowsById={rowsById} openHero={openHero} onOpenHero={setOpenHero} onOpenMatch={open} /></>;
  } else if (view === "records") {
    const model = buildProfileRecords({ rows, digests, patch: activePatch, heroId: activeHero });
    body = <><ScopeLine locale={locale} chip={model.chip} /><ProfileRecordsView locale={locale} model={model} onOpenMatch={open} /></>;
  } else if (view === "activity") {
    const model = buildProfileActivity({ rows, patch: activePatch, heroId: activeHero });
    body = <><ScopeLine locale={locale} chip={model.chip} /><ProfileActivityView locale={locale} model={model} rowsById={rowsById} zone={zone} onOpenMatch={open} /></>;
  }

  return <>
    <div className="a01-profile-views" role="tablist" aria-label={t(locale, "มุมมองโปรไฟล์", "Profile views")}>
      {PROFILE_VIEWS.map((item, index) => <button key={item.id} type="button" role="tab" aria-selected={item.id === view} aria-disabled={!item.built} data-not-open={!item.built}
        tabIndex={item.id === view ? 0 : -1}
        title={item.built ? undefined : t(locale, "ยังไม่เปิด / not open yet", "not open yet / ยังไม่เปิด")}
        aria-label={item.built ? t(locale, item.th, item.en) : `${t(locale, item.th, item.en)} — ${t(locale, "ยังไม่เปิด / not open yet", "not open yet / ยังไม่เปิด")}`}
        onKeyDown={event => move(event, index)} onClick={() => { if (item.built) setView(item.id); }}>{t(locale, item.th, item.en)}</button>)}
    </div>
    <div className="a01-profile-maps" hidden={view !== "maps"}>{mapsPanel}</div>
    {view !== "maps" && <div className="a01-profile-body" role="tabpanel" data-view={view}>
      {scopeBar}
      {body}
    </div>}
  </>;
}
