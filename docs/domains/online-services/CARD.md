---
domain: online-services
tier: B
card_version: 2
verified_at_commit: 4f72fc1e
verified_on: 2026-12-14
verified_by: "Claude Sonnet 5.5 coordinating session with Luna worker; source read of files changed since the previous marker, not human or owner approval"
---

# Online services: Kohbor Online, counsel, agent and memory

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card. Nothing here is built.

## 1. Purpose and boundary

- Owns: the design of the Kohbor online service: consent, ingest, counsel, agent and memory (docs/security/SECURITY-PRIVACY.md; ONLINE-001).
- Must not touch: the local reflex path, which never awaits a server (COUNSEL-001); money and ledgers, which belong to `commerce` (WALLET-002).
- Interfaces: account and tokens go to `account`; entitlement and snapshot go to `commerce`; screens go to `ui-overlay`.

## 2. Owner decisions

- Decided (recorded by an agent from the owner's words): DEC-MON-MODEL-20261211, DEC-MON-DATA-EGRESS-20261211, DEC-MON-OFFLINE-LINE-20261211, DEC-MON-ACCOUNT-REQUIRED-20261211, DEC-MON-MEMORY-DATA-USE-20261211, DEC-MON-VOICE-AUDIO-20261211, DEC-MON-LLM-VENDORS-20261211, DEC-MON-LOCAL-LLM-20261211.
- Decided, timing and sequence: DEC-MON-SEQUENCE-MVP-20261211, DEC-MON-HOSTING-SEQUENCE-20261211, DEC-MON-AGE-20261211, DEC-MON-TOPBAR-UPLOAD-20261211.
- Open: DEC-PRIVACY-LEGAL, DEC-RETENTION, DEC-VALVE-POLICY, DEC-STEAM-BINDING.

## 3. Now / Next / Blocked

- NOW: design only; the online-service requirements and their status live in `contracts/requirements.json` (ONLINE-001 to ONLINE-005, COUNSEL-001 to COUNSEL-003, AGENT-001 to AGENT-004).
- NEXT: before M3/M4a close, only P1 fake/no-spend work may start on capacity the MVP does not need; P2 onward waits for owner-recorded gates (DEC-MON-SEQUENCE-MVP-20261211).
- BLOCKED (shipping): hosted sharing waits for privacy/legal and retention decisions; online egress has its own purpose-specific, revocable consent (DEC-PRIVACY-LEGAL; DEC-RETENTION; DEC-MON-DATA-EGRESS-20261211; docs/security/SECURITY-PRIVACY.md).
- BLOCKED: no named LLM vendor/model, production host/provider, region or spend is selected; the recorded hosting choice is a managed direction before any paid launch (DEC-MON-LLM-VENDORS-20261211; DEC-MON-HOSTING-SEQUENCE-20261211).

## 4. Open questions

- None without a DEC id (docs/domains/online-services/state.json).

## 5. Artefacts

- Privacy contract: [SECURITY-PRIVACY](../../security/SECURITY-PRIVACY.md).
- Contracts (deferred): contracts/live-frame.schema.json and contracts/match-digest.schema.json.
- Design package, outside the repository: coord:design/monetization-20261211.

## 6. Traps and lessons

- A server price or quota is the owner's number; never invent one (DEC-MON-MODEL-20261211).
- Online-service egress is off by default and per purpose; consent names the fields and recipient and can be revoked (DEC-MON-DATA-EGRESS-20261211; ../../security/SECURITY-PRIVACY.md).
- Microphone audio stays on-device at first release; any future server transcription needs its own opt-in and a contracted no-retention/no-training vendor after legal review (DEC-MON-VOICE-AUDIO-20261211).

## 7. Who may write, how to claim, how to ask

Owned by `governance` until a steward is named. Claim the area in the coordination ledger before the first write (docs/domains/README.md). No charter exists and none is enabled (docs/domains/README.md).
