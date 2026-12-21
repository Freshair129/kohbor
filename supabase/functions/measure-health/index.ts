// Kohbor P-HEALTH receiver (MEASURE-001 to MEASURE-003; DEC-MEASURE-HEALTH-20261221). NOT DEPLOYED.
// POST one JSON body: an event, {"kind":"consent",...} or {"kind":"delete",...}. Deploy with verify_jwt off: the app has
// no account here and the installation_id is the only key. Every body is checked against the closed list in
// validate.ts before it reaches the database; an unknown field rejects the whole request.
// Never reads, stores or logs the request IP, headers, body or installation_id: it logs nothing. The hosting provider
// keeps the request IP in its own platform logs regardless; the consent text says so (MEASURE-001).
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { parseRequest } from "./validate.ts";

const JSON_HEADERS = { "Content-Type": "application/json", "Cache-Control": "no-store" };
const MAX_BODY = 4096;

function reply(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: JSON_HEADERS });
}

Deno.serve(async (req: Request) => {
  if (req.method !== "POST") return reply(405, { error: "method" });
  const text = await req.text();
  if (text.length > MAX_BODY) return reply(413, { error: "size" });
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return reply(400, { error: "invalid" });
  }
  const p = parseRequest(raw);
  if (!p) return reply(400, { error: "invalid" });

  const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, {
    auth: { persistSession: false },
    db: { schema: "measure" },
  });
  if (p.kind === "consent") {
    const { error } = await db.rpc("record_health_consent", { p_id: p.installation_id, p_state: p.state, p_version: p.consent_version });
    return error ? reply(503, { error: "unavailable" }) : reply(200, { ok: true });
  }
  if (p.kind === "delete") {
    const { error } = await db.rpc("delete_health", { p_id: p.installation_id });
    return error ? reply(503, { error: "unavailable" }) : reply(200, { ok: true });
  }
  const { error } = await db.rpc("ingest_health_event", {
    p_id: p.installation_id, p_event: p.event, p_time: p.time, p_version: p.consent_version, p_context: p.context, p_data: p.data,
  });
  if (error) return error.message?.includes("consent_missing") ? reply(409, { error: "consent_missing" }) : reply(503, { error: "unavailable" });
  return reply(200, { ok: true });
});
