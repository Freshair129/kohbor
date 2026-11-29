import type { JungleCamp, JungleData, CampGold, ZoneGoldTotal, LaneWaveComposition, LaneWaveGold, JungleUnitValue, GameDataRules, GameDataUnit, JungleGroup, MergedUnit, NeutralStats } from "./gameDataModel.mjs";

export interface CreepCardRow {
  key: "hp" | "mana" | "armor" | "magic_resist" | "damage" | "attack_rate" | "attack_range" | "move_speed" | "vision_day" | "vision_night" | "bounty_gold" | "bounty_xp" | "attack_speed_bonus";
  value: number | [number | null, number | null] | null;
  reason: string | null;
  status: "known" | "needs_check" | "derived" | "assumed" | "unknown" | "fallback" | null;
  check: { reason: string | null; source: string | null; alt: Array<{ value: unknown; source: string | null; note: string | null }> } | null;
  grown: boolean;
}
export function gameDataUnitIds(rules: GameDataRules): string[];
export function creepCardRows(unit: GameDataUnit | MergedUnit | null, timeSeconds: number, rules: GameDataRules, available?: boolean, growth?: "neutral" | "none"): CreepCardRow[];
export function campTooltipRows(groups: JungleGroup[], units: Record<string, unknown>, timeSeconds: number, chance?: { first?: number | null; later?: number | null } | null): Array<{ name: string; units: Array<{ id: string; count: number }>; chance: number | null; laterChance: number | null; gold: { min: number; max: number } | null; needsCheck: { game_file_total: { min: number; max: number }; liquipedia_total: { min: number; max: number } } | null; note: string | null; index: number }>;
export function filterCreepUnits<T extends { id: string; name_th?: string | null; name_en?: string | null }>(units: T[], query: string): T[];
export function creepPanelGroups(rules: GameDataRules): Array<{ size: string; units: Array<string | { id: string; summons: string[] }>; reason?: string }>;
export function campIdsForUnit(unitId: string, rules: GameDataRules): number[];
export function laneViewRows(type: string, rules: GameDataRules, units: Record<string, GameDataUnit | MergedUnit>, gameAvailable?: boolean): Array<{ side: "radiant" | "dire" | "both"; id: string; unit: GameDataUnit | MergedUnit | null; available: boolean; signature: string | null; sideIds?: string[] }>;
export function laneUnitAtTime(type: string, unit: GameDataUnit | MergedUnit | null, timeSeconds: number, rules: GameDataRules): GameDataUnit | MergedUnit | null;
export function laneWaveGoldForView(wave: LaneWaveComposition, timeSeconds: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): LaneWaveGold;
export function laneGoldPerMinuteForView(minute: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): LaneWaveGold;
export function laneConflictRows(rules: GameDataRules, type: string): Array<{ field: string; kind: string; label: string | null; gameValue: unknown; conflictingValue: unknown; gameSource: string; conflictingSource: string }>;
export type SourceLabelId = "game_file_npc_units_6997" | "installed_game_file_npc_units_6997" | "valve_patch_notes_741" | "valve_patch_notes_733" | "liquipedia_lane_creeps_stale" | "lane_rules_super_mega_siege" | "game_file_unit_bounty_total" | "liquipedia_group_total" | "unknown_source";
export function sourceLabelId(rawSource: unknown): SourceLabelId;
export function laneRulesForSide(rules: GameDataRules, side: "radiant" | "dire"): GameDataRules;
export interface LaneBreakdownRow {
  type: "melee" | "ranged" | "flagbearer" | "siege";
  unitType: string;
  unitId: string | null;
  count: number;
  goldEach: [number | null, number | null];
  xpEach: number | null;
  gold: [number | null, number | null];
  xp: number | null;
  needsCheck: string[];
}
export interface LaneWaveBreakdown {
  waveNumber: number;
  spawnSeconds: number | null;
  composition: LaneWaveComposition | null;
  rows: LaneBreakdownRow[];
  bonus: { count: number; flat: number | null; bountyPct: number | null; gold: [number | null, number | null] } | null;
  total: LaneWaveGold;
  upgrades: number | null;
}
export function laneWaveBreakdown(waveNumber: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): LaneWaveBreakdown;
export interface LaneWaveCard<A = unknown> {
  number: number;
  spawnSeconds: number | null;
  composition: LaneWaveComposition | null;
  gold: { min: number | null; max: number | null; mean: number | null };
  xp: number | null;
  hasFlagbearer: boolean;
  siegeCount: number | null;
  needsCheck: boolean;
  arrival: A | null;
}
export function laneWaveCards<A = unknown>(firstWave: number, count: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules, options?: { arrival?: (waveNumber: number) => A }): Array<LaneWaveCard<A>>;
export function creepDisplayName(unit: { name_th?: string | null; name_en?: string | null } | null | undefined, id: string, locale: "th" | "en"): { text: string; source: "game" | "unit_id" };
export function campChanceSummary(groupCount: number): { first: number | null; later: number | null; groups: number };
export function campOverviewByZone(camps: JungleCamp[], data: JungleData, timeSeconds: number): Array<{ zone: string; side: "radiant" | "dire"; total: ZoneGoldTotal | undefined; camps: Array<{ camp: JungleCamp; gold: CampGold }> }>;
export function routeLegs(campIds: number[], camps: JungleCamp[]): Array<{ from: number; to: number; distance: number }>;
export function nearestCampInDirection(campId: number, direction: "up" | "down" | "left" | "right", camps: JungleCamp[], project?: (camp: JungleCamp) => { x: number; y: number } | null): number | null;
export function campMarkerDiameter(size: string, mapSide: number): number;
export function campUsesFallbackGold(groups: JungleGroup[], units: Record<string, { bounty_source?: string } | unknown>): boolean;
export function campCode(camp: { id: number; code?: string } | null | undefined): string;
