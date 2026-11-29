import type { GameDataRules, GameDataUnit, JungleGroup, MergedUnit, NeutralStats } from "./gameDataModel.mjs";

export interface CreepCardRow {
  key: "hp" | "mana" | "armor" | "magic_resist" | "damage" | "attack_rate" | "attack_range" | "move_speed" | "vision_day" | "vision_night" | "bounty_gold" | "bounty_xp" | "attack_speed_bonus";
  value: number | [number | null, number | null] | null;
  reason: "game_unavailable" | "value_unknown" | null;
  grown: boolean;
}
export function gameDataUnitIds(rules: GameDataRules): string[];
export function creepCardRows(unit: GameDataUnit | MergedUnit | null, timeSeconds: number, rules: GameDataRules, gameAvailable?: boolean, growth?: "neutral" | "none"): CreepCardRow[];
export function campTooltipRows(groups: JungleGroup[], units: Record<string, unknown>, timeSeconds: number, chance?: { first?: number | null; later?: number | null } | null): Array<{ name: string; units: Array<{ id: string; count: number }>; chance: number | null; laterChance: number | null; gold: { min: number; max: number } | null; needsCheck: { game_file_total: { min: number; max: number }; liquipedia_total: { min: number; max: number } } | null; note: string | null; index: number }>;
export function filterCreepUnits<T extends { id: string; name_th?: string | null; name_en?: string | null }>(units: T[], query: string): T[];
export function creepPanelGroups(rules: GameDataRules): Array<{ size: string; units: Array<string | { id: string; summons: string[] }>; reason?: string }>;
export function campIdsForUnit(unitId: string, rules: GameDataRules): number[];
export function laneViewRows(type: string, rules: GameDataRules, units: Record<string, GameDataUnit | MergedUnit>, gameAvailable?: boolean): Array<{ side: "radiant" | "dire" | "both"; id: string; unit: GameDataUnit | MergedUnit | null; available: boolean; signature: string | null; sideIds?: string[] }>;
export function laneUnitAtTime(type: string, unit: GameDataUnit | MergedUnit | null, timeSeconds: number, rules: GameDataRules): GameDataUnit | MergedUnit | null;
export function laneWaveGoldForView(wave: LaneWaveComposition, timeSeconds: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): LaneWaveGold;
export function laneGoldPerMinuteForView(minute: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): LaneWaveGold;
export function laneConflictRows(rules: GameDataRules, type: string): Array<{ field: string; kind: string; label: string | null; gameValue: unknown; conflictingValue: unknown; gameSource: string; conflictingSource: string }>;
