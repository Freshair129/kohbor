// Blink booster status from the host command `booster_status` (DEC-BUILTIN-PACKS-20261130).

export type BlinkSound = "blink" | "overwhelming" | "swift" | "arcane";

export interface BoosterStatus {
  enabled: boolean;
  gainDb: number;
  maxGainDb: number;
  available: boolean;
  reason: string | null;
  sounds: BlinkSound[];
  recommendedGsi: { throttle: number; buffer: number };
}

const SOUNDS: readonly BlinkSound[] = ["blink", "overwhelming", "swift", "arcane"];

function finite(value: unknown, minimum: number, maximum: number): value is number {
  return typeof value === "number" && Number.isFinite(value) && value >= minimum && value <= maximum;
}

/** Strict parse; anything unexpected is `null` so the UI shows the booster as unavailable. */
export function parseBoosterStatus(value: unknown): BoosterStatus | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const row = value as Record<string, unknown>;
  const gsi = row.recommended_gsi as Record<string, unknown> | null | undefined;
  if (row.schema_version !== "1.0.0" || typeof row.enabled !== "boolean" || typeof row.available !== "boolean"
    || !finite(row.max_gain_db, 0, 24) || !finite(row.gain_db, 0, row.max_gain_db as number)
    || !(row.reason === null || (typeof row.reason === "string" && /^[A-Z_]{1,40}$/u.test(row.reason)))
    || !Array.isArray(row.sounds) || !row.sounds.every(sound => SOUNDS.includes(sound as BlinkSound))
    || typeof gsi !== "object" || gsi === null || !finite(gsi.throttle, 0, 10) || !finite(gsi.buffer, 0, 10)) return null;
  return {
    enabled: row.enabled, gainDb: row.gain_db as number, maxGainDb: row.max_gain_db as number,
    available: row.available, reason: row.reason as string | null, sounds: row.sounds as BlinkSound[],
    recommendedGsi: { throttle: gsi.throttle as number, buffer: gsi.buffer as number },
  };
}

/** Whether the on/off switch may be used: turning off is always allowed. */
export function boosterToggleAllowed(status: BoosterStatus | null): boolean {
  return status !== null && (status.enabled || status.available);
}
