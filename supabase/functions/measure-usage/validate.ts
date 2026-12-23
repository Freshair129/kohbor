// Closed-list validation for P-USAGE. Follows docs/data/measure-usage-events.json; validate.test.mjs checks this file
// against it. An unknown key anywhere, a missing key or a wrong type rejects the whole request.
export type Parsed =
  | { kind: "consent"; installation_id: string; state: "granted" | "revoked"; consent_version: number }
  | { kind: "delete"; installation_id: string }
  | { kind: "event"; installation_id: string; event: string; time: string; consent_version: number; context: Record<string, unknown>; data: Record<string, unknown> };

const ID = /^[0-9a-f]{32}$/;
const TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}Z$/;
const DAY = /^\d{4}-\d{2}-\d{2}$/;
const VERSION = /^\d{1,6}\.\d{1,6}\.\d{1,6}(-[a-z0-9.]+)?$/;
const PROMPT = /^[0-9A-Za-z._-]{1,32}$/;

export const ENUMS = {
  channel: ["stable", "alpha", "lab"],
  page: ["overview", "live", "packs", "insights", "gamedata", "store", "status", "logs", "settings", "account", "overlay"],
  module: ["audio_alerts", "packs", "account", "gsi", "analytics", "gamedata", "capture_vision", "overlay_ui", "voice", "measure", "update"],
  surface: ["analytics_chat"],
  route: ["byok_cloud", "byok_loopback"],
  provider: ["anthropic", "openai", "openrouter", "gemini", "grok", "deepseek", "qwen", "ollama", "litellm", "custom"],
  tool: ["get_deaths", "get_hero_card", "get_hero_series", "get_items", "get_lane", "get_objectives", "get_phase_stats", "get_teamfight", "write_note"],
} as const;
export const CONTROLS: readonly string[] = [];
export const MODELS: readonly string[] = [];
export const BOUNDS = { minutes_max: 1440, seconds_max: 86400, control_ids_max: 100, control_count_max: 9999, count_max: 100000, tokens_max: 10000000000, cost_nano_usd_max: 1000000000000000, ms_max: 3600000, duration_min_calls: 5 };
export const EVENTS: Record<string, string[]> = {
  active_day: ["day"],
  app_run: ["minutes"],
  first_run: ["day"],
  page_day: ["day", "page", "seconds", "controls"],
  module_day: ["day", "modules"],
  ai_usage_day: ["day", "surface", "route", "provider", "model", "actions", "calls", "calls_failed", "calls_cancelled", "input_tokens", "output_tokens", "cache_read_tokens", "cache_write_tokens", "reasoning_tokens", "cost_nano_usd", "cost_complete", "digest_tokens_est", "history_tokens_est", "tool_calls", "duration_ms", "first_byte_ms_median", "prompt_version"],
};

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const exact = (o: Obj, keys: string[]) => Object.keys(o).length === keys.length && keys.every((k) => Object.hasOwn(o, k));
const oneOf = (v: unknown, list: readonly string[]) => typeof v === "string" && list.includes(v);
const int = (v: unknown, min: number, max: number) => Number.isInteger(v) && (v as number) >= min && (v as number) <= max;
const intOrNull = (v: unknown, max: number) => v === null || int(v, 0, max);
const day = (v: unknown) => typeof v === "string" && DAY.test(v) && !Number.isNaN(Date.parse(v)) && new Date(v).toISOString().startsWith(v);
const countMap = (v: unknown, keys: readonly string[], maxKeys: number, min: number, max: number) =>
  isObj(v) && Object.keys(v).length <= maxKeys && Object.entries(v).every(([k, n]) => keys.includes(k) && int(n, min, max));

function eventData(event: string, d: Obj): boolean {
  if (!Object.hasOwn(EVENTS, event) || !exact(d, EVENTS[event])) return false;
  if (event !== "app_run" && !day(d.day)) return false;
  switch (event) {
    case "app_run":
      return int(d.minutes, 1, BOUNDS.minutes_max);
    case "page_day":
      return oneOf(d.page, ENUMS.page) && int(d.seconds, 1, BOUNDS.seconds_max) &&
        countMap(d.controls, CONTROLS, BOUNDS.control_ids_max, 1, BOUNDS.control_count_max);
    case "module_day":
      return isObj(d.modules) && Object.entries(d.modules).every(([k, s]) => oneOf(k, ENUMS.module) && (s === "on" || s === "off"));
    case "ai_usage_day": {
      if (!oneOf(d.surface, ENUMS.surface) || !oneOf(d.route, ENUMS.route) || !oneOf(d.provider, ENUMS.provider)) return false;
      if (d.model !== "other" && !oneOf(d.model, MODELS)) return false;
      if (!["actions", "calls", "calls_failed", "calls_cancelled"].every((k) => int(d[k], 0, BOUNDS.count_max))) return false;
      if ((d.calls_failed as number) + (d.calls_cancelled as number) > (d.calls as number)) return false;
      const sums = ["input_tokens", "output_tokens", "cache_read_tokens", "cache_write_tokens", "reasoning_tokens", "digest_tokens_est", "history_tokens_est"];
      if (!sums.every((k) => intOrNull(d[k], BOUNDS.tokens_max))) return false;
      if (!intOrNull(d.cost_nano_usd, BOUNDS.cost_nano_usd_max) || typeof d.cost_complete !== "boolean") return false;
      if (!countMap(d.tool_calls, ENUMS.tool, ENUMS.tool.length, 0, BOUNDS.count_max)) return false;
      if (d.duration_ms !== null) {
        const s = d.duration_ms;
        if ((d.calls as number) < BOUNDS.duration_min_calls || !isObj(s) || !exact(s, ["median", "p95"])) return false;
        if (!int(s.median, 0, BOUNDS.ms_max) || !int(s.p95, s.median as number, BOUNDS.ms_max)) return false;
      }
      return intOrNull(d.first_byte_ms_median, BOUNDS.ms_max) && typeof d.prompt_version === "string" && PROMPT.test(d.prompt_version);
    }
    default:
      return true; // active_day and first_run carry only the day
  }
}

/** Returns the parsed request, or null when anything is outside the closed list. */
export function parseRequest(raw: unknown): Parsed | null {
  if (!isObj(raw)) return null;
  const id = raw.installation_id;
  if (typeof id !== "string" || !ID.test(id)) return null;
  const version = raw.consent_version;
  const time = raw.time;
  if (raw.kind === "delete") {
    return exact(raw, ["kind", "installation_id", "purpose"]) && raw.purpose === "P-USAGE" ? { kind: "delete", installation_id: id } : null;
  }
  if (typeof time !== "string" || !TIME.test(time) || !int(version, 1, 1000000)) return null;
  if (raw.kind === "consent") {
    if (!exact(raw, ["kind", "installation_id", "purpose", "state", "consent_version", "time"])) return null;
    if (raw.purpose !== "P-USAGE" || (raw.state !== "granted" && raw.state !== "revoked")) return null;
    return { kind: "consent", installation_id: id, state: raw.state, consent_version: version as number };
  }
  if (!exact(raw, ["event", "time", "installation_id", "consent_version", "context", "data"])) return null;
  const ctx = raw.context;
  if (!isObj(ctx) || !exact(ctx, ["app_version", "channel"])) return null;
  if (typeof ctx.app_version !== "string" || ctx.app_version.length > 32 || !VERSION.test(ctx.app_version) || !oneOf(ctx.channel, ENUMS.channel)) return null;
  if (typeof raw.event !== "string" || !isObj(raw.data) || !eventData(raw.event, raw.data)) return null;
  return { kind: "event", installation_id: id, event: raw.event, time, consent_version: version as number, context: ctx, data: raw.data };
}
