# Supabase-only source (alpha)

This folder holds what runs in the Kohbor Supabase project (ref `wmmvawvfnwdfzxvumlfc`) that is not part of the broker. It is a copy of live state, taken on 2026-11-22. Each SQL file matches the statements recorded in `supabase_migrations.schema_migrations` for its version, checked by SHA-256. The function source was checked against the deployed `alpha-download` function the same way.

| Path | Live name | What it does |
|---|---|---|
| `sql/20261122040048_supabase_close_data_api.sql` | migration `supabase_close_data_api` | RLS on all 14 broker tables, with no policies. Revokes every anon/authenticated table grant, including default privileges. |
| `sql/20261122050920_alpha_invites.sql` | migration `alpha_invites` | The invite-code table. It stores only SHA-256 hashes of codes. RLS on, no client grants. |
| `sql/20261122050945_alpha_invite_functions.sql` | migration `alpha_invite_functions` | `redeem_alpha_invite` and `refund_alpha_invite`. Only `service_role` can execute them. |
| `sql/20261126102344_alpha_waitlist.sql` | migration `alpha_waitlist` | `alpha_waitlist` (one row per Google user who joined the test queue) and `alpha_download_links` (SHA-256 hashes of shared download-link keys, revocable, download count). Functions `join_alpha_waitlist` and `use_alpha_download_link`, `service_role` only. RLS on, no client grants. |
| `sql/20261126133502_alpha_admin.sql` | migration `alpha_admin` | `alpha_admins` (the user ids allowed to manage the queue; filled in Supabase, not in the repo) and `alpha_admin_check`, `alpha_admin_queue`, `alpha_admin_set_invited`, `alpha_admin_links`. Each function raises `forbidden` for a caller not in `alpha_admins`. `service_role` only. RLS on, no client grants. |
| `sql/20261126140813_alpha_invite_mail.sql` | migration `alpha_invite_mail` | Adds `user_id` to `alpha_download_links` (personal links), the one-row `alpha_invite_template`, and `alpha_admin_get_template`, `alpha_admin_set_template`, `alpha_admin_recipients`, `alpha_admin_issue_link` (a new personal link; revokes that person's older ones) and `alpha_admin_revoke_link`. Admin-checked, `service_role` only. RLS on, no client grants. |
| `functions/alpha-admin/index.ts`, `functions/_shared/mail.ts`, `functions/_shared/invite.ts` | Edge Function `alpha-admin` (deployed with `verify_jwt` on) | Back end of `apps/website/admin.html`: lists the queue and link counts, edits the email template, manages automatic-invite settings, marks people invited, and sends invites (a personal link each) through Gmail SMTP on port 465 with the secrets `KOHBOR_GMAIL_USER` and `KOHBOR_GMAIL_APP_PASSWORD`. Shared mail and credential helpers are in `_shared/`; `node --test --test-isolation=none supabase/functions/_shared/mail.test.mjs` checks SMTP against a fake server. |
| `sql/20261129120000_alpha_auto_invite.sql` | migration `alpha_auto_invite` (listed as applied, version 20261129110401, checked 2026-12-23) | Adds the default-off automatic-invite settings and protected RPCs, creates a random run token in Vault, and schedules the `alpha-auto-invite` Edge Function hourly at minute 7. |
| `functions/alpha-auto-invite/index.ts`, `functions/alpha-auto-invite/run.mjs` | Edge Function `alpha-auto-invite` (deployed with `verify_jwt` off) | Cron-only runner. Checks the Vault token, selects the oldest waiting people within the rolling 24-hour cap, sends the stored template through Gmail SMTP, revokes a link after a failed send, and records run counts. `node --test --test-isolation=none supabase/functions/alpha-auto-invite/run.test.mjs` covers its batch loop with fake database and mail objects. |
| `functions/alpha-waitlist/index.ts` | Edge Function `alpha-waitlist` (deployed with `verify_jwt` on) | Takes the signed-in user from the verified token and puts them in the queue; returns their place. |
| `functions/alpha-download/index.ts` | Edge Function `alpha-download` (deployed with `verify_jwt` off) | The download gate described in [ALPHA-LAUNCH](../docs/design/ALPHA-LAUNCH.md). |
| `sql/20261222120000_measure_health.sql` | migration `measure_health`, applied 2026-12-22 as live version 20261222080555 on the owner's order (the file's own header comment still says "NOT applied": it predates the apply and is left as it is, because this file must keep matching the recorded statements) | Schema `measure` for P-HEALTH (MEASURE-001 to MEASURE-003): `health_consent`, `health_events` (closed field list, no account id, no IP column), `read_log`, and `record_health_consent`, `ingest_health_event`, `delete_health`, `read_health_events` (logs every read). `service_role` only. RLS on, no client grants. Not run against any database yet. |
| `sql/20261223000000_measure_health_delete_counters.sql` | migration `measure_health_delete_counters`, applied 2026-12-23 as live version 20261222194030 on the owner's order (the file's own header still says "NOT applied": left as is, because the file must keep matching the recorded statements) | Replaces `measure.delete_health` so a delete-revoke also removes that installation's `daily_counters` rows (MEASURE-003). Service-wide totals are kept. |
| `functions/measure-health/index.ts`, `validate.ts`, `validate.test.mjs` | Edge Function `measure-health` (v3 deployed 2026-12-23 with `verify_jwt` off, on the owner's order) | Receives one P-HEALTH event, consent change or delete, validates it against the closed list in `docs/data/measure-health-events.json`, then calls the `measure` functions. Logs nothing. `node --test --test-isolation=none supabase/functions/measure-health/validate.test.mjs` checks the validator against the spec file. |
| `sql/20261222122721_kohbor_login.sql` | migration (applied 2026-12-22 as version 20261222122721) | `kohbor_login` (account name per user) and `kohbor_login_attempts` (keyed hashes, for throttling), the functions `kohbor_login_begin` and `kohbor_name_check_begin` (`service_role` only), and the Before User Created hook `kohbor_before_user_created`, which refuses any account not created through Google. RLS on, no client grants. Checked on the live project 2026-12-22 (RLS, no client grants, the hook's two answers, the 5-failure limit; rolled back). |
| `functions/kohbor-login/` | Edge Function `kohbor-login` (deployed 2026-12-22, `verify_jwt` off) | Sign-in by account name and password for the desktop app, in two steps: the website's `login.html` (opened by the app with `port`, `lang`, `state` and `challenge`) sends the password and gets a 60-second sealed code; the app sends the code with its verifier and gets the tokens and `user_metadata`. An unknown name and a wrong password get the same answer. Logs nothing. Needs no secret; `KOHBOR_SECRET_KEY` (an `sb_secret_` key) lets the auth service see the player's IP. `node --test --test-isolation=none supabase/functions/kohbor-login/login.test.mjs` covers this function, `kohbor-account` and `_shared/session.ts` with fakes. |
| `functions/kohbor-account/` | Edge Function `kohbor-account` (deployed 2026-12-22, `verify_jwt` on) | The website's account step: reads or sets the account name and password. Accepts only a Google sign-in made in the last 10 minutes. |
| `sql/20261224000000_kohbor_devices.sql` | NOT applied | `kohbor_devices` (label, platform, app version, first and last seen, IP, country per session) with `kohbor_device_seen`, `kohbor_device_forget` and `kohbor_device_list` for the signed-in account and `kohbor_login_locations` (counts per country, `service_role` only), and `kohbor_devices_prune` (90 days, daily with `pg_cron`; unscheduled without it). Nothing is limited or revoked. The app side (`apps/desktop/src-tauri/src/account_devices.rs` and the card on the Account page) sends nothing until the player switches it on. It stores the IP, which the measurement consent draft and `DEC-MEASURE-HEALTH-20261221` do not allow today: apply only after the terms text and a decision record say so. `sql/tests/kohbor_devices.test.sql` passed on a throwaway PostgreSQL 17 with a stand-in `auth` schema (2026-12-24). Whether the platform passes `cf-connecting-ip` and `cf-ipcountry` to the function is not verified. |
| `sql/20261224010000_measure_usage.sql`, `functions/measure-usage/` | NOT applied, NOT deployed | P-USAGE: consent and event tables in `measure` (no account id, no IP), daily caps sized for some hundreds of installations, logged read, a logged daily summary (`measure_usage_daily`) for the dashboard, delete and 12-month prune, and the receiving function. Needs the `measure_health` migrations first. `sql/tests/measure_usage.test.sql` passed on a throwaway PostgreSQL 17 (2026-12-24); `node --test --test-isolation=none supabase/functions/measure-usage/validate.test.mjs` passed. No decision record and no terms text is in force yet. |
| `tools/make-invite-codes.mjs` | none (offline tool) | Generates invite codes. See "Making invite codes" below. |

## Order and what is not here

The broker's own migrations 1-3 live in `services/kohbor-broker` and were applied first, as Supabase versions `20261122040010`, `20261122040028` and `20261122040033`. Apply them before the files above. The folder is deliberately named `sql/`, not `migrations/`, so the Supabase CLI does not mistake these three files for the full history.

Not in the repository, by design:
- **Invite codes and their hashes.** The rows were inserted as data, not as a migration. The plain codes exist only with the owner.
- **Secrets.** `GITHUB_RELEASES_TOKEN`, `GITHUB_RELEASES_REPO`, the Google client secret and the database password live only in the Supabase and GitHub dashboards. The function reads `SUPABASE_URL` and `SUPABASE_SERVICE_ROLE_KEY` from the Supabase runtime.
- **Supabase Auth configuration** (Google provider, the email provider (off until the steps below), redirect URLs). It is dashboard settings only. Its gap against ACCOUNT-002/005/007 is recorded as DEC-ALPHA-AUTH-DEVIATION.

## Kohbor account sign-in: order of going live

Each step needs the owner's order. State 2026-12-22: all six steps are done: the hook is on; Email is on with minimum length 10, "require current password" on, magic links and email OTP off, CAPTCHA unchanged; an email+password sign-up answered 403 and an OTP request 422; the website is deployed. Not done: the optional IP forwarding and `KOHBOR_SECRET_KEY`; leaked-password protection (needs a paid plan); the live check that `PUT /auth/v1/user` without the current password is refused (needs a password session); a full sign-in with a real account. (1) Apply `sql/20261222122721_kohbor_login.sql`. (2) Turn on the Before User Created hook with `public.kohbor_before_user_created` (Auth > Hooks). (3) Deploy `alpha-admin` again: its new version refuses password sessions, and it must be live before any password exists. (4) Deploy `kohbor-login` and `kohbor-account`. (5) Turn on the Email provider, set the minimum password length to 10, and keep CAPTCHA off for this flow. Also turn on the Auth setting that asks for the current password when a signed-in user changes it, and check with a password session that `PUT /auth/v1/user` with a new password alone is refused (the website sets passwords through `kohbor-account`, which the setting does not affect). Optional: enable IP forwarding (Auth > Rate Limits) and set `KOHBOR_SECRET_KEY`. (6) Check that signing up with an email and password is refused, then deploy the website. Rollback: turn the Email provider off.

## Automatic invites

The feature is off by default and the scheduled job sends nothing while it is off. To prepare Gmail, the owner enables 2-Step Verification on the Kohbor sending account, creates a Google App Password, then adds `KOHBOR_GMAIL_USER` (the sending address) and `KOHBOR_GMAIL_APP_PASSWORD` (the App Password) under Supabase Dashboard → Edge Functions → Secrets. The password is not stored in this repository.

After the migration is applied and the Edge Function is deployed with `verify_jwt` off, sign in to `apps/website/admin.html`, set the daily cap (1–400), and turn on **Automatic invites**. The queue is checked every 5 minutes (owner, 2026-12-23; `sql/20261223091038_alpha_auto_invite_every_5_minutes.sql`, listed as applied, version 20261223091038; it was hourly at minute 7 before); the rolling 24-hour cap counts every automatic personal link issued, including a link later revoked after a failed email. The admin card shows the last run time, sent and failed counts, and a short error code.

To stop scheduled invites, turn the switch off in the admin card. To remove the schedule entirely, run `select cron.unschedule('alpha-auto-invite');` in the Supabase SQL editor. The run token is generated in Postgres and kept in Vault; it is not returned to the admin page or included in Edge Function logs.

## Changing live state

A change to the live project should land here in the same change: add a new SQL file named after the version Supabase assigns, or update the function source. `services/kohbor-broker/scripts/check-supabase.mjs` checks the resulting lock-down read-only. Any new table in `public` must also be added to its allowlist, and the check must still require RLS on and no client grants.

## Making invite codes

`tools/make-invite-codes.mjs` runs offline. It never connects to a database and needs no secret.

```powershell
node supabase/tools/make-invite-codes.mjs --count 20 --out "$env:USERPROFILE\Documents\kohbor-invites-wave2.txt" --sql "$env:USERPROFILE\Documents\kohbor-invites-wave2.sql" --label "wave 2"
```

- `--out` gets the plain codes, one per line. They are credentials: give each code to one person and keep the file private.
- `--sql` gets an `INSERT` into `public.alpha_invites` that holds only the SHA-256 hashes. Without `--sql`, the `INSERT` is printed to stdout.
- Run the `INSERT` in the Supabase SQL editor. It is data, not a migration, so it does not belong in `sql/`.
- Both files must be new and outside the repository; the tool refuses otherwise.
- Optional flags:
  - `--max-downloads` (1-100, default 3) sets how many downloads one code allows;
  - `--expires` takes an ISO 8601 time with a zone;
  - `--label` takes 1-64 characters and is stored with each row.

Codes are `KB-XXXX-XXXX-XXXX`, using 12 random Crockford base32 symbols (60 bits). The tool copies the alphabet, normalization and hash from `functions/alpha-download/index.ts`. `tools/make-invite-codes.test.mjs` reads that file and fails if the two drift apart. Run it with `node --test supabase/tools/make-invite-codes.test.mjs`.

## P-HEALTH: status and what is still open

**Status 2026-12-22.** First apply: migration `measure_health` (live version 20261222080555) and `measure-health` v1. Row-level security is on and `anon` and `authenticated` have no privilege in schema `measure`, which stays closed to the Data API (`supabase_close_data_api`), so v1 could not write.

Applied later on 2026-12-22 on the owner's order: `sql/20261222150000_measure_health_caps_prune.sql` (daily caps in `measure.limits`, owner-tunable; 12-month prune scheduled as `measure-health-prune`) and `sql/20261222150100_measure_health_public_wrappers.sql` (option B below); their header comments still say "NOT applied" because the files must keep matching the recorded statements. `measure-health` v2 (HTTP 429 on a cap, with `Retry-After`) is deployed. A smoke test with a test installation id gave 400, 409, 200 and, after delete, 409 again. No native app run yet (TP-20 NOT_RUN). A delete is never capped; a revoke for an existing consent is never capped.

**2026-12-23.** `measure-health` v3 deployed on the owner's order ("deploy function") from commit e718dc0f (PR 371, not merged at deploy time): the GSI and update failure reason codes were added to the closed list. A check with an all-zero installation id gave 409 `consent_missing` for a new code and 400 for an unlisted one; neither writes a row.

How the function reaches `measure` while the Data API stays closed (decision for the owner; the PR recommends B):
- **A. Direct database connection** from the function (`SUPABASE_DB_URL` and a Postgres driver). No setting changes and no wrapper, but a new npm dependency and one database connection per invocation, and the function holds a database-role credential rather than the API key.
- **B. Wrappers in `public`** (`public.measure_health_event`, `measure_health_consent`, `measure_health_delete`), executable by `service_role` only, called through supabase-js as the alpha functions are. The Data API setting is unchanged, `measure` stays closed, `check-supabase.mjs` still passes (no `anon` or `authenticated` execute). Cost: three extra functions in `public`.
- **C. Expose `measure`** under Dashboard, API, Exposed schemas. One project setting changes, which the owner makes; the schema's lock-down then rests on grants alone, and `EXPOSED_SCHEMAS` in `services/kohbor-broker/scripts/check-supabase.mjs` must list it.

Still not built, and each must exist before invitees send data: the aggregate job behind "then aggregates only" (the prune deletes raw rows and builds no aggregate); and a logged read path for the SQL editor (reads there are not logged). The consent text must not say otherwise.

`sql/20261223095625_alpha_download_events.sql` (download history for the admin dashboard) applied 2026-12-23 and checked in a rolled-back transaction; `alpha-admin` version 8 adds the `stats` action.

`sql/20261223101859_alpha_sent_from.sql` (sender mailbox per invitation) with its changes to `alpha-admin` and `alpha-auto-invite` was applied and deployed 2026-12-23 (`alpha-admin` version 9, `alpha-auto-invite` version 3); the 10:25 UTC scheduled run answered 200.

`sql/20261223104440_alpha_auto_invite_timeout.sql` raises the invite job's wait from pg_net's 5 s to 60 s; applied 2026-12-23.
