// Kohbor support tickets, admin side. Back end of the tickets tab of apps/website/admin.html. Deploy with
// verify_jwt on, only on the owner's order. Same origin list, Google-session rule and alpha_admin_check as
// alpha-admin. Never logs the token, the body, ids or e-mail addresses.
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { googleSignInTime } from "../_shared/session.ts";
import { readLimited, supportDeps } from "../_shared/support.ts";
import { handleAdmin } from "./handler.ts";

const ALLOWED_ORIGIN = /^https:\/\/(kohbor-site-prototype\.vercel\.app|kohbor-site-prototype-[a-z0-9]+-pornpons-projects\.vercel\.app)$/;

function cors(origin: string | null): Record<string, string> {
  const h: Record<string, string> = { "Vary": "Origin", "Content-Type": "application/json", "Cache-Control": "no-store" };
  if (origin && ALLOWED_ORIGIN.test(origin)) {
    h["Access-Control-Allow-Origin"] = origin;
    h["Access-Control-Allow-Methods"] = "POST, OPTIONS";
    h["Access-Control-Allow-Headers"] = "authorization, apikey, content-type";
  }
  return h;
}

function reply(status: number, body: unknown, origin: string | null) {
  return new Response(JSON.stringify(body), { status, headers: cors(origin) });
}

Deno.serve(async (req: Request) => {
  const origin = req.headers.get("origin");
  if (req.method === "OPTIONS") return new Response(null, { status: 204, headers: cors(origin) });
  if (req.method !== "POST") return reply(405, { error: "method" }, origin);
  const auth = req.headers.get("authorization") ?? "";
  const token = auth.startsWith("Bearer ") ? auth.slice(7) : "";
  if (!token) return reply(401, { error: "signin" }, origin);
  const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, { auth: { persistSession: false } });
  const { data: who, error } = await db.auth.getUser(token);
  if (error || !who?.user?.id) return reply(401, { error: "signin" }, origin);
  if (googleSignInTime(token) === null) return reply(401, { error: "signin" }, origin);

  const sent = await readLimited(req, 32 * 1024);
  if (!sent) return reply(413, { error: "size" }, origin);
  let body: unknown;
  try { body = JSON.parse(sent.text); } catch { return reply(400, { error: "bad_request" }, origin); }
  const a = await handleAdmin(who.user.id, body, supportDeps(db));
  return reply(a.status, a.body, origin);
});
