// Cron-only alpha invite runner. Deploy with verify_jwt off; the Vault token is the credential.
// Never logs emails, names, links, keys, passwords or tokens. No CORS is enabled.
import { createClient } from "npm:@supabase/supabase-js@2.49.4";
import { ADDRESS, SmtpClient } from "../_shared/mail.ts";
import { handleAutoInvite } from "./run.mjs";

function mailAccount(): { user: string; pass: string } | null {
  const user = (Deno.env.get("KOHBOR_GMAIL_USER") ?? "").trim();
  const pass = (Deno.env.get("KOHBOR_GMAIL_APP_PASSWORD") ?? "").replace(/\s+/g, "");
  return ADDRESS.test(user) && pass ? { user, pass } : null;
}

async function openMail(account: { user: string; pass: string }): Promise<SmtpClient> {
  const conn = await Deno.connectTls({ hostname: "smtp.gmail.com", port: 465 });
  const client = new SmtpClient(conn);
  try { await client.login(account.user, account.pass); } catch (error) { await client.quit(); throw error; }
  return client;
}

Deno.serve(async (request: Request) => {
  const api = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, {
    auth: { persistSession: false },
  });

  const db = {
    async checkToken(token: string) {
      const { data, error } = await api.rpc("alpha_auto_invite_check_token", { p_token: token });
      return !error && data === true;
    },
    async getBatch() {
      const { data, error } = await api.rpc("alpha_auto_invite_batch");
      if (error) throw new Error("batch_failed");
      return data ?? [];
    },
    async getTemplate() {
      const { data, error } = await api.from("alpha_invite_template").select("subject, body").eq("id", 1).maybeSingle();
      if (error) throw new Error("template_failed");
      return data;
    },
    async issueLink(userId: string, linkHash: string) {
      const { data, error } = await api.rpc("alpha_auto_issue_link", { p_user: userId, p_link_hash: linkHash });
      if (error) throw new Error("link_issue_failed");
      return data?.[0]?.id ?? null;
    },
    async revokeLink(linkId: number) {
      const { error } = await api.rpc("alpha_auto_revoke_link", { p_link_id: linkId });
      if (error) throw new Error("link_revoke_failed");
    },
    async setInvited(userId: string) {
      const { data, error } = await api.rpc("alpha_auto_set_invited", { p_user: userId });
      if (error || !Array.isArray(data)) throw new Error("mark_invited_failed");
      // No row: the person is already marked, for example by an earlier try whose answer was lost.
      // Record the sender. The mail has gone, so a failure here is ignored.
      const from = mailAccount()?.user;
      if (from) await api.rpc("alpha_mark_sent_from", { p_user: userId, p_from: from });
    },
    async recordRun(sent: number, failed: number, lastError: string | null) {
      const { error } = await api.rpc("alpha_auto_record_run", { p_sent: sent, p_failed: failed, p_error: lastError });
      if (error) throw new Error("record_run_failed");
    },
  };

  return handleAutoInvite(request, { db, getMailAccount: mailAccount, openMail });
});
