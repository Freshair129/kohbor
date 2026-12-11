import type { KnowledgeDigest } from "./knowledge/index";
export const UNKNOWN_MARK: string;
export const NOT_OPEN_TH: string;
export const NOT_OPEN_EN: string;
export const NOT_IN_REPLAY_TH: string;
export const NOT_IN_REPLAY_EN: string;
export type SectionId = "home" | "matches" | "profile" | "heroes" | "visual-lab";
export type ProfileViewId = "overview" | "matches" | "heroes" | "maps" | "trends" | "records" | "activity" | "breakdown";
export type MatchTabId = "overview" | "scoreboard" | "builds" | "lanes" | "log" | "graphs" | "maps" | "focus" | "performance" | "playback";
export type Perspective = "me" | "my_team" | "enemy" | "all";
export interface NavItem<Id extends string> { id: Id; th: string; en: string; built: boolean }
export const ANALYTICS_SECTIONS: readonly NavItem<SectionId>[];
export const PROFILE_VIEWS: readonly NavItem<ProfileViewId>[];
export const MATCH_TABS: readonly (NavItem<MatchTabId> & { digit: string })[];
export const DEFAULT_MATCH_TAB: MatchTabId;
export const PERSPECTIVES: readonly Perspective[];
export function tabById(id: string): (NavItem<MatchTabId> & { digit: string }) | null;
export function isTabOpen(id: string): boolean;
export function isTextTarget(target: unknown): boolean;
export type KeyAction = { type: "tab"; id: MatchTabId } | { type: "disabled-tab"; id: MatchTabId } | { type: "match"; direction: -1 | 1 } | null;
export function matchPageKeyAction(event: { key: string; altKey?: boolean; ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean; target?: unknown }): KeyAction;
export interface PhasePreset { id: "laning" | "mid" | "late"; th: string; en: string; range: { from: number; to: number | null } | null }
export function phasePresets(durationSeconds: number | null | undefined): PhasePreset[];
export function neighbourMatchId(rowIds: readonly string[], currentId: string | null, direction: -1 | 1): string | null;
export function heroesForPerspective(heroes: ReadonlyArray<{ id: string; side?: string }>, perspective: Perspective, ownHeroId: string | null): string[];
export interface LeadRow { minute: number; lead: number | null }
export function buildLeadSeries(digest: KnowledgeDigest | null): { state: "available" | "unknown"; reason: string | null; nw: LeadRow[]; xp: LeadRow[] };
export type LogEventKind = "kill" | "building" | "roshan" | "tormentor" | "rune";
export const LOG_EVENT_KINDS: readonly LogEventKind[];
export interface LogEvent { kind: LogEventKind; time: number; actor?: string | null; victim?: string | null; name?: string | null; team?: unknown; id?: string | null }
export function buildEventLog(digest: KnowledgeDigest | null): { events: LogEvent[]; withoutTime: number; deathsKnown: boolean; reason: string | null };
export function filterEventLog(events: readonly LogEvent[], filter?: { kinds?: readonly LogEventKind[] | null; heroIds?: readonly string[] | null }): LogEvent[];
export function buildKillsTable(digest: KnowledgeDigest | null): any;
export function buildScoreboardAt(digest: KnowledgeDigest | null, seconds: number | null): any;
export const GRAPH_DEFS: readonly { id: string; th: string; en: string; key: string; needsSchema?: string }[];
export function buildGraph(digest: KnowledgeDigest | null, graphId: string): any;
export function buildScopeChip(input: { matchCount: number; leftOut?: number; patch: string | null; heroFilter?: string | null }): { text: string; textEn: string; leftOut: number; leftOutText: string | null };
export const SOURCE_REPLAY_FILE: { id: string; th: string; en: string };
