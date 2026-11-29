export type CampSize = "small" | "medium" | "large" | "ancient";
export type ZoneId = `R${1 | 2 | 3 | 4 | 5 | 6}` | `D${1 | 2 | 3 | 4 | 5}`;

export interface JungleCamp {
  id: number;
  code?: string;
  x: number;
  y: number;
  size: CampSize;
  zone: ZoneId;
  source?: string;
  zone_source?: string;
}
export interface JungleGroup {
  name: string;
  units: Array<[string, number]>;
  source?: string;
  note?: string;
  note_source?: string;
  needs_check?: {
    game_file_total: { min: number; max: number; source: string };
    liquipedia_total: { min: number; max: number; source: string };
  };
}
export type JungleUnitValue = [number, number, number] | { bounty: [number, number, number]; source?: string };
export interface JungleData {
  patch: string;
  game_build: number;
  units: Record<string, JungleUnitValue>;
  groups: {
    radiant: Record<Exclude<CampSize, "ancient">, JungleGroup[]>;
    dire: Record<Exclude<CampSize, "ancient">, JungleGroup[]>;
    ancient: JungleGroup[];
  };
  camps: JungleCamp[];
  sources: Record<string, unknown>;
}
export interface GoldRange { min: number; max: number }
export interface CampGold {
  min: number | null;
  mean: number | null;
  max: number | null;
  groupGold: Array<GoldRange | null>;
  chance: { first: number; later: number | null; laterAvailableGroups: number } | null;
  reason: string | null;
}
export interface ZoneGoldTotal {
  min: number | null;
  mean: number | null;
  max: number | null;
  campCount: number;
  reason: string | null;
}
export interface JungleSavedRoute { name: string; campIds: number[] }
export interface OwnJungleRoute {
  available: true;
  visits: Array<{ campId: number; zone: string; atSeconds: number; gold: number }>;
  totalGold: number;
  unplacedRows: number;
  unresolvedRows: number;
}
export interface UnavailableJungleRoute { available: false; reason: string }

export interface AbilityValue {
  key: string;
  label: string | null;
  per_level: number[];
}
export interface AbilityData {
  id: string;
  name: string | null;
  description: string | null;
  notes: string[];
  values: AbilityValue[];
  text_locale: "th" | "en" | null;
}
export interface GameDataUnit {
  name_th?: string | null;
  name_en?: string | null;
  level?: number | null;
  hp?: number | null;
  mana?: number | null;
  armor?: number | null;
  magic_resist?: number | null;
  damage_min?: number | null;
  damage_max?: number | null;
  attack_rate?: number | null;
  attack_range?: number | null;
  move_speed?: number | null;
  vision_day?: number | null;
  vision_night?: number | null;
  bounty_gold_min?: number | null;
  bounty_gold_max?: number | null;
  bounty_xp?: number | null;
  abilities?: AbilityData[];
}
export interface GameDataSnapshot {
  available: boolean;
  reason: string | null;
  game_build: number | null;
  sources: Array<{ path: string; sha256: string }>;
  units: Record<string, GameDataUnit>;
}
export interface NeutralUpgradeRules {
  every_s: number;
  max: number;
  per_upgrade: { hp: number; armor: number; damage: number; attack_speed: number; xp: number };
  gold: string;
}
export interface LaneUnitIds {
  [unitType: string]: string | string[] | Record<string, string>;
}
export interface GameDataRules {
  patch: string;
  builds: number[];
  camps?: JungleCamp[];
  groups?: JungleData["groups"];
  neutral_upgrade: NeutralUpgradeRules;
  lane: {
    wave_every_s: number;
    melee: Record<string, number>;
    ranged: Record<string, number>;
    flagbearer: Record<string, { first_wave: number; every_n_waves: number }>;
    siege: Record<string, { first_wave: number; every_n_waves: number; count: number }>;
    creep_upgrade_every_s: number;
    gold_growth: Record<string, number>;
    xp_growth: Record<string, number>;
    flagbearer_bonus: { flat: number; bounty_pct: number };
    super_bounty: Record<string, [number, number, number]>;
    mega_bounty: Record<string, [number, number, number]>;
    unit_ids?: LaneUnitIds;
  };
  fallback_bounty: { build: number; units: Record<string, [number, number, number]> };
  [key: string]: unknown;
}
export type GameDataValueSource = "runtime" | "dataset" | "fallback" | "unknown";
export type DatasetFieldStatus = { status: "known" | "needs_check" | "derived" | "assumed" | "unknown"; reason: string | null; source: string | null; alt: Array<{ value: unknown; source: string | null; note: string | null }> };
export interface MergedUnit extends GameDataUnit {
  bounty_gold_min: number | null;
  bounty_gold_max: number | null;
  bounty_xp: number | null;
  bounty: [number | null, number | null, number | null];
  source: GameDataValueSource;
  bounty_source: GameDataValueSource;
  field_status?: Record<string, DatasetFieldStatus>;
  dataset_id?: string;
  abilities_by_locale?: Record<"th" | "en", AbilityData[]>;
}
export interface MergedGameData {
  units: Record<string, MergedUnit>;
  gameBuild: number | null;
  datasetBuild: number | null;
  fallbackBuild: number | null;
  installedNewer: boolean;
  textAvailable: boolean;
  buildMismatch: { patch: string | null; fallbackBuild: number | null; installedBuild: number } | null;
}
export interface NeutralStats {
  hp: number | null;
  armor: number | null;
  damage_min: number | null;
  damage_max: number | null;
  attack_speed_bonus: number | null;
  xp: number | null;
  gold_min: number | null;
  gold_max: number | null;
  grown: boolean;
}
export interface LaneWaveComposition {
  waveNumber: number | null;
  melee: number | null;
  ranged: number | null;
  flagbearer: number | null;
  siege: number | null;
}
export interface LaneWaveGold {
  goldMin: number | null;
  goldMax: number | null;
  goldMean: number | null;
  xp: number | null;
  flagbearerBonusMean: number | null;
}

export const JUNGLE_ROUTE_SPEED: number;
export const SAVED_JUNGLE_ROUTE_LIMIT: number;
export function mergeGameData(snapshot: GameDataSnapshot | null, rules: GameDataRules, dataset?: { numbers: unknown; text: unknown } | null): MergedGameData;
export function neutralStatsAt(unit: GameDataUnit | MergedUnit, seconds: number, rules: GameDataRules): NeutralStats;
export function laneWaveAt(seconds: number, rules: GameDataRules): LaneWaveComposition;
export function laneWaveGold(wave: LaneWaveComposition | number, seconds: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): LaneWaveGold;
export function laneGoldPerMinute(minute: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): LaneWaveGold;
export function upgradeCount(timeSeconds: number): number;
export function groupGoldRange(group: JungleGroup | null | undefined, units: JungleData["units"] | Record<string, number[]>, timeSeconds: number): GoldRange | null;
export function groupsForCamp(camp: JungleCamp | null | undefined, data: JungleData): JungleGroup[];
export function campExpectedGold(camp: JungleCamp, data: JungleData, camps: JungleCamp[], timeSeconds: number): CampGold;
export function zoneGoldTotals(camps: JungleCamp[], data: JungleData, timeSeconds: number): Record<string, ZoneGoldTotal>;
export function routeTotals(campIds: number[], camps: JungleCamp[], data: JungleData, timeSeconds: number): { expectedGold: number | null; distance: number; walkSeconds: number; reason?: string };
export function readSavedJungleRoutes(storage: { getItem(key: string): string | null }): JungleSavedRoute[];
export function writeSavedJungleRoutes(storage: { setItem(key: string, value: string): void }, routes: JungleSavedRoute[]): boolean;
export function upsertSavedJungleRoute(routes: JungleSavedRoute[], name: string, campIds: number[]): { ok: true; routes: JungleSavedRoute[] } | { ok: false; reason: string; routes: JungleSavedRoute[] };
export function laneRuleChangeTimes(rules: GameDataRules): number[];
export function neutralTierAt(seconds: number, rules: GameDataRules): { upgrades: number | null; nextAtSeconds: number | null };
export function laneUnitBountyAt(type: string, seconds: number, units: Record<string, JungleUnitValue | GameDataUnit | MergedUnit>, rules: GameDataRules): { goldMin: number | null; goldMax: number | null; xp: number | null };
export interface LaneMoveSpeedSource { source: string | null; build: number | null; melee: { radiant: number | null; dire: number | null } }
export interface LaneArrival {
  spawnSeconds: number | null;
  travelSeconds: number | null;
  arrivalSeconds: number | null;
  basis: "observed" | "computed" | "clash" | null;
  /** Seconds after spawn at which the wave meets the enemy wave, when that happens before the river. */
  clashSeconds: number | null;
  speed: number | null;
  pathLength: number | null;
  speedSource: { source: string | null; build: number | null } | null;
  needsCheck: boolean;
  reason: "wave_schedule_unknown" | "lane_path_unknown" | "move_speed_unknown" | null;
}
export function laneMoveSpeedFromUnits(units: Record<string, { move_speed?: number | null } | unknown>, rules: GameDataRules, label: { source: string | null; build: number | null }): LaneMoveSpeedSource;
export function laneWaveArrivalSeconds(wave: { waveNumber: number; lane: "top" | "mid" | "bot"; side: "radiant" | "dire" }, speedSource: LaneMoveSpeedSource | null, rules: GameDataRules): LaneArrival;
