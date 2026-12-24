---
domain: online-services
tier: B
card_version: 5
verified_at_commit: 423a115a
verified_on: 2026-12-23
verified_by: "Codex source diff review; not human or owner approval"
---

# Online services: Kohbor Online, counsel, agent, memory and product-health measurement

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card. P-HEALTH is built in part; the rest here is design only.

## 1. Purpose and boundary

- Owns: the design of the Kohbor online service: consent, ingest, counsel, agent and memory (docs/security/SECURITY-PRIVACY.md; ONLINE-001), and the product-health measurement P-HEALTH, module `measure` (MEASURE-001 to MEASURE-003; DEC-MEASURE-HEALTH-20261221).
- Must not touch: the local reflex path, which never awaits a server (COUNSEL-001); money and ledgers, which belong to `commerce` (WALLET-002).
- Interfaces: account and tokens go to `account`; entitlement and snapshot go to `commerce`; screens go to `ui-overlay`. P-HEALTH core is `crates/kohbor-measure`; its sender, queue and sent-log are in `apps/desktop/src-tauri/src/measure` (`host-core`), its Settings screen is `ui-overlay`, its payload spec is docs/data/measure-health-events.json; the domain split was to be re-opened with the first build slice and has not been (MEASURE-002; docs/domains/README.md).

## 2. Owner decisions

- Decided (recorded by an agent from the owner's words): DEC-MON-MODEL-20261211, DEC-MON-DATA-EGRESS-20261211, DEC-MON-OFFLINE-LINE-20261211, DEC-MON-ACCOUNT-REQUIRED-20261211, DEC-MON-MEMORY-DATA-USE-20261211, DEC-MON-VOICE-AUDIO-20261211, DEC-MON-LLM-VENDORS-20261211, DEC-MON-LOCAL-LLM-20261211.
- Decided, timing and sequence: DEC-MON-SEQUENCE-MVP-20261211, DEC-MON-HOSTING-SEQUENCE-20261211, DEC-MON-AGE-20261211, DEC-MON-TOPBAR-UPLOAD-20261211.
- Decided, measurement: DEC-MEASURE-HEALTH-20261221.
- Open: DEC-PRIVACY-LEGAL, DEC-RETENTION, DEC-VALVE-POLICY, DEC-STEAM-BINDING.

## 3. Now / Next / Blocked

- NOW: design only; the online-service requirements and their status live in `contracts/requirements.json` (ONLINE-001 to ONLINE-005, COUNSEL-001 to COUNSEL-003, AGENT-001 to AGENT-004).
- NOW: P-HEALTH (MEASURE-001 to MEASURE-003) is built in part: crash, GSI and update failures and `perf_session` are reported and the switch is offered once after sign-in, detection failures are not reported (apps/desktop/src-tauri/src/measure/mod.rs; MEASURE-001, MEASURE-002). The migrations are applied and Edge Function `measure-health` v3 is deployed, on the owner's orders of 2026-12-22 and 2026-12-23 (supabase/README.md).
- NOW: acceptance is not recorded: TP-20 is NOT_RUN for all three (docs/requirements/RTM.csv; docs/quality/TEST-PLAN.md).
- NOW: support reports copy (stage A) and send as tickets after per-ticket consent (stage B1); the server is applied and deployed (2026-12-24) and the admin tab is published; the admin page's hourly overview (Thai time) and command center use only existing server actions and are not published (apps/website/README.md); no requirement ids yet, no real ticket sent, native check NOT_RUN (docs/governance/DECISION-LOG.md; docs/security/SECURITY-PRIVACY.md; supabase/README.md).
- NEXT: before M3/M4a close, only P1 fake/no-spend work may start on capacity the MVP does not need; P2 onward waits for owner-recorded gates (DEC-MON-SEQUENCE-MVP-20261211).
- BLOCKED (shipping): hosted sharing waits for privacy/legal and retention decisions; online egress has its own purpose-specific, revocable consent (DEC-PRIVACY-LEGAL; DEC-RETENTION; DEC-MON-DATA-EGRESS-20261211; docs/security/SECURITY-PRIVACY.md).
- BLOCKED (other purposes): P-USAGE, P-DETECT-FEEDBACK, P-DETECT-SAMPLES, public sign-up, purchase, stored IP and minors stay not approved (DEC-MEASURE-HEALTH-20261221).
- BLOCKED: no named LLM vendor/model, production host/provider, region or spend is selected; the recorded hosting choice is a managed direction before any paid launch (DEC-MON-LLM-VENDORS-20261211; DEC-MON-HOSTING-SEQUENCE-20261211).

## 4. Open questions

- None without a DEC id (docs/domains/online-services/state.json).

## 5. Artefacts

- Privacy contract: [SECURITY-PRIVACY](../../security/SECURITY-PRIVACY.md); P-HEALTH rows and consent section are in it (MEASURE-001).
- Contracts (deferred): contracts/live-frame.schema.json and contracts/match-digest.schema.json.
- P-HEALTH code and server: `crates/kohbor-measure`, `apps/desktop/src-tauri/src/measure`, `supabase/functions/measure-health` and the `measure_health` files in `supabase/sql` (supabase/README.md).
- Measurement CR and consent specification: [proposal](../../governance/proposals/CR-PRODUCT-MEASUREMENT-CONSENT-PROPOSAL.md); test procedure TP-20 in [TEST-PLAN](../../quality/TEST-PLAN.md) (MEASURE-001).
- Design package, outside the repository: coord:design/monetization-20261211.

## 6. Traps and lessons

- A server price or quota is the owner's number; never invent one (DEC-MON-MODEL-20261211).
- Online-service egress is off by default and per purpose; consent names the fields and recipient and can be revoked (DEC-MON-DATA-EGRESS-20261211; ../../security/SECURITY-PRIVACY.md).
- Microphone audio stays on-device at first release; any future server transcription needs its own opt-in and a contracted no-retention/no-training vendor after legal review (DEC-MON-VOICE-AUDIO-20261211).
- P-HEALTH consent text must say the hosting provider sees the request IP, and the platform-log retention must be re-checked before the switch is offered and on any plan change (DEC-MEASURE-HEALTH-20261221; DEC-RETENTION).
- A synthetic TP-20 pass is not native or live evidence; the owner checks the screen once in a release build (docs/quality/TEST-PLAN.md TP-20).

## 7. Who may write, how to claim, how to ask

Owned by `governance` until a steward is named. Claim the area in the coordination ledger before the first write (docs/domains/README.md). No charter exists and none is enabled (docs/domains/README.md).
