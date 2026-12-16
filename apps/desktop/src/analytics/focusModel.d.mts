import type { KnowledgeDigest } from "./knowledge/index";
import type { Metric, Side, TableData, TimelineEvent } from "./buildsLanesModel.mjs";

type Bundle = any;

export const UNKNOWN_MARK: string;
export const NEEDS_PICK: { th: string; en: string };
export const OLD_DIGEST_REASON: string;
export const SERIES_MISSING_REASON: string;
export const NO_DIGEST_REASON: string;
export const DEATHS_MISSING_REASON: string;
export const GOLD_LOST_REASON: string;
export const HITS_MISSING_REASON: string;

export type FocusPhaseId = "start" | "laning" | "mid" | "late";
export interface FocusPhaseDef { id: FocusPhaseId; th: string; en: string; from: number | null; to: number | null }
export const FOCUS_PHASES: readonly FocusPhaseDef[];
export type RecapMetricId = "level" | "netWorth" | "lastHits" | "denies" | "kills" | "deaths";
export const RECAP_METRICS: ReadonlyArray<{ id: RecapMetricId; key: string; th: string; en: string }>;

export interface FocusHeroInfo { id: string; hero: string; side: Side | null }
export function focusRoster(match: Bundle, digest: KnowledgeDigest | null): FocusHeroInfo[];
export type FocusHero =
  | { state: "ok"; heroId: string; how: "selected" | "own"; own: boolean }
  | { state: "needs_pick"; heroId: null; how: null; own: false; reason: { th: string; en: string } };
export function resolveFocusHero(input: { selectedHeroIds: readonly string[]; ownHeroId: string | null; roster: readonly FocusHeroInfo[] }): FocusHero;

export interface FocusPhase {
  id: FocusPhaseId; th: string; en: string; from: number | null; to: number | null;
  readMinute: number; readAtSeconds: number; partial: boolean;
  metrics: Record<RecapMetricId, Metric>;
  items: { known: boolean; reason: string | null; rows: TimelineEvent[] };
}
export interface FocusRecap { state: "available" | "unknown"; reason: string | null; phases: FocusPhase[] }
export function buildFocusRecap(input: { match: Bundle; digest: KnowledgeDigest | null; heroId: string; durationSeconds: number | null }): FocusRecap;
export function recapTable(model: FocusRecap, locale?: string): TableData;

export interface FocusHit { time: number; source: string | null; inflictor: string | null; type: unknown; amount: number }
export interface FocusHeal { time: number; source: string | null; inflictor: string | null; amount: number }
export interface FocusDeath {
  index: number; time: number;
  killer: { id: string | null; name: string | null; isHero: boolean };
  goldLost: Metric; hits: FocusHit[]; heals: FocusHeal[]; skippedRows: number; damageTotal: Metric;
}
export interface FocusDeaths { state: "available" | "none" | "unknown"; reason: string | null; deaths: FocusDeath[] }
export function buildFocusDeaths(input: { match: Bundle; digest: KnowledgeDigest | null; heroId: string }): FocusDeaths;
export function deathsTable(model: FocusDeaths, locale?: string): TableData;
