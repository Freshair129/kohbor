---
domain: online-services
tier: B
card_version: 1
verified_at_commit: 7d7375a0
verified_on: 2026-12-12
verified_by: "Claude lead session; read of listed documents, not human or owner approval"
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

- NOW: design only; deferred requirements are ONLINE-001 to ONLINE-005, COUNSEL-001 to COUNSEL-003 and AGENT-001 to AGENT-004 (M7, NOT_RUN).
- NEXT: phase P1 fakes only, and only as the owner schedules them (DEC-MON-SEQUENCE-MVP-20261211; docs/delivery/SPRINT-ROADMAP.md).
- BLOCKED: any upload or hosted table waits for the lawyer's review and the owner's numbers (DEC-PRIVACY-LEGAL; DEC-RETENTION).
- BLOCKED: no vendor, host, region or spend is chosen (DEC-MON-LLM-VENDORS-20261211; DEC-MON-HOSTING-SEQUENCE-20261211).

## 4. Open questions

- None without a DEC id (docs/domains/online-services/state.json).

## 5. Artefacts

- Privacy contract: [SECURITY-PRIVACY](../../security/SECURITY-PRIVACY.md).
- Contracts (deferred): contracts/live-frame.schema.json and contracts/match-digest.schema.json.
- Design package, outside the repository: coord:design/monetization-20261211.

## 6. Traps and lessons

- A server price or quota is the owner's number; never invent one (DEC-MON-MODEL-20261211).
- Images, crops, replay files, names, chat and microphone audio are never uploaded (DEC-MON-DATA-EGRESS-20261211).

## 7. Who may write, how to claim, how to ask

Owned by `governance` until a steward is named. Claim the area in the coordination ledger before the first write (docs/domains/README.md). No charter exists and none is enabled (docs/domains/README.md).
