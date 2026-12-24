// Cron-only support ticket prune. Deploy with verify_jwt off, only on the owner's order; the Vault token is the
// credential. Logs nothing. No CORS.
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { supportDeps } from "../_shared/support.ts";
import { runPrune } from "./run.ts";

function reply(status: number, body: unknown) {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json", "Cache-Control": "no-store" } });
}

Deno.serve(async (req: Request) => {
  if (req.method !== "POST") return reply(405, { error: "method" });
  const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, { auth: { persistSession: false } });
  const deps = supportDeps(db);
  try {
    if ((await deps.rpc("support_prune_check_token", { p_token: req.headers.get("x-support-prune-token") })) !== true) {
      return reply(401, { error: "token" });
    }
    return reply(200, await runPrune(deps));
  } catch {
    return reply(503, { error: "unavailable" });
  }
});
