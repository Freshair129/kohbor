// Kohbor P-USAGE receiver. POST one JSON body: an event, {"kind":"consent",...} or {"kind":"delete",...}. Deploy with
// verify_jwt off, only on the owner's order. No account: the installation_id is the only key. Every body is checked
// against the closed list in validate.ts. Never reads, stores or logs the request IP, headers, body or id.
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { parseRequest } from "./validate.ts";
import { answerFor } from "../measure-health/status.ts";

const JSON_HEADERS = { "Content-Type": "application/json", "Cache-Control": "no-store" };
const MAX_BODY = 8192;

function reply(status: number, body: unknown, extra: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), { status, headers: { ...JSON_HEADERS, ...extra } });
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
  });
  let outcome: unknown;
  let error: unknown;
  if (p.kind === "consent") {
    ({ data: outcome, error } = await db.rpc("measure_usage_consent", { p_id: p.installation_id, p_state: p.state, p_version: p.consent_version }));
  } else if (p.kind === "delete") {
    ({ error } = await db.rpc("measure_usage_delete", { p_id: p.installation_id }));
    outcome = "ok";
  } else {
    ({ data: outcome, error } = await db.rpc("measure_usage_event", {
      p_id: p.installation_id, p_event: p.event, p_time: p.time, p_version: p.consent_version, p_context: p.context, p_data: p.data,
    }));
  }
  const a = error ? answerFor(null, Date.now()) : answerFor(outcome, Date.now());
  return reply(a.status, a.body, a.headers);
});
