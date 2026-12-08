/**
 * Positions come from rune pickup events in ten local patch 7.42 replay bundles
 * (Dota builds 6996-6999 recorded per bundle). Coordinates are projected with the
 * official 7.42 overview calibration (record "dota-overview-1024-patch-7.42-build-6997",
 * resource/overviews/dota.txt: pos_x -9472, pos_y 9472, scale 18.5 on a 1024 px image);
 * alignment with the captured in-game minimap is not yet measured (UI-027 AC-5).
 * Reproduce the counts with tools/roshan_pit_rule.py.
 */
export const OVERVIEW_CALIBRATION = {
  record: "dota-overview-1024-patch-7.42-build-6997",
  posX: -9472,
  posY: 9472,
  scale: 18.5,
  mapSize: 1024,
} as const;

/** Official overview projection of a world coordinate to a normalised (0..1) minimap position. */
export function projectOverview(worldX: number, worldY: number): { x: number; y: number } {
  const { posX, posY, scale, mapSize } = OVERVIEW_CALIBRATION;
  return { x: (worldX - posX) / scale / mapSize, y: (posY - worldY) / scale / mapSize };
}

export const RUNE_SPOT_PROVENANCE = {
  source: "local replay bundle world.json runes events",
  replayBundles: 10,
  patch: "7.42",
  gameBuild: null,
  gameBuilds: [6996, 6997, 6998, 6999],
  engineVersion: "0.4.2 (schema 3.2, 3 bundles) / 0.5.0 (schema 3.3, 7 bundles)",
  eventSelection: "Bounty pickup events within the first second (10 bundles x 4 spots, all picked_up); power-rune events from 6:00 (223, all outcomes: picked up, bottled, not taken, still present). Every selected event in every bundle sits on one of the same four world positions.",
  calibrationSource: "official 7.42 overview calibration (alignment with the captured in-game minimap not yet measured), record dota-overview-1024-patch-7.42-build-6997 (apps/desktop/src/assets/replay-packs/7.42/provenance.json map_asset.calibration)",
  mapSize: 1024,
  transform: {
    x: "(worldX + 9472) / 18.5 / 1024",
    y: "(9472 - worldY) / 18.5 / 1024",
  },
  buildNote: "Each 7.42 bundle records its server build (6996, 6997 x2, 6998, 6999 x6); positions were identical across all of them. The single gameBuild field stays null because the bundles span four builds.",
} as const;

type RuneSpot = {
  x: number;
  y: number;
  world: { x: number; y: number };
  source: "local replay rune event + official 7.42 overview calibration";
  patch: "7.42";
  builds: readonly [6996, 6997, 6998, 6999];
  replayBundles: 10;
};

function project(worldX: number, worldY: number): RuneSpot {
  return {
    ...projectOverview(worldX, worldY),
    world: { x: worldX, y: worldY },
    source: "local replay rune event + official 7.42 overview calibration",
    patch: RUNE_SPOT_PROVENANCE.patch,
    builds: [6996, 6997, 6998, 6999],
    replayBundles: RUNE_SPOT_PROVENANCE.replayBundles,
  };
}

/** River spots: bounty rune at the 0:00 spawn only, power runes afterwards (owner game knowledge, 2026-12-08; matches the replay selection, where bounty events at these spots occur only in the first second). */
export const BOUNTY_OPENING_ONLY_SPOTS = [project(-1640, 1112), project(1180, -1216)] as const;

export const RUNE_SPOTS = {
  power_rune: [project(-1640, 1112), project(1180, -1216)],
  bounty_rune: [project(-1640, 1112), project(-996, 4431), project(595, -4660), project(1180, -1216)],
  wisdom_rune: [],
  lotus: [],
} as const;
