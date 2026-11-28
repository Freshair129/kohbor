export type CampSize = "small" | "medium" | "large" | "ancient";
export type ZoneId = `R${1 | 2 | 3 | 4 | 5 | 6}` | `D${1 | 2 | 3 | 4 | 5}`;
export interface JungleCamp {
  id: number;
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
export interface JungleData {
  patch: string;
  game_build: number;
  units: Record<string, { bounty: [number, number, number]; source: string }>;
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

export const JUNGLE_MAP_PATCH: string;
export const JUNGLE_ROUTE_SPEED: number;
export const SAVED_JUNGLE_ROUTE_LIMIT: number;
export function squareMapGeometry(containerWidth: number, containerHeight: number): {
  size: number;
  canvas: { width: number; height: number };
  image: { width: number; height: number };
  markerLayer: { width: number; height: number };
};
export function markerDiameter(size: CampSize, mapSize: number): number;
export function upgradeCount(timeSeconds: number): number;
export function groupGoldRange(group: JungleGroup | null | undefined, units: JungleData["units"] | Record<string, number[]>, timeSeconds: number): GoldRange | null;
export function groupsForCamp(camp: JungleCamp | null | undefined, data: JungleData): JungleGroup[];
export function campExpectedGold(camp: JungleCamp, data: JungleData, camps: JungleCamp[], timeSeconds: number): CampGold;
export function zoneGoldTotals(camps: JungleCamp[], data: JungleData, timeSeconds: number): Record<string, ZoneGoldTotal>;
export function routeTotals(campIds: number[], camps: JungleCamp[], data: JungleData, timeSeconds: number): { expectedGold: number | null; distance: number; walkSeconds: number; reason?: string };
export function campMapPoint(camp: Pick<JungleCamp, "x" | "y"> | null, calibration: { size: number; a: number; b: number; c: number; d: number } | null): { x: number; y: number } | null;
export function schemaAtLeast33(schema: unknown): boolean;
export function ownJungleRoute(args: { bundle: unknown; ownHeroId: string | null; hashLinked: boolean; beforeSeconds?: number; referenceCamps?: JungleCamp[] }): OwnJungleRoute | UnavailableJungleRoute;
export function observedCampGold(args: { bundle: unknown; ownHeroId: string | null; hashLinked: boolean; referenceCamps?: JungleCamp[] }): { available: true; goldByCamp: Record<string, number>; unplacedRows: number; unresolvedRows: number } | UnavailableJungleRoute;
export function readSavedJungleRoutes(storage: { getItem(key: string): string | null }): JungleSavedRoute[];
export function writeSavedJungleRoutes(storage: { setItem(key: string, value: string): void }, routes: JungleSavedRoute[]): boolean;
export function upsertSavedJungleRoute(routes: JungleSavedRoute[], name: string, campIds: number[]): { ok: true; routes: JungleSavedRoute[] } | { ok: false; reason: string; routes: JungleSavedRoute[] };
