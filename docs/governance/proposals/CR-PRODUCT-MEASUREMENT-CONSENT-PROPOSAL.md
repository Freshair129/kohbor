---
title: "Change request proposal and consent specification: consented product measurement (four purposes, P-HEALTH first)"
doc_id: "PROPOSAL-CR-PRODUCT-MEASUREMENT-CONSENT"
version: "0.1.0"
status: "draft"
updated: "2026-12-21"
owner: "Product owner"
approval_status: "not_approved"
authority: "Agent proposal for governance review, submitted by the product owner. It records owner direction given in chat on 2026-12-20 (section 5), which is direction on the draft text only. It edits no requirement, no acceptance criterion, no threshold, no decision record and no security document: docs/security/SECURITY-PRIVACY.md, contracts/**, docs/requirements/**, AGENTS.md, DECISION-LOG.md and contracts/decisions.json are unchanged. It is not legal advice."
---

# Change request proposal and consent specification: consented product measurement

Decision pointer (2026-12-21): the owner approved this change request for purpose `P-HEALTH` only; it is recorded as DEC-MEASURE-HEALTH-20261221 in [DECISION-LOG.md](../DECISION-LOG.md) and `contracts/decisions.json` (owner statement, agent-recorded). `P-USAGE`, `P-DETECT-FEEDBACK` and `P-DETECT-SAMPLES` stay not approved. Requirement ids for `P-HEALTH` were then drafted as MEASURE-001 to MEASURE-003 (product need PN-024, procedure TP-20) in the baseline; the `[ID-TBD]` marks below stay as written and now point to those ids for `P-HEALTH` only. The other three purposes have no id. Nothing is implemented.

Status: **PROPOSAL, not approved, nothing applied.** Written by an agent from the owner's submission package (provenance in section 9). An agent recommendation is not an owner approval, and the owner's recorded direction (section 5) is not an entry in the decision log. Requirement ids are written `[ID-TBD]`: governance assigns them. Every `[LAWYER]` tag is open.

Tags: **OBSERVED** = read in a file on the tree below, or said by the owner in chat and recorded in the coord files cited in section 5. **INFERRED** = the drafting agent's reading or general practice, not checked against a source. The repository lines cited in section 1 were re-read on this tree (section 9).

**Reading the `[LAWYER]` tags (the owner has no lawyer, 2026-12-20).** This is the owner's reading, recorded in the coord risk-acceptance file, not a legal opinion. Two kinds:

- **Alpha-covered:** retention working values, queue caps, the screen wording, country derivation, delete scope. For an invite-only alpha of at most 20 invitees with only `P-HEALTH` on, the owner decides and accepts the risk (section 5, item R).
- **Before public or paid:** minimum age and minors' consent, breach-notice deadline, terms and privacy notice, any IP storage, lawful basis. These need a qualified person (a one-time paid PDPA consultation, or the regulator's published guidance applied conservatively; neither is something an agent can replace) before public sign-up or any purchase.

---

## Part 1. Change request proposal

### 1.1 Why a change is needed

| What exists (OBSERVED) | Where | Gap |
| --- | --- | --- |
| Upload of "gameplay facts, crash reports or diagnostics" needs accepted consent for that purpose; the client contains no third-party telemetry or analytics SDK | `docs/security/SECURITY-PRIVACY.md:167` | The principle is there. There is **no purpose, field list, recipient, retention or screen** for product usage, reliability or performance data. |
| Kohbor Online consent: two purposes only, *live counsel* and *analytics* (the match digest after a match); marked Deferred until the online service is released | `docs/security/SECURITY-PRIVACY.md:127-129` | "Analytics" there means the digest of a match, not app usage. |
| "Improvement use": only de-identified digests and feedback from verified matches; Deferred | `docs/security/SECURITY-PRIVACY.md:131-133` | Covers feedback on matches, not detection errors or app health. |
| Separate consent states; default off; persisted locally; a purpose-built projection rather than serialise-then-trim; revoke increments the generation before new work | `docs/security/SECURITY-PRIVACY.md:45-51` (projection `:49`, revoke `:51`) | Reusable as is. |
| Local requests of the Analytics assistant are blocked during draft, pregame and live phases | `docs/security/SECURITY-PRIVACY.md:41` | Same posture is proposed here for the send gate (2.4, rule 4). |
| Lab debug clips are local-only, never uploaded | `docs/security/SECURITY-PRIVACY.md:165` | Any upload of images is a new flow and needs this CR. |
| Offline posture: no retry on the telemetry or critical-alert path | `docs/security/SECURITY-PRIVACY.md:175` (rule 14) | Reused by 2.4, rule 5. |
| The owner lifted the blanket ban on sending screen images and live state to a server on 2026-12-09, **only through a consented flow**; a consented data flow needs its own owner-approved change request and consent specification before implementation | `AGENTS.md:16-17` (Read order and authority, bullets 4 and 5) | This document is that CR and spec, as a proposal. Nothing is built before it is approved. |
| Mandatory account and audit log (owner answers A1, A7, A8: random installation id, at most one active-day row per account and installation per day, no raw IP in Kohbor's own audit store; this says nothing about the hosting provider's session table and platform logs, see the corrections under section 5); rule 26 allow-list is `docs/design/ACCOUNT-IDENTITY-REVIEW.md:80` | coord owner-answers file (section 5) | Separate store. Nothing here changes it; its rule-26 successor line is a separate change. |

### 1.2 What the CR would add (if approved)

1. Four purposes, each its own switch, off by default (Part 2): `P-USAGE`, `P-HEALTH`, `P-DETECT-FEEDBACK`, `P-DETECT-SAMPLES`.
2. A new data-flow row for each in the route matrix of `SECURITY-PRIVACY.md` (recipient: Kohbor's own Supabase project only).
3. A new section "Product measurement consent" next to "Kohbor Online consent" (`:127-133`), and a statement of what the Deferred label on those lines means in the alpha (see option B).
4. New requirement ids for the consent screen, the closed event DTO, revoke-and-delete and the send gate `[ID-TBD]`; acceptance criteria drafted in 2.9 (all NOT_RUN).
5. No change to rule 26 or to the audit store.

All five items are for governance to apply or reject; this proposal applies none of them.

### 1.3 Options

| Option | Meaning | Cost | Risk |
| --- | --- | --- | --- |
| **A. Spec now, build with the online service** | Approve text; nothing ships until the full online release. | Lowest. | The alpha learns nothing from real PCs; the performance measurements planned after the MVP are delayed. |
| **B. Spec now, build `P-HEALTH` first in alpha (recommended in the draft; chosen by the owner)** | Approve text. Build only crash codes, failure reason codes and performance samples behind their own switch. Usage, feedback and samples follow in steps, each after this CR is approved. | Small to medium: closed DTO, send gate, one edge function, one table, consent screen, revoke path. | Needs a receiving endpoint before the "online service" release; the Deferred label on `:127-133` must say what applies in alpha. Lawyer question 6 should be answered before wide invitation, not before a private test with the owner's own consent `[LAWYER]`. |
| **C. Decline** | Keep local-only diagnostics. | None. | No data from real machines; the hardware-class and p95 questions stay unanswered. |

The draft recommended **B**: the lowest-risk data (counts, reason codes, timings; no content, no images) that answers the most valuable question for a desktop app, what breaks and how heavy it is on real PCs. **The owner chose B** (section 5, item 1). That is a choice of direction; it approves nothing in this file.

### 1.4 Dependencies and blockers

- `DEC-PRIVACY-LEGAL` and `DEC-RETENTION` are open (OBSERVED in the package; the repository's `docs/governance/DECISION-LOG.md` and `contracts/decisions.json` are the authority and were not changed). Lawful basis and retention numbers are `[LAWYER]`; retention values below are working proposals only.
- The mandatory-account decision is not needed: the `P-*` purposes tie to an installation id, not to the account.
- `AGENTS.md` bars "unconsented telemetry"; every flow here is consented, so it does not collide. It also needs this CR before code.
- A build needs an approved CR. Nothing is built, and no code was read for this proposal.

---

## Part 2. Consent specification (draft)

### 2.1 Purposes

| Id | Name on screen (Thai, draft, not native-reviewed) | Sends (closed list) | Never sends | Recipient |
| --- | --- | --- | --- | --- |
| `P-USAGE` | ช่วยดูว่าฟีเจอร์ไหนมีคนใช้ | module on/off events, page ids, setting keys (enum values only), first-run steps, active-day marks | page content, free text, file paths, game content | Kohbor Supabase project |
| `P-HEALTH` | ช่วยหาจุดที่แอปพังหรือช้า | crash code and module, reason codes for failures (GSI connect, detection, update), per-session median and p95 of app CPU %, RAM MB, frame ms, detection latency ms; app version, Windows build, channel, GPU vendor and tier, RAM bucket, screen-size bucket | stack traces with paths, memory dumps, process lists, other apps' names | same |
| `P-DETECT-FEEDBACK` | ช่วยบอกเมื่อตรวจจับผิด | module id, event kind, model version, model confidence, the user's own "wrong/missed" answer | any image, audio, game state, names | same |
| `P-DETECT-SAMPLES` | ส่งภาพที่ฉันเลือกให้ช่วยปรับปรุงการตรวจจับ | one image or short clip the user attached to one case, after a preview | anything the user did not attach; no automatic capture | same |

Every event also carries `event`, `time` (UTC, minute), `installation_id`, `consent_version`. No account id and no Steam id is stored, and Kohbor's own tables and functions store no IP and add none. This holds only for Kohbor's own tables and functions: the hosting provider (Supabase) also keeps the request IP in its session table, auth logs and API/Edge Function platform logs, which Kohbor cannot switch off (OBSERVED, section 5 corrections; platform logs are kept about 1 day on the Free plan, checked 2026-12-21). The receiving edge may read the connection to derive a country and then discards the address in Kohbor's own function; the provider's copy remains. The owner accepts the Kohbor-side handling for the alpha (section 5 item R4); `[LAWYER]` before public.

The event names and fields a client would emit must be added to `contracts/event-catalog.json` and `docs/data/*.json` by the integration owner in the implementing change, per `AGENTS.md` (Data specification); this proposal does not describe them a second time. `[ID-TBD]`

### 2.2 Screen

- Offered once after first sign-in and always reachable from Settings. Four unticked switches, one per purpose (INFERRED from `SECURITY-PRIVACY.md:129`: unticked, never pre-ticked).
- Beside each: purpose, the exact field list from 2.1, why, where stored, what never leaves, the recipient, the retention (2.7), and a "ดูตัวอย่างข้อมูลที่ส่ง" link that shows the last real payloads from the local sent-log.
- Sign-in, closing the screen, pressing another button, updating the app or buying anything does not grant consent. Declining all four leaves every feature working.
- Granting and revoking take one click each, on the same screen.
- The `P-HEALTH` text must say, in plain words, that the hosting provider sees the sender's IP address when the app sends data (and keeps it in its own logs for a period Kohbor does not control), even though Kohbor stores no IP. A text that says only "no IP is stored" is not allowed. Wording is `[ID-TBD]` and not native-reviewed.
- Gate: the provider's platform-log retention was checked on 2026-12-21: the organization is on the `free` plan and platform logs are kept about 1 day (OBSERVED via the Supabase API and the public pricing page; dashboard not inspected; section 5, third update). `auth.sessions.ip` is a table and is not covered by that period. An upgrade to Pro means 7 days and this text must then match. Re-check the retention before `P-HEALTH` is offered to any invitee and on any plan change; until it is re-checked the switch is not shown.
- Alpha scope (owner risk acceptance, section 5 item R): only `P-HEALTH` is built and offered; the other three switches are not offered until their own step is approved.

### 2.3 Consent record and versions

- Stored locally with the consent flags (as the existing consent states) and on the server per `installation_id`: purpose, state, `consent_version`, time.
- A change in a purpose, a field, the recipient, a vendor category or the retention raises `consent_version` and asks again. Until the user answers, that purpose stays off.

### 2.4 Send gate (what must be true before any byte leaves)

1. The purpose switch is on and its consent version is current.
2. The payload was built from the closed DTO of that purpose (a purpose-built projection; no serialising of a bigger object then trimming, as `SECURITY-PRIVACY.md:49`).
3. A closed-list validation passed; an unknown field drops the whole event.
4. The game phase allows it: **no send during draft, pregame or live match** (owner-approved direction, section 5 item 3; same posture as the Analytics assistant, `SECURITY-PRIVACY.md:41`). Events queue locally and go after the match or when idle.
5. Network is up; no retry on the critical-alert path (`SECURITY-PRIVACY.md:175`, rule 14, for the offline posture).
6. Each sent payload is also written to the local sent-log shown by "ดูตัวอย่าง".

### 2.5 Queue and failure

Local queue is bounded (INFERRED: a count and an age cap, values `[OWNER]`; not decided); when full or too old the oldest are dropped, not sent late. Send failure never blocks an audio or overlay path, never shows a dialog, and uses bounded back-off.

### 2.6 Revoke

- Revoking increments the consent generation before any new work (as `SECURITY-PRIVACY.md:51`), cancels queued and in-flight sends, discards late responses.
- It asks: keep or delete what was already sent? Choosing delete asks the server to delete that `installation_id`'s rows for that purpose `[LAWYER: what "delete" must cover, including backups]`. The notice says removal from aggregates already built is not promised (as `SECURITY-PRIVACY.md:133`).
- After a delete revoke the client rotates `installation_id` so later events cannot be joined to the deleted ones.
- Alpha: the owner accepts that backups follow the provider's normal cycle (section 5 item R5; the owner's acknowledgement of that item is marked `[OWNER: acknowledge]` in the source and is still open).

### 2.7 Retention (working proposals only; `DEC-RETENTION` is open)

`P-USAGE` and `P-HEALTH` raw events 12 months, then aggregates only. `P-DETECT-FEEDBACK` until the model release that used it plus a fixed period `[OWNER: number]`. `P-DETECT-SAMPLES` until used or 90 days after receipt unless the user deletes first `[OWNER: number]`. All deleted on a delete-revoke. These numbers are the drafting agent's, not Kohbor facts. For the alpha the owner accepts the `P-HEALTH` value as a working number until reviewed (section 5 item R1); nothing else is fixed.

### 2.8 Storage and access

Own Supabase project; tables separate from the audit log and the account tables; no join key to the account. Readers: owner and the named deputy (owner answer A2), every read logged. No third-party SDK (`SECURITY-PRIVACY.md:167`). Images in a private bucket, never public, signed short-lived access.

### 2.9 Acceptance criteria (draft, all NOT_RUN)

Ids are `[ID-TBD]`; none of these has run, and no evidence of any class exists.

1. Fresh install: all four switches off; no measurement request leaves the PC (network capture, native evidence).
2. Each switch on sends only its closed field list; an extra field in a test payload is rejected.
3. No event is sent while the game phase is draft, pregame or live; it goes after the match.
4. Revoke stops sending within one event cycle; late responses change nothing.
5. Delete-revoke removes the installation's rows for that purpose and the id rotates.
6. A bumped `consent_version` turns the purpose off until re-asked.
7. The sent-log shows exactly the bytes sent.
8. Each evidence class (source check, synthetic test, Windows native test) is reported on its own; a synthetic pass is not a native pass.

### 2.10 Not decided here

Final retention numbers; lawful basis per purpose; how much of Thai law applies to country derivation, delete scope and images that may show other people's names on screen `[LAWYER]`; queue caps; whether `P-DETECT-SAMPLES` is per case only or also a switch (the plan says per case).

---

## Part 3. Why and what is measured (summary of the plan)

The source plan is in the package (section 9). In short, with the tiers it describes: T0 is the audit log of the account, already designed and out of scope here; T1 ("Help improve Kohbor") is usage, reliability and performance keyed to the installation id only, off by default; T2 ("Help make detection more accurate") is the detection-feedback and optional per-case sample tier, off by default. The plan's event tables (activation, retention, feature use, reliability, performance, hardware class, funnel, Thai voice counts) are a menu behind `P-USAGE` and `P-HEALTH`; `P-HEALTH` takes only the reliability, performance and hardware-class groups. The plan's "never collected in any tier" list (raw IP, hardware serial or fingerprint, other apps' window titles, key presses, precise location, Steam ID, chat or voice content, file paths) is carried into the spec as the "Never sends" column. Product-practice statements in the plan are general knowledge, no industry source was fetched.

---

## 5. Owner decisions already recorded (chat 2026-12-20), with sources

All sources are coord files in `F:\kohbor-coord\reports\2026-12-20-governance-handoff-measurement\` (logical root `coord:reports/2026-12-20-governance-handoff-measurement/`). Per `DOCUMENT-CONTROL.md` section 6.1, a coord file is not evidence of approval by itself; a coord file that carries an owner statement the baseline depends on is promoted into `docs/governance/records/` by governance. The owner statements below are quoted from the coord files, recorded by an agent; the drafting agent did not hear them.

| # | What the owner said (chat, 2026-12-20) | Recorded in | sha256 of that file (checked against the package README on 2026-12-21) |
| --- | --- | --- | --- |
| 1 | "เลือกตัวเลือก B ตามที่แนะนำ" for Part 1.3 of the CR draft: option B | `2026-12-16-audit-decision-pack-owner-answers-part-a.md`, addendum "product measurement CR, option chosen" | `b5ac62a30fcb2b411e5a9dc61d44dc49aef36c83c83e0f879963e7ea8d8efa0c` |
| 2 | "ตามแนะนำข้อ 2-5" for Part 3 of the CR draft: item 2, the four purposes and field lists of 2.1 as drafted (images only per case, after a preview) | same file, addendum "items 2-5" | same |
| 3 | same words: no sending during draft, pregame or live; events queue and go after the match or when idle | same | same |
| 4 | same words: revoke stops sending at once; the user may choose to delete what was sent; delete rotates `installation_id` | same | same |
| 5 | same words: the owner submits to governance, or names who does; no agent submits it | same | same |
| R | "รับความเสี่ยงตามฟอร์ม ผู้เชิญไม่เกิน 20 คน" (accept the risk as in the form; no more than 20 invitees) | `OWNER-RISK-ACCEPTANCE-alpha-draft.md` (and the last addendum of the file above) | `338cefff1dd6e0a45b171f8fd53a1a485d63bdcaa59ee89aa17368f9bad3e901` |

The owner-answers file is append-only and may grow; compare its hash to this table if the order of events matters.

**Owner risk acceptance, alpha only (item R).** Scope, all must hold: invite-only alpha; only `P-HEALTH` built and offered; four switches off by default; no images, no audio, no account id, no Steam id; Kohbor's own tables and functions store no IP and add none (the hosting provider keeps the request IP in its session table and platform logs, which Kohbor cannot switch off, see the corrections below); no purchases; no known minors. What the owner accepts for that scope: (R1) the retention values of 2.7 as working numbers until reviewed; (R2) the consent-screen wording as drafted, until reviewed; (R3) invitees are people the owner knows, no known minors invited until the age question is answered (the owner's statement; the drafting agent did not verify it); (R4) country derived at the edge and the address discarded by Kohbor's own function (the provider's own copy of the IP is not covered by this discard; see the second correction); (R5) delete-on-revoke deletes the installation's rows, backups follow the provider's normal cycle (`[OWNER: acknowledge]` still open in the source); (R6) no third-party SDK, own Supabase project only. **Not covered; the acceptance ends and a qualified review is needed before any of:** public sign-up or mandatory sign-in for the public; any purchase or paid feature; users known or likely to be under 20, or an age-gate decision; Kohbor itself storing any IP address, or any of `P-USAGE`, `P-DETECT-FEEDBACK`, `P-DETECT-SAMPLES` beyond a private test; a breach (use the runbook and take advice at that moment); more than 20 invitees.

**Correction 2026-12-20 (wording of item R).** The first text of this proposal said "no IP stored". That was wrong for the sign-in provider. OBSERVED (read-only count in the Supabase project, 2026-12-20; no IP value read): Supabase Auth keeps a session IP in `auth.sessions.ip` (17 of 17 rows, oldest 2026-11-22); `auth.audit_log_entries` is empty; Kohbor's own `public` tables have no IP column. Not checked: `auth.mfa_challenges` and the dashboard platform logs (API and auth logs). Corrected wording: **Kohbor's own tables store no IP and add none; the Auth provider keeps a session IP that Kohbor cannot switch off.** Sources: coord `reports/OWNER-RISK-ACCEPTANCE-alpha-draft.md` (section "Correction 2026-12-20") and `reports/2026-12-16-audit-decision-pack-owner-answers-part-a.md` (last section); sha256 re-computed 2026-12-20 after the first correction was appended (historical; both files changed again on 2026-12-21, and the tables in sections 5 and 9 now list the refreshed hashes): `OWNER-RISK-ACCEPTANCE-alpha-draft.md` `c78b0210ea23c8fef490e62ab013e6caec38839cbc1ca0a6710495a244315581`, `2026-12-16-audit-decision-pack-owner-answers-part-a.md` `aa2aa0034a79f91da0580e151030097f5e4f420475fa6cd247baa98145c105d5`. The count was run read-only by the lead session through the Supabase connector (OBSERVED by the lead, 2026-12-20). **The owner's risk acceptance (item R) was first given on the earlier wording. The owner then re-confirmed it on the corrected scope in chat, session date 2026-12-20 (the message carries no date line): "ยืนยันรับความเสี่ยงตามขอบเขตที่แก้แล้ว"; source: coord `reports/OWNER-RISK-ACCEPTANCE-alpha-draft.md`, section "Correction 2026-12-20". This is the owner's statement of accepted risk, not a legal opinion; the drafting agent did not hear it.**

**Second correction 2026-12-21 (provider logs).** The first correction still read as if only the Auth session table held an IP. A key-name and row-count scan of the Supabase platform logs (last 24 h, project `wmmvawvfnwdfzxvumlfc`; no IP value was read) shows the provider also keeps request-level data outside any Kohbor table: auth logs (`remote_addr`, 26 rows with an IP-shaped value); API logs (`request.headers.cf_connecting_ip`, 98 of 98 rows); Edge Function logs (`cf_connecting_ip` and `x_real_ip`, 27 of 27 rows); in the same logs `request.cf.*` carries city, region, country, postal code, timezone and network operator name, and TLS fingerprints (`ja3Hash`, `ja4`). So the IP sits in three provider places (`auth.sessions`, auth logs, API/Edge Function logs) that Kohbor cannot switch off, and a future `P-HEALTH` Edge Function receives the app's request, so its IP is in the provider's log even if our function discards it. "Country derived, IP discarded" is true only for what Kohbor's own function and tables store, not for the provider's logs. Platform-log retention: UNKNOWN at the time of this scan; checked later the same day, see the third update below. Not inspected: message bodies of `auth_audit_logs` and `postgres_logs`, `auth.mfa_challenges`, content of `x_client_info`. Corrected scope: **Kohbor's own tables and functions store no IP and add none; the hosting provider holds the request IP, coarse location and TLS fingerprints in its session table and logs for a period Kohbor does not control.** Consequences in this proposal: the `P-HEALTH` consent text must say the provider sees the IP, and retention must be re-checked before `P-HEALTH` is offered (section 2.2; checked 2026-12-21, third update). **Owner re-confirmation on this second correction (chat, 2026-12-21): "ยืนยันรับความเสี่ยง"**, given after the correction was shown; scope unchanged. The earlier re-confirmation (chat, 2026-12-20) was given before this scan and is not treated as covering it. Owner statement only, recorded by an agent; not a legal opinion. Source: coord `reports/OWNER-RISK-ACCEPTANCE-alpha-draft.md`, section "Second correction 2026-12-21". The scan was run read-only by the parent session (OBSERVED by that session); the drafting agent of this correction did not run it.

**Third update 2026-12-21 (platform-log retention).** Platform-log retention (checked 2026-12-21): the organization is on the `free` plan (OBSERVED via the Supabase API) and Supabase's public pricing page lists "Log retention (API & Database)" as Free 1 day, Pro 7 days, Team 28 days, Enterprise 90 days (OBSERVED on supabase.com/pricing; the dashboard was not inspected; log drains were not inspected), so platform logs (request IP, city/postal/timezone, TLS fingerprint) are kept about 1 day today. `auth.sessions.ip` is a table and is NOT covered by that period (17 rows since 2026-11-22 at the first correction). An upgrade to Pro would raise log retention to 7 days and the `P-HEALTH` consent text must then match. Re-check retention before `P-HEALTH` is offered and on any plan change. The earlier requirement stands: the consent text says the provider sees the IP. Source: coord `reports/2026-12-20-governance-handoff-measurement/OWNER-RISK-ACCEPTANCE-alpha-draft.md`, section "Second correction 2026-12-21" (retention paragraph); the check was run by the parent session, not by the drafting agent of this update. Scope of R unchanged; this update only replaces UNKNOWN with the checked value and records no new owner statement.

**This is the owner's statement of accepted risk. It is not a legal opinion, it is not reviewed by a qualified person, and it does not close `DEC-PRIVACY-LEGAL` or `DEC-RETENTION`.**

## 6. Open items (nothing here is decided)

| Item | State | Who |
| --- | --- | --- |
| Lawful basis per purpose | open, `[LAWYER]`; `DEC-PRIVACY-LEGAL` open | qualified review, before public or paid |
| Retention numbers (2.7), including `P-DETECT-FEEDBACK` and `P-DETECT-SAMPLES` numbers | working values only; `DEC-RETENTION` open | owner for alpha; qualified review before public |
| Queue caps (count and age) | `[OWNER]`, not set | owner |
| Minimum age and minors' consent | open, `[LAWYER]`; age band only today, no purchase flow | qualified review before public or paid |
| Breach-notice deadline, recipients, and who must be told | open, `[LAWYER]`; the owner direction is to adopt the lawyer's answer, no agent supplies a number | qualified review before public or paid |
| Terms and privacy notice | open; needed before public sign-up or any purchase | qualified review |
| What "delete" must cover, including backups | open, `[LAWYER]`; alpha follows provider cycle (R5 acknowledgement still open) | owner for alpha |
| Country derivation at the edge and IP handling | alpha-accepted (R4) for Kohbor's own handling; the provider's own copies of the IP (session table, auth logs, API/Edge Function logs) are covered only by the corrected scope of R: the owner re-confirmed the first correction on 2026-12-20, the owner re-confirmed the second correction on 2026-12-21 (section 5); provider platform logs are kept about 1 day on the Free plan (checked 2026-12-21, third update; re-check before `P-HEALTH` is offered and on any plan change); `[LAWYER]` before public; Kohbor storing any IP ends the acceptance | qualified review |
| Whether `P-DETECT-SAMPLES` is per case only or also a switch | open | owner |
| Section placement, route-matrix row layout, requirement ids and need mapping, event-catalog and `docs/data` entries | for governance | governance, integration owner |
| Thai screen text | draft, not native-reviewed | owner or native reviewer |
| Whether Supabase Auth keeps sign-in IP addresses (owner answer A8 note) | OBSERVED 2026-12-20 (read-only count, no IP value read): `auth.sessions.ip` is set on 17 of 17 rows, oldest 2026-11-22; `auth.audit_log_entries` is empty; Kohbor's own `public` tables have no IP column. Platform logs scanned 2026-12-21 (keys and row counts only): auth logs, API logs and Edge Function logs also hold the request IP, plus coarse location and TLS fingerprints; platform-log retention about 1 day on the Free plan (third update). Still unchecked: `auth.mfa_challenges`, message bodies of `auth_audit_logs` and `postgres_logs`. Owner re-confirmed R on the first correction (chat, 2026-12-20); the owner re-confirmed the second correction (chat, 2026-12-21; section 5) | owner |
| Changes the repository's open-decision records | not made here: `DECISION-LOG.md`, `contracts/decisions.json` | governance, on acceptance |

## 7. What the owner and governance are asked

1. Governance: accept, accept with changes, or reject this CR proposal; if accepted, assign requirement ids and decide the section placement.
2. Governance: say what the Deferred label on `SECURITY-PRIVACY.md:127-133` means for the alpha, and whether `P-HEALTH` may be built behind an approved CR before the online service ships.
3. Owner: submit this to governance (an agent does not submit it), and say whether the proposal's wording of section 5 matches what was said.
4. Owner: acknowledge R5 (backups follow the provider cycle) if intended, and set the queue caps if wanted.

## 8. What this proposal does not do

- It edits no requirement text, acceptance criterion, threshold, design document, decision record or contract. `docs/security/SECURITY-PRIVACY.md`, `contracts/**`, `docs/requirements/**`, `AGENTS.md`, `DECISION-LOG.md` and `contracts/decisions.json` are untouched, and no requirement id is assigned.
- It does not mark anything decided or approved, and it does not record a legal opinion. The owner's risk acceptance is the owner's.
- It grants no claim, build, commit to main, push, pull request or merge. A build of `P-HEALTH` waits for an approved CR.
- Out of scope: the mandatory account and audit log (their rule-26 successor line is a separate change), voice, the analytics assistant, and any change to a threshold or an existing acceptance criterion.

## 9. Provenance and not verified

**Provenance.** Drafted 2026-12-20 on branch `claude/cr-product-measurement-d61755`, based on `8058ef14`, from the owner's submission package `coord:reports/2026-12-20-governance-handoff-measurement/` (the owner's request `SUBMISSION-REQUEST.md` and the package README), which the owner submits. Source files and sha256, each re-computed on 2026-12-21 after the package refresh and again after the retention update, equal to the README table (none differs; the hashes in the first draft of this proposal were the 2026-12-20 values):

| File | sha256 |
| --- | --- |
| `2026-12-20-cr-product-measurement-and-consent-spec-draft.md` (the CR and spec; Parts 1, 2 and 7 are taken from it with edits) | `b6b0a2cca9738e1ef733d9eeb24b337271372a50bab68459bc92374c0163e99a` |
| `2026-12-20-product-measurement-plan-draft.md` | `c746b9616f9130b50b35293373ea0db4ffee13db721eaeb6b8afb3bd5bb4551b` |
| `2026-12-16-audit-decision-pack-owner-answers-part-a.md` | `b5ac62a30fcb2b411e5a9dc61d44dc49aef36c83c83e0f879963e7ea8d8efa0c` |
| `2026-12-20-lawyer-brief-short.md` (question 6 is the legal check this spec needs) | `7af29c0a5ddfad466dc5b8135984ff6eabf846cb9fa76aeb245d2c559ec1b099` |
| `OWNER-RISK-ACCEPTANCE-alpha-draft.md` | `338cefff1dd6e0a45b171f8fd53a1a485d63bdcaa59ee89aa17368f9bad3e901` |

The two files `SUBMISSION-REQUEST.md` and `README.md` are not in the README's own table and were read for the request and the file list only.

**Line numbers re-verified on this tree** (HEAD `8058ef14`): `docs/security/SECURITY-PRIVACY.md` `:41`, `:45-51`, `:49`, `:51`, `:127-129`, `:131-133`, `:165`, `:167`, `:175` match the cited content; `AGENTS.md:16-17` holds the two bullets the draft cited as "Read order, bullets 4-5". One cited path was wrong in the package: rule 26 is at `docs/design/ACCOUNT-IDENTITY-REVIEW.md:80`, not under `docs/security/`. The package's `:127-133` for "Kohbor Online consent" was kept as a range of two subsections (`:127` and `:131`).

**Not verified.**

- No code was read: what the app sends or logs today is unchecked.
- The owner's chat statements were not heard by the drafting agent; they are taken from the coord files.
- Evidence tags OBSERVED and INFERRED are carried over from the source files and were not re-derived, except the repository line numbers above.
- Thai screen wording is a draft, not native-reviewed.
- Every acceptance criterion in 2.9 is NOT_RUN.
- Provider IP storage (second correction): OBSERVED 2026-12-21 by a key-name and row-count scan of the Supabase platform logs (last 24 h; no IP value read) run by the parent session: auth logs, API logs and Edge Function logs hold the request IP, coarse location and TLS fingerprints. Platform-log retention was UNKNOWN at that scan and was checked later on 2026-12-21: Free plan, about 1 day (third update, section 5). Not inspected: message bodies of `auth_audit_logs` and `postgres_logs`, `auth.mfa_challenges`, `x_client_info` content. The owner re-confirmed this correction in chat on 2026-12-21 (section 5).
- Supabase Auth and IP addresses (first correction): OBSERVED by a read-only count in the Supabase project on 2026-12-20 (counts only, no IP value read; source: the coord files named in the correction under section 5): `auth.sessions.ip` is set on 17 of 17 rows, oldest 2026-11-22; `auth.audit_log_entries` is empty; Kohbor's own `public` tables have no IP column. **Not checked at that time:** `auth.mfa_challenges` and the dashboard platform logs (since scanned, see the previous bullet). The count was run by the lead session through the Supabase connector (OBSERVED by the lead, 2026-12-20); the drafting agent of this correction did not run it.
