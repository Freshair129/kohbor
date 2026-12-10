export interface HeatCalibration { size: number; a: number; b: number; c: number; d: number }
export interface HeatSample { x: number; y: number; flip?: boolean }
export interface HeatItem { key: string; patch: string | null; heroId: string | null; match: unknown }
export interface HeatPin { key: string; t: number; killer: string | null; cell: [number, number] }
export type PatchGuard =
  | { ok: true; patch: string }
  | { ok: false; reason: "empty" | "unknown_patch" | "mixed_patch"; patches: string[] };
export type MergeResult =
  | { ok: false; reason: "empty" | "unknown_patch" | "mixed_patch"; patches: string[] }
  | {
    ok: true; patch: string; n: number; flip: boolean; counts: Float32Array; inside: number; outside: number;
    pins: HeatPin[]; pinsOutside: number; used: string[]; skipped: Array<{ key: string; reason: string }>;
    source: { positions: string; deaths: string };
  };
export const DEATH_PIN_SOURCE: string;
export const POSITION_SOURCE: string;
export const DEFAULT_FLIP: boolean;
export const DEFAULT_GRID: number;
export function checkSinglePatch(patches: ReadonlyArray<string | null | undefined>): PatchGuard;
export function worldToMapPixel(x: number, y: number, cal: HeatCalibration | null): [number, number] | null;
export function cellOf(x: number, y: number, cal: HeatCalibration | null, n: number, flip?: boolean): [number, number] | null;
export function binSamples(samples: readonly HeatSample[], cal: HeatCalibration | null, n?: number, flipAll?: boolean): { n: number; counts: Float32Array; inside: number; outside: number };
export function blurGrid(counts: Float32Array, n: number, radius?: number, passes?: number): Float32Array;
export function heroSamples(match: unknown, heroId: string): { samples: HeatSample[]; team: 2 | 3 | null } | null;
export function heroDeathPins(match: unknown, heroId: string): Array<HeatSample & { t: number; killer: string | null }>;
export function mergeMatches(items: readonly HeatItem[], cal: HeatCalibration | null, options?: { n?: number; flip?: boolean }): MergeResult;
