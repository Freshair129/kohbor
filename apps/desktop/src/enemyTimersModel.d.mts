export function slotPresentation(row: { slot: number; heroId: string | null }): { known: boolean; className: string; label: string; marker: "?" | null };
export function estimatedUltimateLevel(gameClockSeconds: number | null): 1 | null;
export function formatTimer(seconds: number): string;
export function timerCell(input: {
  cooldown: number | null;
  timer: { remaining_s: number; state: "running" | "estimated_ready" } | null;
}): { enabled: boolean; state: "unknown" | "idle" | "running" | "estimated_ready"; label: string };

export type TimerCellState = "unknown" | "idle" | "running" | "estimated_ready";
export type TimerCellInfo = { enabled: boolean; state: TimerCellState; label: string };
export type LevelSourceName = "manual" | "scoreboard" | "default";
export type CellInput = { kind: "ult" | "bkb"; cell: TimerCellInfo; level: number; source?: LevelSourceName; estimatedFromBuild?: number | null; timerSource?: string | null; tableSource?: string | null };
export function levelSource(value: unknown): LevelSourceName;
export function ultBadge(level: number, source?: LevelSourceName): string;
export function levelNote(level: number, source?: LevelSourceName): string;
export function cellBadge(input: CellInput): string;
export function clickAction(cell: TimerCellInfo): "start" | "none";
export function contextAction(input: { kind: "ult" | "bkb"; cell: TimerCellInfo }): "reset" | "cycle-level" | "none";
export function nextLevel(level: number): number;
export function cellTitle(input: CellInput): string;
export function tableSourceNote(source: string | null | undefined): string;
export function estimateSuffix(tableBuild: number | null | undefined): string;
export function estimateMarker(input: { estimated?: boolean; tableBuild?: number | null; installedBuild?: number | null }): { glyph: string; title: string } | null;
