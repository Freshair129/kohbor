// Kohbor account step of the website. POST with the caller's Supabase Auth access token and
// {action:"get"|"check"|"set", login?, password?}. Deploy with verify_jwt on. NOT deployed; needs the
// owner's order. Never logs the token, the password, the name, the email or the user id.
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { googleSignInTime } from "../_shared/session.ts";
import { handleAccount } from "./handler.ts";

const ALLOWED_ORIGIN = /^https:\/\/(kohbor-site-prototype\.vercel\.app|kohbor-site-prototype-[a-z0-9]+-pornpons-projects\.vercel\.app)$/;

// The throttle table holds keyed hashes only.
async function keyed(secret: string, value: string): Promise<string> {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(value));
  return Array.from(new Uint8Array(mac), (b) => b.toString(16).padStart(2, "0")).join("");
}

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
  let input: unknown;
  try { input = await req.json(); } catch { return reply(400, { error: "bad_request" }, origin); }

  const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, { auth: { persistSession: false } });
  const { data: who, error: authError } = await db.auth.getUser(token);
  if (authError || !who?.user?.id) return reply(401, { error: "signin" }, origin);

  try {
    const answer = await handleAccount(input, { userId: who.user.id, googleSignInAt: googleSignInTime(token), now: Math.floor(Date.now() / 1000) }, {
      async currentName(userId) {
        const { data, error } = await db.from("kohbor_login").select("login_name").eq("user_id", userId).maybeSingle();
        if (error) throw new Error("read");
        return data?.login_name ?? null;
      },
      async checkAllowed(userId) {
        const { data, error } = await db.rpc("kohbor_name_check_begin", { p_user_hash: await keyed(Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, userId) });
        if (error) throw new Error("throttle");
        return data === true;
      },
      async nameTaken(name) {
        const { data, error } = await db.from("kohbor_login").select("user_id").eq("login_name", name).maybeSingle();
        if (error) throw new Error("read");
        return data !== null;
      },
      async claimName(userId, name) {
        const { error } = await db.from("kohbor_login").insert({ user_id: userId, login_name: name });
        if (error?.code === "23505") return "taken";
        if (error) throw new Error("write");
        return "ok";
      },
      async setPassword(userId, password) {
        const { error } = await db.auth.admin.updateUserById(userId, { password });
        if (error?.status === 422) return "weak";
        if (error) throw new Error("password");
        return "ok";
      },
    });
    return reply(answer.status, answer.body, origin);
  } catch {
    return reply(503, { error: "unavailable" }, origin);
  }
});
