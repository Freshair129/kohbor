import type { PerfMetricDef } from "./performanceModel.mjs";
import type { ProfileAggregateBase, ProfileDigests, ProfileLeftOut, ProfileScopeInput, ScopeChip, ProfileScopeInfo } from "./profileViewsModel.mjs";

export const RECENT_FORM_COUNT: number;
export const FAVOURITE_HERO_COUNT: number;
export const MOVING_AVERAGE_WINDOW: number;
export const DURATION_EDGES_S: readonly [number, number];
export const TRENDS_METRICS: readonly PerfMetricDef[];

export interface ResultTally { matches: number; wins: number; losses: number; unknownResult: number; knownResults: number; winRate: number | null }
export function tally(items: readonly { result: "win" | "loss" | null }[]): ResultTally;

interface ScopeInfoBase {
  chip: ScopeChip; scope: ProfileScopeInfo; patch: string | null; patches: string[]; patchesInside: string[]; unknownPatch: number; heroId: string | null;
}

// ---- UI-046
export interface OverviewHero extends ResultTally { heroId: string; newestMs: number | null; newestMatchId: string; matchIds: string[] }
export interface OverviewFormItem { matchId: string; dateMs: number; ownHero: string | null; result: "win" | "loss" | null }
export interface ProfileOverviewView extends ScopeInfoBase {
  state: "empty" | "ready";
  totals: ResultTally;
  favourites: { heroes: OverviewHero[]; heroesTotal: number; leftOutNoHero: number; reason: string | null };
  form: { items: OverviewFormItem[]; shown: number; wins: number; losses: number; knownResults: number; unknownResult: number; leftOutNoDate: number; reason: string | null; requested: number };
}
export function buildProfileOverview(input: ProfileScopeInput): ProfileOverviewView;

// ---- UI-047
export interface TrendPoint { matchId: string; dateMs: number; value: number; heroId: string | null; average: number | null }
export interface TrendSeries {
  id: PerfMetricDef["id"]; th: string; en: string; points: TrendPoint[]; drawn: number; unknown: number; leftOut: number;
  range: { from: number; to: number } | null; averageWindow: number; averageReason: string | null; averageReasonTh: string | null; averageReasonEn: string | null;
}
export interface ProfileTrendsView extends ProfileAggregateBase { series: Partial<Record<PerfMetricDef["id"], TrendSeries>> }
export function trendsDigestCandidates(input: ProfileScopeInput): string[];
export function buildProfileTrends(input: ProfileScopeInput & { digests: ProfileDigests | null | undefined }): ProfileTrendsView;

// ---- UI-048
export interface BreakdownCell extends ResultTally { key: string | number; th: string; en: string; matchIds: string[]; mode?: string | number }
export interface BreakdownUnknown extends ResultTally { key: "unknown"; th: string; en: string; matchIds: string[]; reason: string; reasonTh: string; reasonEn: string }
export interface BreakdownSplit {
  id: "side" | "mode" | "duration" | "weekday"; th: string; en: string; state: "ready" | "loading"; total: number; rows: BreakdownCell[]; unknown: BreakdownUnknown | null;
}
export interface BreakdownNotAvailable { id: "role" | "lane"; th: string; en: string; reason: string; reasonTh: string; reasonEn: string }
export interface ProfileBreakdownView extends ScopeInfoBase {
  state: "empty" | "ready"; total: number; splits: BreakdownSplit[]; notAvailable: BreakdownNotAvailable[]; progress: { read: number; total: number }; leftOut: ProfileLeftOut[];
}
export function breakdownDigestCandidates(input: ProfileScopeInput): string[];
export function buildProfileBreakdown(input: ProfileScopeInput & { digests: ProfileDigests | null | undefined; offsetMinutes?: number | ((ms: number) => number) }): ProfileBreakdownView;
