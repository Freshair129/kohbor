export const N_PERF_MIN: 3;
export interface PerfMetricDef { id: "netWorth" | "lastHits" | "kills" | "deaths" | "assists" | "heroDamage"; key: string; th: string; en: string }
export const PERF_METRICS: readonly PerfMetricDef[];
export type PerformanceState = "unknown_hero" | "unknown_patch" | "unknown_date" | "loading" | "not_enough" | "ready";
export interface PerformanceLibraryRow { match_id: string; own_hero?: string | null; patch?: string | null; match_date_utc?: string | null; status?: { state: string } | null }
export interface PerformanceCurrent { matchId: string; ownHeroId: string | null; patch: string | null; dateUtc: string | null; digest: unknown }
export interface PerformanceLeftOut { matchId: string; reason: string; reasonTh: string; reasonEn: string }
export interface PerformanceMetricRow {
  id: PerfMetricDef["id"]; th: string; en: string;
  current: { value: number | null; reason: string | null };
  mean: number | null; median: number | null; n: number; unknown: number; enough: boolean;
}
export interface PerformanceView {
  state: PerformanceState; required: number; counted: number; found: number;
  heroId?: string | null; patch?: string | null; source: "replay_file";
  leftOut: PerformanceLeftOut[]; patches: string[]; metrics: PerformanceMetricRow[];
  reason: string | null; reasonTh: string | null; reasonEn: string | null;
}
export function performanceCandidates(input: { current: PerformanceCurrent | null | undefined; library: readonly PerformanceLibraryRow[] | null | undefined }): PerformanceLibraryRow[];
export function buildPerformanceView(input: { current: PerformanceCurrent | null | undefined; library: readonly PerformanceLibraryRow[] | null | undefined; digests: Record<string, unknown> | null | undefined }): PerformanceView;
/** The own hero's end-of-match values by summary key (nw, lh, k, d, a, heroDamage), or null when the digest or the hero is missing. */
export function ownMetrics(digest: unknown, heroId: string | null | undefined): Record<string, { value: number | null; reason?: string | null }> | null;
