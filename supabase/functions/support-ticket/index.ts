// Kohbor P-SUPPORT, reporter side. POST with the caller's Supabase Auth access token and {action, ...}; the
// contract is design/tickets-20261224/B1-API.md. Deploy with verify_jwt on, only on the owner's order. The account
// comes only from the verified token. Never logs the token, body, user id, IP or image bytes. No CORS: the caller
// is the desktop host.
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { readLimited, supportDeps } from "../_shared/support.ts";
import { handle } from "./handler.ts";
import { MAX_ATTACH_BODY } from "./validate.ts";

function reply(status: number, body: unknown, extra: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json", "Cache-Control": "no-store", ...extra } });
}

Deno.serve(async (req: Request) => {
  if (req.method !== "POST") return reply(405, { error: "method" });
  const auth = req.headers.get("authorization") ?? "";
  const token = auth.startsWith("Bearer ") ? auth.slice(7) : "";
  if (!token) return reply(401, { error: "signin" });
  const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, { auth: { persistSession: false } });
  const { data: who, error } = await db.auth.getUser(token);
  if (error || !who?.user?.id) return reply(401, { error: "signin" });
  const sent = await readLimited(req, MAX_ATTACH_BODY);
  if (!sent) return reply(413, { error: "size" });
  const a = await handle(who.user.id, sent.text, sent.bytes, supportDeps(db));
  return reply(a.status, a.body, a.headers);
});
