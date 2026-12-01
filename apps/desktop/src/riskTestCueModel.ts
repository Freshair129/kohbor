// Status of the test-only audible warning for 2 or more enemies missing together from the host command `risk_test_cue_status`.

export interface RiskTestCueStatus {
  enabled: boolean;
  available: boolean;
  clipId: string;
}

/** Strict parse; anything unexpected is `null` so the UI shows the setting as unavailable. */
export function parseRiskTestCueStatus(value: unknown): RiskTestCueStatus | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const row = value as Record<string, unknown>;
  const keys = Object.keys(row).sort().join(",");
  if (keys !== "available,clip_id,enabled,schema_version" || row.schema_version !== "1.0.0"
    || typeof row.enabled !== "boolean" || typeof row.available !== "boolean"
    || typeof row.clip_id !== "string" || !/^[a-z0-9_-]{1,64}$/u.test(row.clip_id)) return null;
  return { enabled: row.enabled, available: row.available, clipId: row.clip_id };
}

/** Turning the cue off is always allowed; turning it on needs the siren to be available. */
export function riskTestCueToggleAllowed(status: RiskTestCueStatus | null): boolean {
  return status !== null && (status.enabled || status.available);
}
