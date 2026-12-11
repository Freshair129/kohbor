export const NOT_IN_REPLAY: string;
export const HEAT_GRID: number;
export interface ModuleFilters { scope: "match" | "multi"; patch: string | null; perspective: string; heroIds: readonly string[] | null; range: [number, number] | null; flip: boolean }
export const DEFAULT_FILTERS: Readonly<ModuleFilters>;
export interface ModuleData { match: any; world?: any; calibration: any; patch?: string | null; digest?: any; durationSeconds?: number | null; ownHeroId?: string | null }
export type Primitive = { shape: string; hue?: string; [key: string]: unknown };
export interface ModuleDefinition {
  id: string; th: string; en: string; scope: "match" | "multi" | "both";
  needs: Array<{ field: string; present: (data: ModuleData, filters?: ModuleFilters) => boolean; reason?: string }>;
  source: string; minSample: number;
  build(data: ModuleData, filters: ModuleFilters): any; draw(model: any): Primitive[];
  legend(model: any): Array<{ id: string; th: string; en: string; shape?: string }>; table(model: any): { columns: string[]; rows: unknown[][] };
}
export type ModuleResult = { id: string; state: "ok"; reason: null; model: any; source: string } | { id: string; state: "missing_field" | "small_sample"; reason: string; model: null; source: string };
export function validateModuleDefinition(def: unknown): string[];
export function createModuleRegistry(): { register(def: unknown): { ok: boolean; problems?: string[] }; get(id: string): ModuleDefinition | null; list(): ModuleDefinition[] };
export function sideShape(team: unknown, own: number | null): "ring" | "diamond" | "square";
export function moduleBlock(def: ModuleDefinition, data: ModuleData, filters: ModuleFilters): { state: "missing_field"; reason: string; field: string } | null;
export function runModule(def: ModuleDefinition, data: ModuleData, filters?: Partial<ModuleFilters>): ModuleResult;
export const MOVEMENT_HEATMAP: ModuleDefinition;
export const TIME_BRUSHED_HEATMAP: ModuleDefinition;
export const DEATH_KILL_MAP: ModuleDefinition;
export const VISION_MAP: ModuleDefinition;
export const OBJECTIVE_STRIP: ModuleDefinition;
export const ADVANTAGE_RIVER: ModuleDefinition;
export const ANALYTICS_MODULES: ReturnType<typeof createModuleRegistry>;
