import type { MapCalibration } from "../../replay/replayPack.mjs";

export type MatchSummarySide = "radiant" | "dire";
export interface MatchSummaryMetric { value: number | null; reason: string | null }
export interface MatchSummaryMetrics {
  k: MatchSummaryMetric;
  d: MatchSummaryMetric;
  a: MatchSummaryMetric;
  nw: MatchSummaryMetric;
  lh: MatchSummaryMetric;
  dn: MatchSummaryMetric;
  gpm: MatchSummaryMetric;
  xpm: MatchSummaryMetric;
  heroDamage: MatchSummaryMetric;
}
export interface MatchSummaryHeroCard {
  heroId: string | null;
  heroIconName: string | null;
  hero: string | null;
  side: MatchSummarySide | null;
  slot: number | null;
  lane: string | null;
  laneReason: string | null;
  laneResult: string | null;
  laneResultReason: string | null;
  kda: { k: MatchSummaryMetric; d: MatchSummaryMetric; a: MatchSummaryMetric };
  economyLabel: "มูลค่าสุทธิ" | "ทองที่หาได้";
  economy: MatchSummaryMetric;
}
export interface MatchSummaryItem {
  id: string;
  iconName: string | null;
  purchaseTimeSeconds: number | null;
  purchaseMinute: number | null;
}
export interface MatchSummarySupport {
  known: boolean;
  reason: string | null;
  counts: Record<"observer" | "sentry" | "dust" | "smoke", MatchSummaryMetric>;
}
export interface MatchSummaryScoreboardRow {
  heroId: string | null;
  heroIconName: string | null;
  hero: string | null;
  slot: number | null;
  metrics: MatchSummaryMetrics;
  deathLoss: MatchSummaryMetric;
  support: MatchSummarySupport;
  items: MatchSummaryItem[];
  itemsKnown: boolean;
  itemsReason: string | null;
}
export interface MatchSummaryTeamScoreboard {
  rows: MatchSummaryScoreboardRow[];
  totals: { metrics: MatchSummaryMetrics; deathLoss: MatchSummaryMetric; playerCount: number };
}
export interface MatchSummaryDraftEntry {
  order: number;
  side: MatchSummarySide | "unknown";
  kind: "Pick" | "Ban" | "— ไม่ทราบ";
  heroId: string | null;
  heroIconName: string | null;
  hero: string;
}
export interface MatchSummaryViewModel {
  header: {
    winner: MatchSummarySide | null;
    winnerText: string;
    winnerSource: string | null;
    warning: string | null;
    kills: { radiant: MatchSummaryMetric; dire: MatchSummaryMetric };
    durationSeconds: number | null;
    gameMode: number | string | null;
    gameModeReason: string | null;
    patch: string | null;
    patchReason: string | null;
  };
  cards: Record<MatchSummarySide, MatchSummaryHeroCard[]>;
  scoreboard: Record<MatchSummarySide, MatchSummaryTeamScoreboard>;
  draft: {
    state: "unknown" | "empty" | "available";
    reason: string | null;
    groups: Record<MatchSummarySide | "unknown", MatchSummaryDraftEntry[]>;
  };
}

export interface MatchSummaryHeroSeriesPoint { minute: number; nw: MatchSummaryMetric; lvl: MatchSummaryMetric; xp: MatchSummaryMetric; lh: MatchSummaryMetric; dn: MatchSummaryMetric; k: MatchSummaryMetric; d: MatchSummaryMetric }
export interface MatchSummaryHeroSeries {
  heroId: string;
  heroIconName: string | null;
  hero: string | null;
  side: MatchSummarySide;
  slot: number | null;
  known: boolean;
  reason: string | null;
  points: MatchSummaryHeroSeriesPoint[];
  knownCount: { nw: number; lvl: number; xp: number; lh: number; dn: number; k: number; d: number };
}
export interface MatchSummaryHeroSeriesViewModel {
  heroes: MatchSummaryHeroSeries[];
  state: "unknown" | "available";
  reason: string | null;
}
export interface MatchSummaryKillMatrixColumn { heroId: string; heroIconName: string | null; hero: string | null; side: MatchSummarySide }
export interface MatchSummaryKillMatrixRow { key: string; label: string; heroId: string | null; cells: Record<string, number>; total: number }
export interface MatchSummaryKillMatrixViewModel {
  state: "unknown" | "available";
  reason: string | null;
  columns: MatchSummaryKillMatrixColumn[];
  rows: MatchSummaryKillMatrixRow[];
  other: MatchSummaryKillMatrixRow;
  unknown: MatchSummaryKillMatrixRow;
  skippedDeaths: number;
  victimTotals: Record<string, number>;
}

export function buildHeroSeriesViewModel(digest: unknown): MatchSummaryHeroSeriesViewModel;
export function buildKillMatrixViewModel(digest: unknown): MatchSummaryKillMatrixViewModel;
export function buildMatchSummaryViewModel(digest: unknown): MatchSummaryViewModel;
export function buildingMapPoint(
  position: unknown,
  calibration: MapCalibration | null | undefined,
): { x: number; y: number } | null;
