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

- **Owns.** `crates/kohbor-pack` (descriptor, container reader, media profile checks, trust assessment, `Store`: install, activation, crash recovery, resolve, multi-pack loadout) and `crates/kohbor-pack-author` (tool `kohbor-pack-build`); the three media schemas and `fixtures/media-*.json` (`state.json`; `docs/domains/README.md`).
- `contracts/loadout.schema.json` is mapped as a source-of-truth artefact, but it is not a listed write area; shared contracts stay with the governance integration owner (`state.json`; `AGENTS.md`).
- **Format source and references.** `docs/design/MEDIA-PACK-SPEC.md` is the pack format source (MP-03, MP-06, MP-07, MP-09); `PACKAGE-FORMAT-REVIEW.md` and `EVENT-AUDIO-SPEC.md` remain references with stale claims listed in section 6. Sprint 2 and S3-8 are delivery references. Requirements: MEDIA-004, MEDIA-006, MEDIA-007, MEDIA-008 (`docs/design/MEDIA-PACK-SPEC.md`; `docs/design/PACKAGE-FORMAT-REVIEW.md`; `docs/design/EVENT-AUDIO-SPEC.md`; `docs/delivery/SPRINT-ROADMAP.md`).
- **Must not touch.** The event catalog and detectors, arbitration, native audio, and the host critical path (`events-audio`). Renderer pack panels (`ui-overlay`). Pack audio and banner sources: they live outside the repository under `packs-src:` and `lab:` and are never described by path here.
- **Interfaces.**
  - `events-audio`: builds the prewarm table from verified installed bindings, applies tier fallback, and passes observed own hero to `VariantSelector::select_for_hero` (`apps/desktop/src-tauri/src/media/prewarm.rs`, `apps/desktop/src-tauri/src/audio/engine.rs`; DEC-HERO-PACK-SNIPER-ULT).
  - `banner-lab`: hands a clip folder and a mapping file to `kohbor-pack-build`; output stays outside the repository.
  - `commerce`: owns the proposed Store-pack delivery design; local import integrity is not purchase entitlement, and no store service or sale is built (MEDIA-008; DEC-COMMERCE-INTENT; `docs/design/STORE-PACK-DELIVERY.md`).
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
- **Neighbour, decided:** DEC-BANNER-LAB-STYLE (banner format), DEC-STORE-SCOPE and DEC-MON-PACK-RELATION-20261211 (commerce and paid-pack boundaries; `contracts/decisions.json`).

## 3. Now / Next / Blocked

- Descriptor, container, media, trust, install, uninstall and resolution map to `crates/kohbor-pack/src/`; loadout schema and store adapter map to `contracts/loadout.schema.json`, `crates/kohbor-pack/src/catalog.rs` and `crates/kohbor-pack/src/store.rs` (MEDIA-004; DEC-HERO-PACK-SNIPER-ULT).
- Pack authoring and host inspection map to `crates/kohbor-pack-author`, `apps/desktop/src-tauri/src/media/` and [MEDIA-PACK-SPEC](../../design/MEDIA-PACK-SPEC.md) (S3-7).
- Hero-scoped lookup is carried into the prewarm table and selected against the observed own hero by the audio engine (`crates/kohbor-pack/src/store.rs`, `apps/desktop/src-tauri/src/media/prewarm.rs`, `apps/desktop/src-tauri/src/audio/engine.rs`; DEC-HERO-PACK-SNIPER-ULT).
- Signature and publisher authority remain open under DEC-PACK-CRYPTO; package integrity does not establish publisher authority.
- Cross-package banner add-ons remain unbuilt (DEC-PACK-BANNER-ADDON).
- Installed packs can be removed through `Store::uninstall` and `media_uninstall`; the store refuses active, committed or pending loadout/activation entries, and the host service refuses during an active match; pack and loadout changes wait for their real result and tell the Packs page when they end ([S3-5 section 4](../../design/S3-5-HOST-CRITICAL-PATH.md); [MEDIA-PACK-SPEC](../../design/MEDIA-PACK-SPEC.md) uninstall section; `crates/kohbor-pack/src/store.rs`; `apps/desktop/src-tauri/src/media/service.rs`).
- Catalog entries marked `proposed_unavailable` remain unavailable pending detector captures; catalog status alone is not live evidence (DEC-MULTI-PACK; `contracts/event-catalog.json`).
- Critical alerts still require authorized media (DEC-CRITICAL-MEDIA); current-build owner/native acceptance is pending in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (DEC-NATIVE-EVIDENCE).
- Store sale is a future Commerce phase: the delivery design is proposed, no service or sale is built, and paid-capability authority remains open; once bought or granted, a pack stays playable offline (DEC-COMMERCE-INTENT; DEC-STORE-SCOPE; DEC-MON-PACK-RELATION-20261211; DEC-MON-ENTITLEMENT-AUTHORITY; `docs/design/STORE-PACK-DELIVERY.md`; `docs/delivery/SPRINT-ROADMAP.md`).
- General-public rights review remains with the owner and rights team; no rights clearance is recorded (DEC-POSITIONING-20261125; DEC-COMMERCE-INTENT).
- DEC-BUILTIN-PACKS-20261130 specifies three bundled owner-installed packs and records that this conflicts with the unchanged real-person-voice exclusion in `AGENTS.md`; resolving that policy conflict remains owner work (DEC-BUILTIN-PACKS-20261130; `AGENTS.md`).
- Unverified: source/test claims outside the artefacts reviewed here and non-pack contract history remain unchecked (`tools/validate_domains.py`).

## 4. Open questions (no DEC id)

- No untracked questions; remaining package-format and rights questions are in the relevant decision records (`contracts/decisions.json`).

## 5. Artefacts

Machine list with `reviewed_sha256`: `state.json`. The multi-pack loadout contract and implementation map to `contracts/loadout.schema.json`, `crates/kohbor-pack/src/catalog.rs`, and `crates/kohbor-pack/src/store.rs` (DEC-MULTI-PACK). Key paths:

- Code: `crates/kohbor-pack/src` (`container.rs` strict ZIP reader, `store.rs` transactions, `descriptor.rs`, `media.rs`, `trust.rs`, `limits.rs`, `catalog.rs`), `crates/kohbor-pack-author/src` (`lib.rs`, `archive.rs`, `audio.rs`).
- Tests: `crates/kohbor-pack/tests` (hostile, descriptor/media, install/crash/activation, loadout/resolve/variants, trust/audio-only, units, Windows filesystem), plus store transaction/uninstall tests in `crates/kohbor-pack/src/store.rs` and `crates/kohbor-pack-author/tests`.
- Built-in pack host integration maps to `apps/desktop/src-tauri/src/media/builtin.rs` and the built-in section of [MEDIA-PACK-SPEC](../../design/MEDIA-PACK-SPEC.md) (DEC-BUILTIN-PACKS-20261130).
- The event engine's observed own-hero input maps to `apps/desktop/src-tauri/src/audio/engine.rs` (DEC-HERO-PACK-SNIPER-ULT).
- Contracts: the three media schemas and `fixtures/media-*.json`.
- Design for the host side of install: `docs/design/S3-5-HOST-CRITICAL-PATH.md` (owned by `events-audio`).
- The Packs page's local event recap is defined in [EVENT-AUDIO-SPEC](../../design/EVENT-AUDIO-SPEC.md#local-match-recap), separately from Overview own-match history (MEM-006).
- Closed-alpha distribution scope is in the alpha entry of [DECISION-LOG](../../governance/DECISION-LOG.md); general-public rights remain an owner/rightsteam question.
- Commerce pack delivery is a proposal mapped to `docs/design/STORE-PACK-DELIVERY.md` (DEC-COMMERCE-INTENT; DEC-STORE-SCOPE).

## 6. Traps and lessons

- Install and activation are separate calls: `Store::install` returns only `installed` or `rejected`; a retry never re-runs activation (`docs/design/EVENT-AUDIO-SPEC.md` section 7.1, MEDIA-007).
- Ordinary ZIP tools cannot produce an acceptable package: the reader is deliberately narrow, so a re-zipped pack fails with a reason that means nothing to a player (`docs/design/PACKAGE-FORMAT-REVIEW.md` section 4).
- Store lookup remains exact-tier; hero-scoped bindings prefer a matching observed hero over general bindings. The host prewarm table applies tier fallback, and the audio engine supplies own hero (`crates/kohbor-pack/src/store.rs`, `apps/desktop/src-tauri/src/media/prewarm.rs`, `apps/desktop/src-tauri/src/audio/engine.rs`; DEC-HERO-PACK-SNIPER-ULT).
- The store assumes one writer (the host's single-instance guard); an authoring tool must never write into a live store (`docs/design/EVENT-AUDIO-SPEC.md` section 7.1).
- Crash tests inject only at step boundaries; power loss and storage-cache failure are not demonstrated and need native evidence (`crates/kohbor-pack/src/store.rs` header, DEC-NATIVE-EVIDENCE).
- Identity: `container_sha256` is the transport and idempotency check; `descriptor_sha256` is the content identity. Request results survive uninstall within the last-512 window, and install IDs remain monotonic (`crates/kohbor-pack/src/store.rs`; `docs/design/EVENT-AUDIO-SPEC.md` section 7.1).
- Local integrity never grants publisher or purchase authority, whatever the descriptor says, including package ids such as `store` or `system` (`crates/kohbor-pack/src/trust.rs`, MEDIA-008).
- Native WebM parsing checks declared size, tracks and duration only; real decodability comes from the renderer probe, which is a separate evidence class (`docs/design/EVENT-AUDIO-SPEC.md` sections 6 and 7.1).
- The crate does no file I/O for the event catalog: the caller loads `contracts/event-catalog.json`, so a stale catalog copy changes which IDs are inert (`crates/kohbor-pack/src/catalog.rs`, MEDIA-001).
- Package documents lag the current pack contract: PACKAGE-FORMAT-REVIEW sections 4 and 10 still require a WebM per binding and call audio-only undecided; EVENT-AUDIO-SPEC section 7.1 still says health_danger is unapproved and does not cover descriptor 1.4.2/1.4.3. Follow MEDIA-PACK-SPEC for the current format and report the stale copies (DEC-PACK-AUDIO-OPTIONAL-VISUAL; DEC-CRITICAL-MEDIA; DEC-HERO-PACK-SNIPER-ULT).

## 7. Who may write, how to claim, how to ask

- **Write.** The PM and documentation agents it assigns may update this card and `state.json` under a claim; shared contracts, `product-identity.json`, generated files and decision records stay with the governance integration owner (AGENTS.md; `docs/domains/README.md` section 4).
- **Claim.** One file per claim in the coordination ledger outside the repository, written before the first write and closed by the lead (`docs/domains/README.md` section 4).
- **Ask.** Read this card and `state.json`; then a read-only consultant primed with the governing documents; message the claim holder only for in-flight facts; ask the owner for decisions, rights and taste (`docs/domains/README.md` section 3). Rights to pack audio are never decided by an agent.
- **Evidence classes** stay separate: source, synthetic, native, live, acoustic. A synthetic pack test is not native or acoustic evidence (`AGENTS.md`, MEDIA-PACK-SPEC MP-10).
