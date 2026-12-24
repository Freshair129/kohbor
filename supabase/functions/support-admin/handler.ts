// The admin requests after the token was verified. The database functions refuse anyone not in alpha_admins
// (SQLSTATE 42501). Passed-in database and storage, so this is tested without Deno. Logs nothing.
import { exact, isObj, text, TICKET_NO, UUID, SPEC, MESSAGE_CHARS } from "../support-ticket/validate.ts";
import { answer, removeObjects, type Answer, type Deps } from "../support-ticket/handler.ts";

export type AdminDeps = Deps & { sign(path: string): Promise<string | null> };

const STATUSES = ["new", "triaged", "in_progress", "waiting_reporter", "fix_ready", "closed"];
const REASONS = ["fixed", "answered", "declined", "duplicate", "cannot_reproduce", "no_reply"];
const DOMAIN = /^[a-z][a-z-]{1,31}$/;
const SEVERITIES = ["S1", "S2", "S3", "S4"];
const PRIORITIES = ["P0", "P1", "P2", "P3"];

const oneOf = (list: readonly string[]) => (v: unknown) => typeof v === "string" && list.includes(v);
const match = (re: RegExp) => (v: unknown) => typeof v === "string" && re.test(v);
const orNull = (check: (v: unknown) => boolean) => (v: unknown) => v === null || check(v);

// Each field `update` may carry. Null clears; status cannot be cleared.
const PATCH: Record<string, (v: unknown) => boolean> = {
  status: oneOf(STATUSES),
  close_reason: orNull(oneOf(REASONS)),
  domain: orNull(match(DOMAIN)),
  severity: orNull(oneOf(SEVERITIES)),
  priority: orNull(oneOf(PRIORITIES)),
  assignee: orNull(match(UUID)),
  restricted: (v) => typeof v === "boolean",
  fixed_in: orNull((v) => text(v, 1, 40)),
  duplicate_of: orNull(match(TICKET_NO)),
};

const FILTERS: Record<string, (v: unknown) => boolean> = {
  status: oneOf(STATUSES),
  domain: match(DOMAIN), // "none" asks for tickets without a domain
  type: oneOf(SPEC.types),
  severity: oneOf(SEVERITIES),
  unassigned: (v) => typeof v === "boolean",
};

const bad = () => answer(400, { error: "bad_request" });

export async function handleAdmin(admin: string, raw: unknown, deps: AdminDeps): Promise<Answer> {
  if (!isObj(raw)) return bad();
  const { action, ...rest } = raw;
  const no = () => (typeof rest.ticket_no === "string" && TICKET_NO.test(rest.ticket_no) ? rest.ticket_no : null);

  const run = async (name: string, args: Record<string, unknown>, then: (r: Record<string, unknown>) => Promise<Answer> | Answer) => {
    const r = (await deps.rpc(name, args)) as Record<string, unknown> | null;
    switch (r?.status) {
      case "ok": {
        const { status: _status, ...data } = r;
        return await then(data);
      }
      case "not_found": return answer(404, { error: "not_found" });
      case "bad_request": return bad();
      case "conflict": return answer(409, typeof r.reason === "string" ? { error: "conflict", reason: r.reason } : { error: "conflict" });
      default: return answer(503, { error: "unavailable" });
    }
  };

  try {
    switch (action) {
      case "list": {
        if (!Object.entries(rest).every(([k, v]) => Object.hasOwn(FILTERS, k) && FILTERS[k](v))) return bad();
        return await run("support_admin_list", {
          p_admin: admin, p_status: rest.status ?? null, p_domain: rest.domain ?? null, p_type: rest.type ?? null,
          p_severity: rest.severity ?? null, p_unassigned: rest.unassigned ?? false,
        }, (r) => answer(200, r));
      }
      case "get":
        if (!exact(rest, ["ticket_no"]) || !no()) return bad();
        return await run("support_admin_get", { p_admin: admin, p_no: no() }, (r) => answer(200, r));
      case "image": {
        const p = rest.position;
        if (!exact(rest, ["ticket_no", "position"]) || !no() || (p !== 1 && p !== 2 && p !== 3)) return bad();
        return await run("support_admin_image", { p_admin: admin, p_no: no(), p_position: p }, async (r) => {
          const url = await deps.sign(r.path as string);
          return url ? answer(200, { url }) : answer(503, { error: "unavailable" });
        });
      }
      case "update": {
        const { ticket_no: _no, ...patch } = rest;
        const entries = Object.entries(patch);
        if (!no() || !entries.length || !entries.every(([k, v]) => Object.hasOwn(PATCH, k) && PATCH[k](v))) return bad();
        return await run("support_admin_update", { p_admin: admin, p_no: no(), p_patch: patch }, () => answer(200, { ok: true }));
      }
      case "reply":
        if (!exact(rest, ["ticket_no", "body", "visibility"]) || !no() || (rest.visibility !== "public" && rest.visibility !== "internal")) return bad();
        if (!text(rest.body, MESSAGE_CHARS.min, MESSAGE_CHARS.max)) return bad();
        return await run("support_admin_reply", { p_admin: admin, p_no: no(), p_body: rest.body, p_visibility: rest.visibility }, () => answer(200, { ok: true }));
      case "delete":
        if (!exact(rest, ["ticket_no"]) || !no()) return bad();
        return await run("support_admin_delete", { p_admin: admin, p_no: no() }, async (r) => {
          await removeObjects(deps, r.paths);
          return answer(200, { ok: true });
        });
      case "delete_user":
        if (!exact(rest, ["user"]) || typeof rest.user !== "string" || !UUID.test(rest.user)) return bad();
        return await run("support_admin_delete_user", { p_admin: admin, p_user: rest.user }, async (r) => {
          await removeObjects(deps, r.paths);
          return answer(200, { ok: true, deleted: r.deleted });
        });
      default:
        return bad();
    }
  } catch (e) {
    return (e as { code?: string })?.code === "42501" ? answer(403, { error: "forbidden" }) : answer(503, { error: "unavailable" });
  }
}
