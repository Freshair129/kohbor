---
title: "Alpha launch: release, front end and back end (as built 2026-11-22)"
doc_id: "ALPHA-LAUNCH"
status: draft
version: "0.1.0"
updated: "2026-12-23"
owner_role: "Engineering lead; product owner for the decisions it quotes"
approval_status: "not_approved"
authority: "Agent record of the closed-alpha release, front end and back end as built on 2026-11-22, quoting owner chat decisions verbatim (DEC-ALPHA-AUTH-DEVIATION, DEC-PRIVACY-LEGAL). DECISION-LOG and contracts/decisions.json govern the decisions; this record adds none and is not a legal or human security review."
---

# Alpha launch: release, front end and back end (as built 2026-11-22)

Status: describes what is deployed or being built on 2026-11-22 for the closed alpha. It records owner decisions made in chat that day and the agent's implementation. It is not legal review, not a security review by a human, and not a frozen design. Where it departs from [ACCOUNT-IDENTITY-REVIEW](ACCOUNT-IDENTITY-REVIEW.md), [ACCOUNT-DATABASE-DESIGN](ACCOUNT-DATABASE-DESIGN.md) or [BACKEND-STACK](BACKEND-STACK.md), this document describes the alpha as it runs, and the conflict is listed in section 6 for document control.

## 0. Current flow: sign-up, invitation, download, sign-in (checked against `main` on 2026-12-23)

**Read this section first.** Sections 1 to 8 are the dated record of 2026-11-22 to 2026-11-29 and are kept as written. Where they differ from this section (invite-code dialog, a one-page site, Google sign-in inside the desktop app, Email provider disabled, optional sign-in with guests), this section describes what the code does now. It was checked by reading source and listing the deployed functions and migrations; it is not a record of an end-to-end run.

```mermaid
flowchart TB
  subgraph WEB["Website (browser)"]
    direction LR
    A["1. Sign up with Google, join the queue"] --> B["2. Set account name and password"]
    B --> C["3. Invitation email with a personal link"]
    C --> D["4. Download the latest released installer"]
  end
  subgraph PC["User's PC"]
    E["5. Install, press Login with Kohbor"]
    F["6. login.html in the browser: name and password"]
    G["7. App exchanges the 60-second code for a session"]
    H["8. Use the app, offline for up to 30 days"]
    E --> F --> G --> H
  end
  D --> E
```

The numbers in the diagram are its own steps; the list below groups them differently. The invitation link controls step 4 only: sign-in does not check for an invitation. Step 6 happens in the browser, not in the app.

1. **Sign up** (`register.html`): the visitor ticks consent and signs in with Google (Supabase Auth, PKCE). `alpha-waitlist` adds them to the queue and returns their place. Signing in again shows the same place.
2. **Kohbor account** (same page, right after the queue ticket): the visitor sets an account name (`a-z`, `0-9`, `_`, 3 to 20 characters, fixed once chosen) and a password (at least 10 characters). `kohbor-account` accepts only a Google sign-in made in the last 10 minutes. To reset the password, sign in with Google on this page again. If the account service does not answer, the step stays hidden and the queue ticket still shows.
3. **Invitation**: an admin invites from `admin.html`, or the `alpha-auto-invite` job does, every 5 minutes since 2026-12-23 (off by default; section 8). The person receives a personal link `get.html#<key>` by email.
4. **Download** (`get.html`): `alpha-download` checks the link and returns a short-lived address of the installer in the latest non-pre-release GitHub release of `Freshair129/kohbor-releases`. The installer is in English (DEC-APP-LANGUAGE-20261223).
5. **Sign in** (desktop app built with `required-signin`, DEC-REQUIRED-SIGNIN-GATE-20261216): the app shows a small window with the logo and one button. The button opens `login.html` in the system browser. The password is typed there and never passes through the app. `kohbor-login` answers with a sealed code valid for 60 seconds; the browser hands it to the app on `127.0.0.1`; the app exchanges code and verifier for the session and stores the refresh token DPAPI-protected. The app waits up to 5 minutes. The browser is not opened during a match.
6. **After sign-in**: the app starts offline for 30 days from the last successful online refresh. The gate never locks during a match.

**Language.** Thai and English are separate views on the sign-up, download and sign-in pages. From 0.4.0-alpha.8 the app starts in English and sends its saved language to `login.html` as `lang`; earlier builds send none, and the page then uses the language last chosen on the site, or Thai.

**What the invitation controls.** The invitation link gates the download only. Sign-in does not check for an invitation: any Google account may register (DEC-REQUIRED-SIGNIN-GATE-20261216, clause 2), so a person who has the installer can create an account and use it.

**Sources:** `apps/website/js/register.js`, `get.js`, `login.js`; `supabase/functions/alpha-waitlist`, `alpha-download`, `kohbor-account`, `kohbor-login`; `apps/desktop/src-tauri/src/account_supabase.rs`, `account_gate.rs`; [change record draft 2026-12-22](../governance/records/2026-12-22-cr-kohbor-account-login.md) (its wording awaits the owner's read; `contracts/**` and the decision log do not yet record the Kohbor account change).

## 1. Owner decisions (2026-11-22, chat)

| Decision | Owner words (verbatim) | Consequence |
| --- | --- | --- |
| Use Supabase Auth with Google for alpha accounts | "Supabase Auth" (after being told it stores email and departs from the account design) | Supabase Auth holds the Google email, name and picture. The broker and keyed-hash design are not used for the alpha. |
| Sign-up and sign-in only in the app; the website is a landing page plus a gated download | "ทำระบบล็อกอินและก็ลงทะเบียนผ่านแอปไปเลยก็ได้จุดเดียวไม่ต้องมีฝั่งเว็บไซต์มีแค่เป็น landing page แล้วก็กลุ่มให้ดาวน์โหลด" | The website registration page that was live from about 12:00 to 13:00 was removed. |
| Download needs an invite code | "คนที่ดาวน์โหลดได้จะต้องมี invite code เท่านั้น" | Invite-code gate (section 3). |
| Installers in a private GitHub release repo | Answer "Private release repo" (the main repo is public) | `Freshair129/kohbor-releases` (private). |
| One code per person; the download gate is the only gate | Answers "One code per person", "Download gate only" | Each code allows 3 downloads; anyone with the app can sign in with Google. |
| Google OAuth client type for the app | "Desktop app"; consent screen "External", later published "In production" | See section 4. |

## 2. Release

1. The app session builds the Windows installer. This document does not cover the build.
2. The owner creates a GitHub Release in `Freshair129/kohbor-releases`, not marked pre-release, with one `.exe` or `.msi` asset. Signing and publishing are owner actions.
3. The download gate (section 3) always serves the latest non-pre-release release. Drafts and pre-releases are never served.
4. Not verified on 2026-11-22: an end-to-end download, because no release existed yet.

## 3. Front end: website (landing page and gated download)

- Hosting: Vercel project `kohbor-site-prototype`, production URL `https://kohbor-site-prototype.vercel.app`, source `apps/website/`. Pages: `index.html` only. `/register.html` returns 404 since the 13:00 deployment.
- The "Download for Windows" button opens a dialog (`js/download.js`, `css/download.css`) that asks for an invite code and POSTs it to the Supabase Edge Function `alpha-download`. On success the browser follows a short-lived GitHub asset link. No cookies, no analytics.
- Invite codes look like `KB-XXXX-XXXX-XXXX` (Crockford base 32, 60 random bits). Only their SHA-256 hashes are stored.
- Limit: the GitHub asset link is valid for a short time and is not bound to the person. Anyone who receives that link while it is valid can download.

## 4. Front end: desktop app (sign-in)

- Being built on branch `account/ui-registration` (claim `account__acc-ui-1`); not in the first alpha build, not reviewed, not committed on 2026-11-22.
- Flow: the app opens the system browser at Supabase `/auth/v1/authorize?provider=google` with PKCE S256 and `redirect_to=http://127.0.0.1:<ephemeral port>/callback`; a loopback listener accepts one callback with a code; the app exchanges it at `/auth/v1/token?grant_type=pkce` over WinHTTP; the access token stays in memory; the refresh token is stored DPAPI-protected in the app data directory. No browser hand-off during a live match. Guests keep every local feature.
- The app shows only the state, the display name and the picture. It contains only the Supabase publishable key, never a service-role key.

## 5. Back end: Supabase project `kohbor` (ref `wmmvawvfnwdfzxvumlfc`, region ap-northeast-1)

| Part | What it is | Where it is defined |
| --- | --- | --- |
| Auth | Google provider (Web application OAuth client in the Kohbor Google Cloud project), Email provider disabled. Redirect allow-list (read in the dashboard 2026-12-28): `https://kohbor-site-prototype.vercel.app/register.html` and `http://127.0.0.1:*/callback` for the app; other pages on the Site URL's own host are accepted too. The Vercel preview pattern was removed on 2026-12-28 on the owner's order: never list a host name with `*`, because someone else could register a matching name. | Supabase dashboard (owner) |
| `public.alpha_invites` | Invite-code hashes, use count (max 3), revoked flag, optional expiry, last use. RLS on, no grants to `anon` or `authenticated`. | Migration `alpha_invites`, applied through the Supabase MCP; source in `supabase/sql/20261122050920_alpha_invites.sql` |
| `redeem_alpha_invite`, `refund_alpha_invite` | Atomic use and refund of a code; executable only by `service_role`. | Migration `alpha_invite_functions`; source in `supabase/sql/20261122050945_alpha_invite_functions.sql` |
| Edge Function `alpha-download` | Checks the code, redeems it, asks the GitHub API for the latest release asset using secret `GITHUB_RELEASES_TOKEN` (fine-grained, Contents read-only, `kohbor-releases` only) and `GITHUB_RELEASES_REPO`, and returns the short-lived link; refunds the use if no asset is available. CORS only for the site and its previews. Never logs the code, token or link. | Deployed through the Supabase MCP; source in `supabase/functions/alpha-download/index.ts` |
| Broker tables (migrations 1-3) and the RLS hardening step | Applied but unused by the alpha. The broker still refuses hosted databases. | `services/kohbor-broker`; the hardening step is `supabase/sql/20261122040048_supabase_close_data_api.sql` |

Secrets live only in Supabase (Edge Function secrets, Google client secret) and GitHub. None is in the repository or in chat.

## 6. Conflicts to resolve through document control

1. **Recorded by DEC-ALPHA-AUTH-DEVIATION (2026-11-22):** the alpha uses Supabase Auth, which stores the email, name and picture and issues its sessions and tokens. This is a time-limited deviation from ACCOUNT-002/005/007 and does not close DEC-PRIVACY-LEGAL or constitute legal or security review.
2. BACKEND-STACK ("Supabase as Postgres only", broker on the owner's PC) does not describe the alpha: Supabase Auth and an Edge Function are used; no broker runs.
3. DEC-PRIVACY-LEGAL is open, but personal data of testers is now collected. The privacy wording in the app is marked pending legal review.
4. **Recorded by DEC-ALPHA-AUTH-DEVIATION:** ACCOUNT-001..010 are now in `contracts/requirements.json`; the alpha deviation from ACCOUNT-002/005/007 is in `contracts/decisions.json`.
5. The Supabase-only migrations and the Edge Function source are now in `supabase/` (copied from live state on 2026-11-22; see its README). The invite-code generator is `supabase/tools/make-invite-codes.mjs` (offline; plain codes to a private file, hashes-only SQL).

## 7. Change requested 2026-11-26: sign-up queue and shared download link

Owner words (2026-11-26): remove the code so that anyone with the link can download, without posting the link on the website; the landing page Download button goes to a registration page, and after registering the person is told the link will be sent by email in test-queue order. Sign-up method chosen: "Google sign-in".

- Website: the Download button links to `register.html`. The invite-code dialog is removed. `register.html` asks for consent, signs in with Google through Supabase Auth (PKCE, no SDK, token kept in memory only), calls the Edge Function `alpha-waitlist`, and shows the place in the queue and the email the link will go to.
- Shared link: `get.html#<key>`. The key sits in the URL fragment, so it reaches no server log; the page posts it to `alpha-download` as `{link}`. Only the key's SHA-256 hash is stored, in `alpha_download_links`; a link has no use limit, counts downloads, and is revoked by setting `revoked`. No page links to `get.html`. Invite codes still work in the function but nothing on the site asks for them.
- The owner reads the queue (joined `auth.users` email by `joined_at`), emails the link from their own mailbox, and sets `invited_at`. No automated email: that needs an outside mail service, an owner decision.
- Queue admin (owner request 2026-11-26, "Build an admin page"): `admin.html`, not linked from any page. It signs in with Google the same way and calls the Edge Function `alpha-admin` (verify_jwt on). The database functions `alpha_admin_queue`, `alpha_admin_set_invited` and `alpha_admin_links` refuse any caller not in `alpha_admins`. The owner's account was added to that table directly in Supabase; the repo holds no admin identity. The page lists the queue with email and name, copies the next N waiting emails for BCC, marks a group or one person invited (and back), and shows link download counts. The token stays in page memory, so a reload asks for sign-in again.
- Invite by email (owner request 2026-11-26: an invite button that sends a set template and generates a code; sending method chosen: "Your Gmail"): the admin page sends each person a personal link (`get.html#<key>`; only the hash is stored and the person's older links are revoked) from the owner's Gmail over SMTP, then marks them invited. If a send fails, the new link is revoked and the person stays in the queue. The template (subject and body with `{name}`, `{email}`, `{link}`) is stored in `alpha_invite_template` and edited on the page; "Send a test to myself" sends it to the admin with a sample link. The Gmail App Password lives only in the Supabase Edge Function secrets, set by the owner. Limits: a personal Gmail account sends about 500 messages a day; the shared `wave-1` link still works.
- Limits: a shared link can be forwarded without limit and the download is not tied to a person. The data collection adds to the open DEC-PRIVACY-LEGAL item; the consent text on `register.html` is not legal review.

## 8. Change requested 2026-11-29: automatic alpha invites

Owner words (2026-11-29): **"Yes, set it up".**

- The queue can now be processed automatically by the `alpha-auto-invite` Edge Function (hourly when this was written, every 5 minutes since 2026-12-23). It is off by default; an admin can set the rolling 24-hour cap (1–400) and switch the feature on or off from the Automatic invites card beside the email template editor.
- The batch preserves queue order, skips already invited people and alpha admins, creates a personal download link for each recipient, sends the stored template through the configured Kohbor Gmail account, then marks the person invited. A failed send revokes that person's new link and leaves them waiting; the run continues with the next person.
- The schedule runs at minute 7 of each hour. A token generated inside Postgres is held only in Supabase Vault and checked by the Edge Function. Settings and run counts are available to admins only; the public table has RLS enabled and no client grants.
- The owner must enable 2-Step Verification on the sending Gmail account, create an App Password and set `KOHBOR_GMAIL_USER` and `KOHBOR_GMAIL_APP_PASSWORD` as Edge Function secrets before enabling automatic sends. To stop, switch the feature off in the admin page or run `select cron.unschedule('alpha-auto-invite');`.
- Source: `supabase/sql/20261129120000_alpha_auto_invite.sql`, `supabase/functions/alpha-auto-invite/` and `supabase/functions/_shared/`. This is a source change pending the lead's live migration and function deployment; no live project was accessed in this worker run.
