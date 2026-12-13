---
domain: packs
tier: A
card_version: 3
verified_at_commit: a8b636b
verified_on: 2026-11-25
verified_by: "Codex worker; reviewed listed source changes, not human or owner approval"
---

# Domain card: packs (verified package store and authoring tool)

A map, not evidence. Decisions: `contracts/decisions.json`. Requirements: `contracts/requirements.json`. Statuses, hashes and backlog rows are not copied here.

## 1. Purpose and boundary

- **Owns.** `crates/kohbor-pack` (descriptor, container reader, media profile checks, trust assessment, `Store`: install, activation, crash recovery, resolve, multi-pack loadout). `crates/kohbor-pack-author` (tool `kohbor-pack-build`). `contracts/media-manifest.schema.json`, `contracts/media-install-request.schema.json`, `contracts/media-install-result.schema.json`, `contracts/loadout.schema.json` and the `fixtures/media-*.json` files with their rows in `fixtures/index.json`.
- **Governing documents.** `docs/design/MEDIA-PACK-SPEC.md` (MP-03, MP-06, MP-07, MP-09), `docs/design/PACKAGE-FORMAT-REVIEW.md`, `docs/design/EVENT-AUDIO-SPEC.md` sections 6, 7 and 7.1, Sprint 2 and S3-8 in `docs/delivery/SPRINT-ROADMAP.md`. Requirements: MEDIA-004, MEDIA-006, MEDIA-007, MEDIA-008.
- **Must not touch.** The event catalog and detectors, arbitration, native audio, and the host critical path (`events-audio`). Renderer pack panels (`ui-overlay`). Pack audio and banner sources: they live outside the repository under `packs-src:` and `lab:` and are never described by path here.
- **Interfaces.**
  - `events-audio`: consumes `Store::resolve`, `active`, `records` from `apps/desktop/src-tauri/src/media/` and `host.rs`; it owns the tier rule applied on top of the exact lookup.
  - `banner-lab`: hands a clip folder and a mapping file to `kohbor-pack-build`; output stays outside the repository.
  - `commerce`: later trust domains and entitlement. Integrity is not purchase entitlement (MEDIA-008). Nothing is designed.
  - `ui-overlay`: the pack manager panel in `apps/desktop/src/packs.ts` calls the host commands `media_inspect`, `media_install`, `media_activate`.
  - `governance`: integration owner of shared contracts, `contracts/product-identity.json` and the decision records.

## 2. Owner decisions (ids only; text in contracts/decisions.json)

- **Decided:** DEC-PACK-AUDIO-OPTIONAL-VISUAL, DEC-VOICE-VARIANTS, DEC-CRITICAL-MEDIA, DEC-COMMERCE-INTENT, DEC-MULTI-PACK, DEC-HERO-PACK-SNIPER-ULT, DEC-BUILTIN-PACKS-20261130 (bundled owner-installed packs appear in the library, not the Store; audio stays out of git).
- **Decided:** DEC-EVENT-AUDIO (2026-11-30; spec and catalog accepted as proposed; `first_blood` stays unavailable pending capture) (`contracts/decisions.json`).
- **Decided:** DEC-NATIVE-EVIDENCE (2026-12-13; defines separate evidence classes and hash-bound native/live receipts, without claiming results) (`contracts/decisions.json`).
- **Open:** DEC-PACK-CRYPTO, DEC-INTERFACES, DEC-MON-ENTITLEMENT-AUTHORITY.
- **Proposed:** DEC-PACK-FORMAT; `.kohborpack` remains a proposal (`contracts/decisions.json`).
- **Deferred:** DEC-PACK-BANNER-ADDON.
- **Superseded:** DEC-PREMIUM (by DEC-MON-MODEL-20261211) (`contracts/decisions.json`).
- **Neighbour, decided:** DEC-BANNER-LAB-STYLE (banner format that a pack must be able to carry).

## 3. Now / Next / Blocked

- Descriptor, container, media, trust, store and resolution modules map to `crates/kohbor-pack/src/`; loadout schema and store adapter map to `contracts/loadout.schema.json`, `crates/kohbor-pack/src/catalog.rs` and `crates/kohbor-pack/src/store.rs` (MEDIA-004; `contracts/decisions.json`).
- Pack authoring and host inspection map to `crates/kohbor-pack-author`, `apps/desktop/src-tauri/src/media/` and [MEDIA-PACK-SPEC](../../design/MEDIA-PACK-SPEC.md) (S3-7).
- Signature and publisher authority remain open under DEC-PACK-CRYPTO; package integrity does not establish publisher authority.
- Cross-package banner add-ons remain unbuilt (DEC-PACK-BANNER-ADDON).
- Installed packs can be removed through `Store::uninstall` and `media_uninstall`; the store refuses active, committed or pending loadout/activation entries, and the host service refuses during an active match ([MEDIA-PACK-SPEC](../../design/MEDIA-PACK-SPEC.md) uninstall section; `crates/kohbor-pack/src/store.rs`; `apps/desktop/src-tauri/src/media/service.rs`).
- Catalog entries marked `proposed_unavailable` remain unavailable pending detector captures; catalog status alone is not live evidence (DEC-MULTI-PACK; `contracts/event-catalog.json`).
- Critical alerts still require authorized media (DEC-CRITICAL-MEDIA); current-build owner/native acceptance is pending in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (DEC-NATIVE-EVIDENCE).
- Store commerce, wallet and paid-pack authority remain outside the local pack-store decision (DEC-COMMERCE-INTENT); DEC-PREMIUM is superseded by DEC-MON-MODEL-20261211, and paid-capability authority remains open under DEC-MON-ENTITLEMENT-AUTHORITY (`contracts/decisions.json`).
- Unverified: this card's full source/test claims and all changes in the large validator-listed contract history were not rechecked (tools/validate_domains.py).

## 4. Open questions (no DEC id)

- `DEC-PACK-FORMAT` is recorded as proposed, not decided; `.kohborpack` is proposed while `kohbor-pack-build` currently writes `.zip` files. Owner, raised 2026-11-12 in `docs/design/PACKAGE-FORMAT-REVIEW.md` sections 9 and 11; extension and folder-import scope remain open (`contracts/decisions.json`; `crates/kohbor-pack-author/src/lib.rs`).
- Is an in-app import of a clip folder (the review's option D) in scope, and for which milestone? Owner, raised 2026-11-12 (`docs/design/PACKAGE-FORMAT-REVIEW.md` section 11).

## 5. Artefacts

Machine list with `reviewed_sha256`: `state.json`. The multi-pack loadout contract and implementation map to `contracts/loadout.schema.json`, `crates/kohbor-pack/src/catalog.rs`, and `crates/kohbor-pack/src/store.rs` (DEC-MULTI-PACK). Key paths:

- Code: `crates/kohbor-pack/src` (`container.rs` strict ZIP reader, `store.rs` transactions, `descriptor.rs`, `media.rs`, `trust.rs`, `limits.rs`, `catalog.rs`), `crates/kohbor-pack-author/src` (`lib.rs`, `archive.rs`, `audio.rs`).
- Tests: `crates/kohbor-pack/tests` (hostile, descriptor/media, install/crash/activation, loadout/resolve/variants, trust/audio-only, units, Windows filesystem), plus store transaction/uninstall tests in `crates/kohbor-pack/src/store.rs` and `crates/kohbor-pack-author/tests`.
- Built-in pack host integration maps to `apps/desktop/src-tauri/src/media/builtin.rs` and the built-in section of [MEDIA-PACK-SPEC](../../design/MEDIA-PACK-SPEC.md) (DEC-BUILTIN-PACKS-20261130).
- Contracts: the three media schemas and `fixtures/media-*.json`.
- Design for the host side of install: `docs/design/S3-5-HOST-CRITICAL-PATH.md` (owned by `events-audio`).
- The Packs page's local event recap is defined in [EVENT-AUDIO-SPEC](../../design/EVENT-AUDIO-SPEC.md#local-match-recap), separately from Overview own-match history (MEM-006).
- Closed-alpha distribution scope is in the alpha entry of [DECISION-LOG](../../governance/DECISION-LOG.md); general-public rights remain an owner/rightsteam question.

## 6. Traps and lessons

- Install and activation are separate calls: `Store::install` returns only `installed` or `rejected`; a retry never re-runs activation (`docs/design/EVENT-AUDIO-SPEC.md` section 7.1, MEDIA-007).
- Ordinary ZIP tools cannot produce an acceptable package: the reader is deliberately narrow, so a re-zipped pack fails with a reason that means nothing to a player (`docs/design/PACKAGE-FORMAT-REVIEW.md` section 4).
- `Store::resolve` is an exact tier lookup. The "highest bound tier not above the occurrence" rule lives in the host prewarm table, not here (`docs/design/EVENT-AUDIO-SPEC.md` section 7.1).
- The store assumes one writer (the host's single-instance guard); an authoring tool must never write into a live store (`docs/design/EVENT-AUDIO-SPEC.md` section 7.1).
- Crash tests inject only at step boundaries; power loss and storage-cache failure are not demonstrated and need native evidence (`crates/kohbor-pack/src/store.rs` header, DEC-NATIVE-EVIDENCE).
- Identity: `container_sha256` is the transport and idempotency check; `descriptor_sha256` is the content identity. Request results are kept for the last 512 requests, then treated as new (`docs/design/PACKAGE-FORMAT-REVIEW.md` section 9, `docs/design/EVENT-AUDIO-SPEC.md` section 7.1).
- Local integrity never grants publisher or purchase authority, whatever the descriptor says, including package ids such as `store` or `system` (`crates/kohbor-pack/src/trust.rs`, MEDIA-008).
- Native WebM parsing checks declared size, tracks and duration only; real decodability comes from the renderer probe, which is a separate evidence class (`docs/design/EVENT-AUDIO-SPEC.md` sections 6 and 7.1).
- The crate does no file I/O for the event catalog: the caller loads `contracts/event-catalog.json`, so a stale catalog copy changes which IDs are inert (`crates/kohbor-pack/src/catalog.rs`, MEDIA-001).
- A document can lag the code: the review still says every binding needs a video and cites manifest 1.2.0, while 1.3.0 made the video optional; check the decision record first (`docs/design/PACKAGE-FORMAT-REVIEW.md`, DEC-PACK-AUDIO-OPTIONAL-VISUAL).

## 7. Who may write, how to claim, how to ask

- **Write.** One claim holder per write area in section 1; shared contracts, `product-identity.json`, generated files and the decision records go through the governance integration owner. Workers report what this card needs; they never edit it (`docs/domains/README.md` section 4).
- **Claim.** One file per claim in the coordination ledger outside the repository, written before the first write and closed by the lead (`docs/domains/README.md` section 4).
- **Ask.** Read this card and `state.json`; then a read-only consultant primed with the governing documents; message the claim holder only for in-flight facts; ask the owner for decisions, rights and taste (`docs/domains/README.md` section 3). Rights to pack audio are never decided by an agent.
- **Evidence classes** stay separate: source, synthetic, native, live, acoustic. A synthetic pack test is not native or acoustic evidence (`AGENTS.md`, MEDIA-PACK-SPEC MP-10).
