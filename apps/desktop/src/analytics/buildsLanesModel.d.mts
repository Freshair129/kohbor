import type { KnowledgeDigest } from "./knowledge/index";

export const UNKNOWN_MARK: string;
export const NOT_IN_REPLAY: string;
export const LANE_WINDOW_SECONDS: number;
export const LANE_IDS: readonly LaneId[];
export const LANE_TEXT: Readonly<Record<LaneId, { th: string; en: string }>>;
export const BUILDS_VIEWS: readonly BuildsView[];
export const LANES_VIEWS: readonly LanesView[];
export const ABILITY_ORDER_NOTE: { th: string; en: string };
export const ASSISTS_REASON: string;

export type LaneId = "top" | "mid" | "bot";
export type BuildsView = "summary" | "timeline" | "abilities";
export type LanesView = "summary" | "positions";
export type Side = "radiant" | "dire";
export interface Metric { value: number | null; reason: string | null }
export interface TableData { columns: string[]; rows: Array<Array<string | number>> }
type Bundle = any;

export function gameClock(seconds: number | null | undefined): string;
export function sideOfTeam(team: unknown): Side | null;
export function displayName(match: Bundle, id: string): string;
export function itemIconName(id: string): string;
export function bundleRoster(match: Bundle, digest: KnowledgeDigest | null, heroIds?: readonly string[] | null): Array<{ id: string; side: Side | null; slot: number; hero: string; raw: any }>;

export interface HeldItem { slot: number; group: "main" | "backpack" | "tp" | "neutral" | "other"; id: string; name: string; icon: string; charges: number | null; boughtAt: number | null; boughtReason: string | null }
export interface NeutralItem extends HeldItem { foundAt: number | null; enchant: string | null; tier: number | null; foundReason: string | null }
export interface HeroItems { heroId: string; hero: string; side: Side | null; known: boolean; reason: string | null; snapshotTime?: number; main: HeldItem[]; backpack: HeldItem[]; tp: HeldItem | null; neutral: NeutralItem | null }
export interface ItemSummary { state: "available" | "missing" | "unknown"; reason: string | null; time: number | null; heroes: HeroItems[] }
export function buildItemSummary(match: Bundle, digest: KnowledgeDigest | null, time: number | null, heroIds?: readonly string[] | null): ItemSummary;
export function itemSummaryTable(model: ItemSummary): TableData;

export interface TimelineEvent { time: number; id: string; name: string; icon: string; kind: "buy" | "recipe" | "neutral"; enchant: string | null; tier: number | null }
export interface TimelineBand { id: string; from: number | null; to: number; label: string; th: string | null; en: string | null }
export interface TimelineHero { heroId: string; hero: string; side: Side | null; known: boolean; reason: string | null; events: TimelineEvent[]; cells: Record<string, TimelineEvent[]> }
export interface PurchaseTimeline { state: "available" | "missing" | "unknown"; reason: string | null; bandSeconds: number; bands: TimelineBand[]; heroes: TimelineHero[]; sample: number }
export function buildPurchaseTimeline(match: Bundle, digest: KnowledgeDigest | null, heroIds: readonly string[] | null, durationSeconds: number | null | undefined): PurchaseTimeline;
export function purchaseTimelineTable(model: PurchaseTimeline): TableData;

export interface AbilityRow { id: string; name: string; level: Metric }
export interface HeroAbilities { heroId: string; hero: string; side: Side | null; known: boolean; reason: string | null; abilities: AbilityRow[] }
export interface AbilitySummary { orderRecorded: false; note: { th: string; en: string }; state: "available" | "missing" | "unknown"; reason: string | null; time: number | null; heroes: HeroAbilities[] }
export function buildAbilitySummary(match: Bundle, digest: KnowledgeDigest | null, time: number | null, heroIds?: readonly string[] | null): AbilitySummary;
export function abilityTable(model: AbilitySummary): TableData;

export function laneMembers(digest: KnowledgeDigest | null): { members: Record<LaneId, Record<Side, string[]>>; unassigned: Array<{ heroId: string; hero: string; side: Side; reason: string }> };
export function laneRange(durationSeconds: number | null | undefined): [number, number];
export interface TowerStatus { state: "hp" | "destroyed" | "unknown"; name: string; pct: number | null; destroyedAt: number | null; reason: string | null }
export function towerStatus(world: any, digest: KnowledgeDigest | null, side: Side, lane: LaneId, time?: number): TowerStatus;
export interface LaneMinute { nw: Metric; lh: Metric; dn: Metric; k: Metric; d: Metric; a: Metric }
export interface LaneHeroRow { heroId: string; hero: string; side: Side; m5: LaneMinute; m10: LaneMinute }
export interface LaneSide { rows: LaneHeroRow[]; totals: { nw5: Metric; nw10: Metric; lh10: Metric; dn10: Metric }; tower: TowerStatus; reason: string | null }
export interface LaneCard {
  lane: LaneId;
  outcome: { value: string | null; label: string; experimental: true; reason: string | null };
  lead: { value: number | null; side: Side | null; reason: string | null };
  radiant: LaneSide;
  dire: LaneSide;
}
export interface LaneSummary { state: "available" | "unknown"; reason: string | null; lanes: LaneCard[]; unassigned: Array<{ heroId: string; hero: string; side: Side; reason: string }>; ownSide: Side | null }
export function buildLaneSummary(match: Bundle, world: any, digest: KnowledgeDigest | null, ownSide?: Side | null): LaneSummary;
export function laneSummaryTable(model: LaneSummary, onlyLane?: LaneId | null): TableData;
export function lanePositionHeroes(digest: KnowledgeDigest | null, lane: LaneId, side: Side): string[];
export function defaultLane(digest: KnowledgeDigest | null, ownHeroId: string | null): LaneId;
