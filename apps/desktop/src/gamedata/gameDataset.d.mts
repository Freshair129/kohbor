import type { AbilityData, GameDataUnit } from "./gameDataModel.mjs";

export function datasetBuild(numbers: unknown): number | null;
export function datasetUnitId(numbers: unknown, id: string): string | null;
export function renderAbilityText(raw: string | null | undefined, values: unknown, unknown?: string): string | null;
export function datasetAbility(numbers: unknown, text: unknown, abilityId: string, locale: "th" | "en"): AbilityData;
export function datasetUnit(numbers: unknown, text: unknown, id: string, locale?: "th" | "en"): (GameDataUnit & {
  dataset_id: string;
  field_status: Record<string, { status: string; reason: string | null; source: string | null; alt: Array<{ value: unknown; source: string | null; note: string | null }> }>;
  abilities_by_locale: Record<"th" | "en", AbilityData[]>;
}) | null;
export function datasetPortraitPath(text: unknown, unitId: string): string | null;
export interface DatasetLanePath { length_to_river: number | null; observed_travel_s: number | null; reason: string | null; status: string | null }
export function datasetLanePaths(numbers: unknown): ({ reference_point: string | null } & Partial<Record<"top" | "mid" | "bot", { radiant: DatasetLanePath; dire: DatasetLanePath; clash: { observed_s: number | null; reason: string | null } }>>) | null;
export function rulesWithDatasetLanePaths<R>(rules: R, numbers: unknown): R;
