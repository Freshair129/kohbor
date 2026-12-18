import type { PerfMetricDef } from "./performanceModel.mjs";

/** A library entry reduced to what the Profile views read (built by profileRows.ts). Unknown = null, never a default. */
export interface ProfileRow {
  matchId: string;
  dateMs: number | null;
  ownHero: string | null;
  result: "win" | "loss" | null;
  durationS: number | null;
  patch: string | null;
  state: string;
}
export interface ScopeChip { text: string; textEn: string; leftOut: number; leftOutText: string | null }
export interface ProfileScopeInfo { filteredOut: number; total: number }
export interface ProfileLeftOut { matchId: string; reason: string; reasonTh: string; reasonEn: string }
export interface ProfileScopeInput { rows: readonly ProfileRow[] | null | undefined; patch?: string | null; heroId?: string | null }
export type ProfileDigests = Record<string, unknown | null>;

export interface HeroesMetricDef extends PerfMetricDef { }
export interface RecordMetricDef extends PerfMetricDef { direction: "higher" | "lower" }
export const HEROES_METRICS: readonly HeroesMetricDef[];
export const RECORD_METRICS: readonly RecordMetricDef[];

export interface ProfileMatchFacts {
  matchId: string; dateMs: number | null; dateReason: string | null; ownHero: string | null; heroReason: string | null;
  result: "win" | "loss" | null; resultReason: string | null; durationS: number | null; durationReason: string | null; patch: string | null; state: string;
}
export interface ProfileMatchesView {
  state: "empty" | "ready"; count: number; matchIds: string[]; rows: ProfileMatchFacts[];
  patch: string | null; patches: string[]; scope: ProfileScopeInfo; chip: ScopeChip;
}
export function buildProfileMatches(input: ProfileScopeInput): ProfileMatchesView;

export type ProfileAggregateState = "ready" | "loading" | "no_digest" | "mixed_patch" | "unknown_patch";
export interface ProfileAggregateBase {
  state: ProfileAggregateState; patch: string | null; patches: string[]; scope: ProfileScopeInfo; chip: ScopeChip;
  leftOut: ProfileLeftOut[]; progress: { read: number; total: number }; counted: number;
  reason: string | null; reasonTh: string | null; reasonEn: string | null;
}
export interface HeroMetricStat { mean: number | null; n: number; unknown: number }
export interface ProfileHeroRow {
  heroId: string; matches: number; wins: number; losses: number; unknownResult: number; knownResults: number; winRate: number | null;
  metrics: Record<"netWorth" | "lastHits" | "kills" | "deaths" | "assists", HeroMetricStat>; matchIds: string[];
}
export interface ProfileHeroesView extends ProfileAggregateBase { heroes: ProfileHeroRow[] }
export function buildProfileHeroes(input: ProfileScopeInput & { digests: ProfileDigests | null | undefined }): ProfileHeroesView;

export interface RecordEntry { value: number; matchId: string; heroId: string | null; dateMs: number | null; tied: number }
export interface ProfileRecordRow {
  id: RecordMetricDef["id"]; th: string; en: string; direction: "higher" | "lower"; compared: number; unknown: number;
  best: RecordEntry | null; worst: RecordEntry | null;
}
export interface ProfileRecordsView extends ProfileAggregateBase { records: ProfileRecordRow[] }
export function buildProfileRecords(input: ProfileScopeInput & { digests: ProfileDigests | null | undefined }): ProfileRecordsView;

export function profileDigestCandidates(input: ProfileScopeInput): string[];

export interface ActivityCell { day: string; count: number; level: 0 | 1 | 2 | 3 | 4; matchIds: string[] }
export interface ProfileActivityView {
  state: "empty" | "ready"; chip: ScopeChip; scope: ProfileScopeInfo; patch: string | null; patches: string[];
  total: number; daysPlayed: number; leftOutNoDate: number; outsideRange: number; maxCount: number;
  range: { from: string; to: string } | null; cells: ActivityCell[]; weeks: (ActivityCell | null)[][];
  matchesByDay: Map<string, string[]>; day: (key: string) => ActivityCell | null;
}
export function buildProfileActivity(input: ProfileScopeInput & { offsetMinutes?: number | ((ms: number) => number) }): ProfileActivityView;
export function activityDayMatches(model: ProfileActivityView | null | undefined, day: string): string[];
