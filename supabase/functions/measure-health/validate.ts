// Closed-list validation for P-HEALTH (MEASURE-002). Mirrors crates/kohbor-measure/src/spec.rs; both follow
// docs/data/measure-health-events.json, and validate.test.mjs checks this file against it. An unknown key anywhere,
// a missing key or a wrong type rejects the whole request.
export type Parsed =
  | { kind: "consent"; installation_id: string; state: "granted" | "revoked"; consent_version: number }
  | { kind: "delete"; installation_id: string }
  | { kind: "event"; installation_id: string; event: string; time: string; consent_version: number; context: Record<string, unknown>; data: Record<string, unknown> };

const ID = /^[0-9a-f]{32}$/;
const TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}Z$/;
const VERSION = /^\d{1,6}\.\d{1,6}\.\d{1,6}(-[a-z0-9.]+)?$/;

export const ENUMS = {
  channel: ["stable", "alpha", "lab"],
  gpu_vendor: ["nvidia", "amd", "intel", "other", "unknown"],
  gpu_tier: ["low", "mid", "high", "unknown"],
  ram_bucket: ["le8", "8_16", "16_32", "gt32", "unknown"],
  screen_bucket: ["hd", "fhd", "qhd", "uhd", "other", "unknown"],
  module: ["host", "overlay", "audio", "gsi", "detection", "capture", "update", "account", "other"],
  area: ["gsi_connect", "detection", "update"],
  code: ["panic_3"],
  reason: [
    "timeout",
    "gsi_timeout_3",
    "gsi_secret_unavailable",
    "gsi_port_unavailable",
    "gsi_port_exhausted",
    "gsi_game_not_found",
    "gsi_config_write_failed",
    "gsi_config_conflict",
    "update_network",
    "update_signature",
    "update_backend_unavailable",
    "update_bad_response",
  ],
} as const;
export const PERF_MAX: Record<string, number> = { cpu_pct: 1000, ram_mb: 262144, frame_ms: 10000, detect_ms: 60000 };
export const CONTEXT_KEYS = ["app_version", "windows_build", "channel", "gpu_vendor", "gpu_tier", "ram_bucket", "screen_bucket"];

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

function exact(o: Obj, keys: string[]): boolean {
  const have = Object.keys(o).sort();
  const want = [...keys].sort();
  return have.length === want.length && have.every((k, i) => k === want[i]);
}

function oneOf(v: unknown, list: readonly string[]): boolean {
  return typeof v === "string" && list.includes(v);
}

function stat(v: unknown, max: number): boolean {
  if (!isObj(v) || !exact(v, ["median", "p95"])) return false;
  const { median, p95 } = v as { median: unknown; p95: unknown };
  return typeof median === "number" && typeof p95 === "number" && Number.isFinite(median) && Number.isFinite(p95) &&
    median >= 0 && p95 >= median && p95 <= max;
}

/** Returns the parsed request, or null when anything is outside the closed list. */
export function parseRequest(raw: unknown): Parsed | null {
  if (!isObj(raw)) return null;
  if (raw.kind === "consent") {
    if (!exact(raw, ["kind", "installation_id", "purpose", "state", "consent_version", "time"])) return null;
    if (typeof raw.installation_id !== "string" || !ID.test(raw.installation_id)) return null;
    if (raw.purpose !== "P-HEALTH" || !oneOf(raw.state, ["granted", "revoked"])) return null;
    if (typeof raw.time !== "string" || !TIME.test(raw.time)) return null;
    if (!Number.isInteger(raw.consent_version) || (raw.consent_version as number) < 1) return null;
    return { kind: "consent", installation_id: raw.installation_id, state: raw.state as "granted" | "revoked", consent_version: raw.consent_version as number };
  }
  if (raw.kind === "delete") {
    if (!exact(raw, ["kind", "installation_id", "purpose"])) return null;
    if (typeof raw.installation_id !== "string" || !ID.test(raw.installation_id) || raw.purpose !== "P-HEALTH") return null;
    return { kind: "delete", installation_id: raw.installation_id };
  }
  if (!exact(raw, ["event", "time", "installation_id", "consent_version", "context", "data"])) return null;
  if (typeof raw.installation_id !== "string" || !ID.test(raw.installation_id)) return null;
  if (typeof raw.time !== "string" || !TIME.test(raw.time)) return null;
  if (!Number.isInteger(raw.consent_version) || (raw.consent_version as number) < 1) return null;
  const ctx = raw.context;
  if (!isObj(ctx) || !exact(ctx, CONTEXT_KEYS)) return null;
  if (typeof ctx.app_version !== "string" || ctx.app_version.length > 32 || !VERSION.test(ctx.app_version)) return null;
  if (!Number.isInteger(ctx.windows_build) || (ctx.windows_build as number) < 10000 || (ctx.windows_build as number) > 99999) return null;
  for (const k of ["channel", "gpu_vendor", "gpu_tier", "ram_bucket", "screen_bucket"] as const) {
    if (!oneOf(ctx[k], ENUMS[k])) return null;
  }
  const data = raw.data;
  if (!isObj(data)) return null;
  switch (raw.event) {
    case "crash":
      if (!exact(data, ["module", "code"]) || !oneOf(data.module, ENUMS.module) || !oneOf(data.code, ENUMS.code)) return null;
      break;
    case "failure":
      if (!exact(data, ["area", "reason"]) || !oneOf(data.area, ENUMS.area) || !oneOf(data.reason, ENUMS.reason)) return null;
      break;
    case "perf_session":
      if (!exact(data, Object.keys(PERF_MAX))) return null;
      for (const [k, max] of Object.entries(PERF_MAX)) if (!stat(data[k], max)) return null;
      break;
    default:
      return null;
  }
  return {
    kind: "event", installation_id: raw.installation_id, event: raw.event as string, time: raw.time,
    consent_version: raw.consent_version as number, context: ctx, data,
  };
}
