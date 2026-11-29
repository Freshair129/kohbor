export type {
  CampSize,
  JungleCamp,
  OwnJungleRoute,
  UnavailableJungleRoute,
  ZoneId,
} from "../gamedata/gameDataModel.mjs";

export const JUNGLE_MAP_PATCH: string;
export function squareMapGeometry(containerWidth: number, containerHeight: number): {
  size: number;
  canvas: { width: number; height: number };
  image: { width: number; height: number };
  markerLayer: { width: number; height: number };
};
export function markerDiameter(size: CampSize, mapSize: number): number;
export function campMapPoint(camp: Pick<JungleCamp, "x" | "y"> | null, calibration: { size: number; a: number; b: number; c: number; d: number } | null): { x: number; y: number } | null;
export function schemaAtLeast33(schema: unknown): boolean;
export function replayJungleSectionVisible(bundle: unknown): boolean;
export function ownJungleRoute(args: { bundle: unknown; ownHeroId: string | null; hashLinked: boolean; beforeSeconds?: number; referenceCamps?: JungleCamp[] }): OwnJungleRoute | UnavailableJungleRoute;
export function observedCampGold(args: { bundle: unknown; ownHeroId: string | null; hashLinked: boolean; referenceCamps?: JungleCamp[] }): { available: true; goldByCamp: Record<string, number>; unplacedRows: number; unresolvedRows: number } | UnavailableJungleRoute;
