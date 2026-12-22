// Kohbor account sign-in. POST {login, password} -> {access_token, refresh_token, expires_in, user}.
// Deploy with verify_jwt off (the caller has no session yet). NOT deployed; needs the owner's order.
// Never logs the name, the password, a token, an email or an address.
// Secrets: KOHBOR_SECRET_KEY (an sb_secret_ key) lets the auth server rate-limit by the player's
// address instead of this function's; IP address forwarding must be on in Auth > Rate Limits.
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { handleLogin } from "./handler.ts";

const URL_ = Deno.env.get("SUPABASE_URL")!;
const SERVICE = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!;
const ANON = Deno.env.get("SUPABASE_ANON_KEY")!;
const SECRET = Deno.env.get("KOHBOR_SECRET_KEY") ?? "";

async function keyed(value: string): Promise<string> {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(SERVICE), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(value));
  return Array.from(new Uint8Array(mac), (b) => b.toString(16).padStart(2, "0")).join("");
}

// The platform edge sets cf-connecting-ip; the first x-forwarded-for entry is the fallback.
// To verify on the deployed function: a caller must not be able to choose this value.
function clientIp(req: Request): string {
  return (req.headers.get("cf-connecting-ip") ?? req.headers.get("x-forwarded-for")?.split(",")[0] ?? "").trim();
}

function reply(status: number, body: unknown) {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json", "Cache-Control": "no-store" } });
}

Deno.serve(async (req: Request) => {
  if (req.method !== "POST") return reply(405, { error: "method" });
  let input: unknown;
  try { input = await req.json(); } catch { return reply(400, { error: "bad_request" }); }

  const db = createClient(URL_, SERVICE, { auth: { persistSession: false } });
  try {
    const answer = await handleLogin(input, clientIp(req), {
      async begin(name, ip) {
        const { data, error } = await db.rpc("kohbor_login_begin", { p_name_hash: await keyed(name), p_ip_hash: await keyed(ip) });
        if (error) throw new Error("throttle");
        return typeof data === "number" ? data : null;
      },
      async succeeded(attempt) {
        const { error } = await db.from("kohbor_login_attempts").update({ ok: true }).eq("id", attempt);
        if (error) throw new Error("throttle");
      },
      async discard(attempt) {
        await db.from("kohbor_login_attempts").delete().eq("id", attempt);
      },
      async findEmail(name) {
        const { data, error } = await db.from("kohbor_login").select("user_id").eq("login_name", name).maybeSingle();
        if (error) throw new Error("lookup");
        if (!data) return null;
        const who = await db.auth.admin.getUserById(data.user_id);
        if (who.error) throw new Error("lookup");
        return who.data.user?.email ?? null;
      },
      async grant(email, password, ip) {
        const headers: Record<string, string> = { "Content-Type": "application/json", apikey: SECRET || ANON };
        if (SECRET && ip) headers["Sb-Forwarded-For"] = ip;
        const r = await fetch(`${URL_}/auth/v1/token?grant_type=password`, { method: "POST", headers, body: JSON.stringify({ email, password }) });
        return { status: r.status, body: await r.json().catch(() => null) };
      },
    });
    return reply(answer.status, answer.body);
  } catch {
    return reply(503, { error: "unavailable" });
  }
});
