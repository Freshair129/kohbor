// The reporter requests after the token was verified. Database and storage are passed in, so this is tested
// without Deno. Logs nothing.
import { MAX_ATTACH_BODY, MAX_BODY, decodeImage, parseRequest } from "./validate.ts";
import { secondsToNextUtcDay } from "../measure-health/status.ts";

export type Answer = { status: number; body: Record<string, unknown>; headers: Record<string, string> };

export type Deps = {
  /** A database function call; throws when it fails. */
  rpc(name: string, args: Record<string, unknown>): Promise<unknown>;
  upload(path: string, bytes: Uint8Array<ArrayBuffer>, mime: string): Promise<boolean>;
  remove(paths: string[]): Promise<boolean>;
};

const STATUS: Record<string, number> = { bad_request: 400, not_found: 404, conflict: 409, too_late: 409, deleted: 409, limit: 429 };

export const answer = (status: number, body: Record<string, unknown>, headers: Record<string, string> = {}): Answer => ({ status, body, headers });
const failed = (error: string, status: number) => answer(status, { error });

async function sha256Hex(bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

/** Removes objects at once; what is left stays in support.orphans for the daily prune. */
export async function removeObjects(deps: Deps, paths: unknown): Promise<void> {
  if (!Array.isArray(paths) || !paths.length) return;
  try {
    if (await deps.remove(paths as string[])) await deps.rpc("support_orphans_done", { p_paths: paths });
  } catch { /* the prune retries */ }
}

export async function handle(userId: string, body: string, bytes: number, deps: Deps): Promise<Answer> {
  if (bytes > MAX_ATTACH_BODY) return failed("size", 413);
  let raw: unknown;
  try { raw = JSON.parse(body); } catch { return failed(bytes > MAX_BODY ? "size" : "bad_request", bytes > MAX_BODY ? 413 : 400); }
  if (bytes > MAX_BODY && (raw as { action?: unknown } | null)?.action !== "attach") return failed("size", 413);
  const request = parseRequest(raw);
  if (!request) return failed("bad_request", 400);

  try {
    if ((await deps.rpc("support_allowed", { p_user: userId })) !== true) return failed("not_invited", 403);

    // Database functions answer {status, ...}; anything but "ok" is an error name.
    const run = async (name: string, args: Record<string, unknown>) => {
      const r = (await deps.rpc(name, args)) as Record<string, unknown> | null;
      if (r?.status === "ok") {
        const { status: _status, ...rest } = r;
        return { ok: rest, refused: null };
      }
      const error = typeof r?.status === "string" && Object.hasOwn(STATUS, r.status) ? r.status : null;
      if (!error) return { ok: null, refused: failed("unavailable", 503) };
      const headers: Record<string, string> = error === "limit" ? { "Retry-After": String(secondsToNextUtcDay(Date.now())) } : {};
      return { ok: null, refused: answer(STATUS[error], { error }, headers) };
    };

    switch (request.action) {
      case "create": {
        const t = request.ticket;
        // The server's own hash: same reference and same content is a retry of the same ticket.
        const content = JSON.stringify([t.report_ref, t.type, t.area, t.title, t.body, t.app_version, t.locale, t.consent_version, request.diagnostics]);
        const r = await run("support_create", {
          p_user: userId, p_consent: t.consent_version, p_ref: t.report_ref, p_sha: await sha256Hex(new TextEncoder().encode(content)),
          p_type: t.type, p_area: t.area, p_title: t.title, p_body: t.body, p_app_version: t.app_version, p_locale: t.locale,
          p_diagnostics: request.diagnostics,
        });
        return r.refused ?? answer(200, r.ok!);
      }
      case "attach": {
        const image = decodeImage(request.data_base64, request.mime);
        if (typeof image === "string") return failed(image, image === "size" ? 413 : 400);
        const r = await run("support_attach_reserve", {
          p_user: userId, p_no: request.ticket_no, p_position: request.position, p_mime: request.mime,
          p_bytes: image.length, p_sha: await sha256Hex(image),
        });
        if (r.refused) return r.refused;
        // The same image is already in the bucket.
        if (r.ok!.confirmed === true) return answer(200, { ok: true });
        const path = r.ok!.path as string;
        if (!(await deps.upload(path, image, request.mime))) {
          if (r.ok!.reserved === true) await deps.rpc("support_attach_abort", { p_path: path });
          return failed("unavailable", 503);
        }
        // The ticket may have been deleted during the upload, or the database may not answer.
        let confirmed: unknown = null;
        try { confirmed = await deps.rpc("support_attach_confirm", { p_path: path }); } catch { /* handled below */ }
        if (confirmed !== true) {
          // Record first, so a failed removal is retried by the prune. Then free the position.
          try { await deps.rpc("support_orphan_add", { p_path: path }); } catch { /* the prune's sweep finds it */ }
          try { await deps.rpc("support_attach_abort", { p_path: path }); } catch { /* a retry uploads again */ }
          await removeObjects(deps, [path]);
          return confirmed === false ? failed("not_found", 404) : failed("unavailable", 503);
        }
        return answer(200, { ok: true });
      }
      case "list": {
        const r = await run("support_list", { p_user: userId });
        return r.refused ?? answer(200, r.ok!);
      }
      case "get": {
        const r = await run("support_get", { p_user: userId, p_no: request.ticket_no });
        return r.refused ?? answer(200, r.ok!);
      }
      case "reply":
      case "reopen": {
        const r = await run("support_reply", {
          p_user: userId, p_no: request.ticket_no, p_ref: request.message_ref, p_body: request.body, p_reopen: request.action === "reopen",
        });
        return r.refused ?? answer(200, { ok: true });
      }
      case "delete": {
        const r = await run("support_delete", { p_user: userId, p_no: request.ticket_no });
        if (r.refused) return r.refused;
        await removeObjects(deps, r.ok!.paths);
        return answer(200, { ok: true });
      }
    }
  } catch {
    return failed("unavailable", 503);
  }
}
