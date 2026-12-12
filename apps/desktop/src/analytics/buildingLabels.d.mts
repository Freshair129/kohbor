export declare function buildingLabel(value: unknown): string;
export declare function isSeekableBuildingTime(value: unknown): value is number;
export declare function sortBuildingsByDestroyedAt<T extends { destroyed_at_s?: unknown }>(buildings: readonly T[]): T[];
