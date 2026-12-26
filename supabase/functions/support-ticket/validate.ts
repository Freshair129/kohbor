// Closed-list validation for the P-SUPPORT reporter requests. The lists follow docs/data/support-ticket-fields.json;
// validate.test.mjs checks this file against it. An unknown key anywhere, a missing key or a wrong type rejects
// the whole request. The one exception: a diagnostics module or event name this server does not list, but which is
// shaped like a name, is stored as "other", so a newer app does not lose its ticket. The sent name is dropped.
export const SPEC = {
  types: ["bug", "suggestion", "help"],
  areas: ["display", "audio", "dota_connection", "detection", "packs", "pack_content", "voice", "account", "install_update", "online", "store", "website", "unsure"],
  title_chars: { min: 3, max: 120 },
  body_chars: { min: 10, max: 4000 },
  locales: ["th", "en"],
  diagnostics_fields: ["commit", "channel", "windows_build", "game_phase", "gsi", "capture", "update", "recent_errors"],
  channel: ["alpha", "lab", "stable"],
  game_phase: ["idle", "draft", "pregame", "live", "postgame", "unknown"],
  gsi: ["listening", "receiving", "stale", "not_configured", "unavailable", "GSI_SECRET_UNAVAILABLE", "GSI_PORT_UNAVAILABLE", "GSI_PORT_EXHAUSTED", "GSI_GAME_NOT_FOUND", "GSI_CONFIG_WRITE_FAILED", "GSI_CONFIG_CONFLICT", "unknown"],
  capture: ["idle", "live", "paused", "unsupported", "stale", "coverage_unavailable", "calibrating", "lost", "unknown"],
  update: ["not_configured", "idle", "checking", "up_to_date", "available", "downloading", "ready", "installing", "failed", "NETWORK", "SIGNATURE", "BACKEND_UNAVAILABLE", "BAD_RESPONSE", "unknown"],
  recent_errors: {
    row_fields: ["module", "event", "count", "last_minute"],
    max_rows: 20,
    modules: ["account", "analytics", "app", "audio", "capture_host", "draft", "enemy_timers", "gsi", "history", "hud", "lab", "lab_ui_evidence", "layout", "logging", "measure", "media", "mixer", "news", "objectives", "opendota", "orb", "overlay", "panic", "portraits", "renderer", "replay", "resources", "steam", "test", "voice"],
    events: ["activation_detected", "admission_rejected", "ai_ledger_write_failed", "alert_worker_unavailable", "analytics_match_result_conflict", "atomic_temp_remove_failed", "audio_prefs_write_failed", "autofetch_worker_spawn_failed", "background_worker_spawn_failed", "booster_worker_unavailable", "browser_open_result", "build_failed", "builtin_packs_skipped", "builtin_packs_state_unwritten", "bundle_eviction_restore_failed", "cache_delete_failed", "cache_remove_failed", "cache_save_failed", "cache_write_failed", "callback_failed", "capture_exclusion_failed", "capture_loop_panicked", "click_through_failed", "click_through_unavailable", "clip_variant_invalid", "com_unavailable", "containment_failed", "content_visibility_ack_failed", "data_dir_create_failed", "device_lost", "device_open_failed", "device_open_panicked", "diagnostic_write_failed", "diagnostic_writer_spawn_failed", "engine_start_failed", "exact", "exit_restore_unavailable", "frame_rollback_failed", "frontend", "frontend_rate_limited", "gate_record_not_saved", "gate_record_remove_failed", "grabber_open_failed", "hide_failed", "host_thread_unavailable", "hotkey_register_failed", "hotkey_thread_start_failed", "index_write_failed", "initial_status_update_failed", "intake_unavailable", "intent_table_degraded", "lab_debug_clip_cap_reached", "lab_debug_clip_failed", "lab_debug_clips_start_failed", "lab_ui_evidence_cap_reached", "lab_ui_evidence_run_budget_reached", "lab_ui_evidence_start_failed", "lab_ui_evidence_stop_timeout", "lane_history_corrupt", "lane_history_read_failed", "lane_history_write_failed", "layout_emit_failed", "layout_invalid", "ledger_save_failed", "log_entries_dropped", "log_storage_unavailable", "manifest_write_failed", "marker_temp_remove_failed", "match_history_unreadable", "match_history_write_failed", "match_recap_corrupt", "match_recap_read_failed", "match_recap_write_failed", "match_recorder_start_failed", "match_recorder_stop_timeout", "match_recording_not_started", "match_result_conflict", "media_store_open_failed", "meta_rollback_failed", "meta_write_failed", "minimap_recorder_start_failed", "minimap_recorder_stopped", "no_activate_lost", "no_activate_unavailable", "operation_result", "output_gate_watcher_unavailable", "panel_unplaceable", "panic", "perf_write_failed", "placement_failed", "placement_unavailable", "pointer_input_unavailable", "portrait_unavailable", "prefs_invalid", "prefs_migration_write_failed", "prefs_reset_failed", "prefs_unavailable", "prefs_write_failed", "ptt_hotkey_register_failed", "queued_dem_remove_failed", "quota_ledger_save_failed", "recovery_unreadable", "recovery_write_failed", "redirect", "refresh_failed", "refresh_token_remove_failed", "request_rejected", "restore_deferred", "restore_failed", "retention_prefs_rollback_failed", "risk_test_cue_unavailable", "risk_test_cue_worker_unavailable", "rotation", "runtime_persist_failed", "runtime_state_recovered", "sampler_failed", "sampler_unavailable", "server_logout_failed", "set_failed", "set_refused", "setup_failed", "setup_result", "show_failed", "show_hotkey_change_failed", "show_hotkey_register_failed", "sign_in_blocked_live_match", "sign_in_loopback_bind_failed", "sign_in_rng_failed", "staged_file_remove_failed", "start_failed", "state_emit_failed", "state_write_failed", "status_emit_failed", "status_mirror_unavailable", "status_priority_unavailable", "status_probe_unavailable", "status_reply_failed", "status_update_failed", "stored_token_discarded", "thread_start_failed", "thread_unavailable", "title_unavailable", "token_exchange_failed", "tombstone_restore_failed", "tray_unavailable", "visibility_snapshot_schedule_failed", "visibility_unavailable", "voice_stop_timed_out", "window_map_failed", "window_map_lost", "window_mapping_skipped", "window_unavailable", "window_worker_unavailable", "worker_not_started", "writer_panicked", "zorder_reassert_failed"],
  },
} as const;

export const MAX_BODY = 32 * 1024;
export const MAX_ATTACH_BODY = 2_900_000;
export const MAX_IMAGE = 2 * 1024 * 1024;
export const CONSENT_VERSIONS: readonly number[] = [1];
export const MESSAGE_CHARS = { min: 1, max: 4000 };

export const TICKET_NO = /^KBT-\d{4,18}$/;
export const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const REPORT_REF = /^KBR-[0-9A-HJKMNP-TV-Z]{6}$/;
const APP_VERSION = /^[0-9A-Za-z.+-]{1,40}$/;
const COMMIT = /^[0-9a-fA-F]{7,40}(-dirty)?$/;
const BUILD = /^\d{1,7}$/;
const MINUTE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}Z$/;
const NAME = /^[a-z][a-z0-9_]{0,63}$/;

export type Obj = Record<string, unknown>;
export const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
export const exact = (o: Obj, keys: readonly string[]) => Object.keys(o).length === keys.length && keys.every((k) => Object.hasOwn(o, k));
const oneOf = (v: unknown, list: readonly string[]) => typeof v === "string" && list.includes(v);
/** The listed name, "other" for any other well-formed one, or null. */
const listedName = (v: unknown, list: readonly string[]) => (typeof v !== "string" || !NAME.test(v) ? null : list.includes(v) ? v : "other");

/** Characters are counted as Postgres counts them (code points). NUL and lone surrogates cannot be stored. */
export function text(v: unknown, min: number, max: number): v is string {
  if (typeof v !== "string" || v.includes("\u0000") || !(v as string & { isWellFormed(): boolean }).isWellFormed()) return false;
  return [...v].length <= max && [...v.trim()].length >= min;
}

export type Ticket = {
  report_ref: string; type: string; area: string; title: string; body: string;
  app_version: string; locale: string; consent_version: number;
};
export type Diagnostics = {
  commit: string; channel: string; windows_build: string; game_phase: string; gsi: string; capture: string; update: string;
  recent_errors: { module: string; event: string; count: number; last_minute: string }[];
};
export type Request =
  | { action: "create"; ticket: Ticket; diagnostics: Diagnostics | null }
  | { action: "attach"; ticket_no: string; position: number; mime: "image/png" | "image/jpeg"; data_base64: string }
  | { action: "list" }
  | { action: "get" | "delete"; ticket_no: string }
  | { action: "reply" | "reopen"; ticket_no: string; message_ref: string; body: string };

function diagnostics(d: unknown): Diagnostics | null {
  if (!isObj(d) || !exact(d, SPEC.diagnostics_fields)) return null;
  if (d.commit !== "unknown" && !(typeof d.commit === "string" && COMMIT.test(d.commit))) return null;
  if (d.channel !== "unknown" && !oneOf(d.channel, SPEC.channel)) return null;
  if (d.windows_build !== "unknown" && !(typeof d.windows_build === "string" && BUILD.test(d.windows_build))) return null;
  if (!oneOf(d.game_phase, SPEC.game_phase) || !oneOf(d.gsi, SPEC.gsi) || !oneOf(d.capture, SPEC.capture) || !oneOf(d.update, SPEC.update)) return null;
  const limits = SPEC.recent_errors;
  if (!Array.isArray(d.recent_errors) || d.recent_errors.length > limits.max_rows) return null;
  const rows: Diagnostics["recent_errors"] = [];
  for (const r of d.recent_errors) {
    if (!isObj(r) || !exact(r, limits.row_fields)) return null;
    const module = listedName(r.module, limits.modules);
    const event = listedName(r.event, limits.events);
    if (!module || !event) return null;
    if (!Number.isInteger(r.count) || (r.count as number) < 1 || (r.count as number) > 4294967295) return null;
    if (r.last_minute !== "unknown" && !(typeof r.last_minute === "string" && MINUTE.test(r.last_minute))) return null;
    rows.push({ module, event, count: r.count as number, last_minute: r.last_minute as string });
  }
  // Rebuilt in the listed order, so the content hash does not depend on the sender's key order.
  return {
    commit: d.commit as string, channel: d.channel as string, windows_build: d.windows_build as string,
    game_phase: d.game_phase as string, gsi: d.gsi as string, capture: d.capture as string, update: d.update as string,
    recent_errors: rows,
  };
}

const TICKET_KEYS = ["report_ref", "type", "area", "title", "body", "app_version", "locale", "consent_version"] as const;

function ticket(t: unknown): Ticket | null {
  if (!isObj(t) || !exact(t, TICKET_KEYS)) return null;
  if (typeof t.report_ref !== "string" || !REPORT_REF.test(t.report_ref)) return null;
  if (!oneOf(t.type, SPEC.types) || !oneOf(t.area, SPEC.areas) || !oneOf(t.locale, SPEC.locales)) return null;
  if (!text(t.title, SPEC.title_chars.min, SPEC.title_chars.max) || !text(t.body, SPEC.body_chars.min, SPEC.body_chars.max)) return null;
  if (typeof t.app_version !== "string" || !APP_VERSION.test(t.app_version)) return null;
  if (!CONSENT_VERSIONS.includes(t.consent_version as number)) return null;
  return {
    report_ref: t.report_ref, type: t.type as string, area: t.area as string, title: t.title, body: t.body,
    app_version: t.app_version, locale: t.locale as string, consent_version: t.consent_version as number,
  };
}

/** Returns the parsed request, or null when anything is outside the closed list. */
export function parseRequest(raw: unknown): Request | null {
  if (!isObj(raw)) return null;
  const has = (...keys: string[]) => exact(raw, ["action", ...keys]);
  const no = typeof raw.ticket_no === "string" && TICKET_NO.test(raw.ticket_no) ? raw.ticket_no : null;
  switch (raw.action) {
    case "create": {
      const withDiagnostics = Object.hasOwn(raw, "diagnostics");
      if (!(withDiagnostics ? has("ticket", "diagnostics") : has("ticket"))) return null;
      const t = ticket(raw.ticket);
      const d = withDiagnostics ? diagnostics(raw.diagnostics) : null;
      return t && (!withDiagnostics || d) ? { action: "create", ticket: t, diagnostics: d } : null;
    }
    case "attach": {
      if (!has("ticket_no", "position", "mime", "data_base64") || !no) return null;
      const p = raw.position;
      if (p !== 1 && p !== 2 && p !== 3) return null;
      if (raw.mime !== "image/png" && raw.mime !== "image/jpeg") return null;
      if (typeof raw.data_base64 !== "string") return null;
      return { action: "attach", ticket_no: no, position: p, mime: raw.mime, data_base64: raw.data_base64 };
    }
    case "list":
      return has() ? { action: "list" } : null;
    case "get":
    case "delete":
      return has("ticket_no") && no ? { action: raw.action, ticket_no: no } : null;
    case "reply":
    case "reopen":
      if (!has("ticket_no", "message_ref", "body") || !no) return null;
      if (typeof raw.message_ref !== "string" || !UUID.test(raw.message_ref)) return null;
      if (!text(raw.body, MESSAGE_CHARS.min, MESSAGE_CHARS.max)) return null;
      return { action: raw.action, ticket_no: no, message_ref: raw.message_ref, body: raw.body };
    default:
      return null;
  }
}

/** The decoded image, or why it is refused. The magic bytes must match the stated type. */
export function decodeImage(data: string, mime: "image/png" | "image/jpeg"): Uint8Array<ArrayBuffer> | "size" | "bad_request" {
  if (!data.length || data.length % 4 !== 0 || !/^[A-Za-z0-9+/]*={0,2}$/.test(data)) return "bad_request";
  const length = (data.length / 4) * 3 - (data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0);
  if (length > MAX_IMAGE) return "size";
  if (length < 1) return "bad_request";
  const raw = atob(data);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const magic = mime === "image/png" ? [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a] : [0xff, 0xd8, 0xff];
  return magic.every((b, i) => bytes[i] === b) ? bytes : "bad_request";
}
