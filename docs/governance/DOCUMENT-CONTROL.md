---
title: "Document Control and Baseline Governance"
doc_id: "DOCUMENT-CONTROL"
status: draft
version: "0.3.8"
updated: "2026-11-21"
owner_role: "Product owner and engineering lead; people not assigned"
approval_status: "not_approved"
---

# Document Control and Baseline Governance

## 1. Status and intended use

This package specifies **Kohbor / เกาะเบาะ**, the desktop companion name selected by the owner. It is a reviewable extracted baseline, not approval of all requirements, an exhaustive reverse-engineering certification or an implementation receipt. No application has been built or run from this package. All new-application verification begins **NOT_RUN**.

DEC-BASELINE identifies the normalized target extracted from supplied reference material reviewed on 2026-11-10, including reference snapshot `0f7ccd768bf18faa7dca36256470008c2a5f9c81`. A local-recording owner issue was also reviewed that day; mutable issue text is outside that snapshot. The package removes source product/module branding, links and assets. It supplies no existing binary, private signing key or inherited compatibility promise.

Version 0.2.0 makes the product, requirements, design and verification responsibilities explicit. It preserves the 85 existing requirement IDs and their behavior, scopes, acceptance predicates and evidence status. It adds product-need traceability and document context. It does not close an open model, protocol, visual-design or operational decision by renaming a document.

## 2. Documents and semantic authority

1. Explicit decisions authorized by the current owner govern changes to this new product. Record the decision, affected need/requirement IDs and approval that actually occurred.
2. The [PRD](../product/PRD.md) governs product purpose, user needs, scope, priority and outcomes. The [SRS](../requirements/SRS.md) governs the corresponding verifiable software obligations. These are parts of one versioned baseline, not competing specifications.
3. The SAD, SDD, ICD, DDD, UX, security/privacy and NFR documents elaborate those obligations within their stated responsibility. A frozen design cannot add a new product permission or relax a requirement.
4. Test plans, fixtures, prototypes, source code and agent instructions implement or verify the baseline; they cannot independently change it.

Accepted decisions must be incorporated into every affected artifact. A contradiction between a product need, SRS row, normative design elaboration or contract is a baseline defect: stop the affected integration and reconcile it. Unrelated work can continue. Do not use this ordering to silently discard the inconvenient side of a contradiction.

### Structured representations

[requirements.json](../../contracts/requirements.json) is the structured authoring representation of the **same** atomic requirements embedded in the SRS. It is not a higher authority than the human document. The rendering tool updates only the marked atomic section and generates [RTM.csv](../requirements/RTM.csv) plus [Gherkin designs](../../acceptance/scenarios.feature). The handwritten SRS context remains in SRS.md. A mismatch fails package validation.

[product-needs.json](../../contracts/product-needs.json) mirrors the stable PRD need IDs and requirement mappings. [decisions.json](../../contracts/decisions.json) records the open-decision data used with the decision log. These records must agree with their human documents.

The requirements registry format is 1.3.0: 1.2.0 added diagram references and 1.3.0 adds the planning field `target_milestone`. Version 0.3.2 changes one runtime schema incompatibly (own-snapshot 1.0.0 → 2.0.0, per-field availability) and adds runtime-status, user-settings and settings-patch 1.0.0 (runtime-status advanced to 1.1.0 on 2026-11-12 with an additive `events` domain); no application has shipped, so no reader of the retired version exists. Version 0.3.3 changes event.schema incompatibly (1.0.0 → 2.0.0: `instance_id`, `session_id`, catalog-bound `event_type`, closed payload additions), advances media-manifest to 1.1.0 (optional `identity_audio_path`) and adds event-catalog, audio-outcome and media-install request/result 1.0.0. Version 0.3.4 adds the DEC-VISUALS proposal and contracts/design-tokens.json 0.1.0 without changing runtime schemas. Version 0.3.5 starts M0: it freezes the technical identity and adds the first source code (`crates/`) with its own tests. Version 0.3.6 adds the Tauri desktop host (`apps/desktop`). The evidence-support schema pins this package's spec version, 0.3.6; this is a baseline binding, not a new application wire protocol.

## 3. Controlled vocabulary

| Term | Meaning |
| --- | --- |
| MUST / SHALL | Required for the requirement's stated scope |
| SHOULD | Recommendation; an evidenced alternative may meet the same obligation |
| MAY | Delegated choice within constraints |
| inherited target | Requirement extracted from reference decisions; new implementation still needs evidence |
| proposed normalization | Neutral field, enum or protocol shape awaiting the named freeze decision |
| delegated decision | Engineering may choose within existing product constraints and record rationale |
| observed | Supplied by an admitted source at a recorded time |
| inferred / estimated | Derived by a named method; never presented as directly observed |
| unknown / stale | No admitted value / prior value no longer current; neither means zero or safe |
| complete session | Supported start, end and outcome under the finalized completion contract |
| base / premium | Presentation capabilities; neither grants additional data or consent |
| certified configuration | Exact configuration with recorded qualifying evidence |

Requirement status, implementation status, execution result and owner approval are separate. Evidence statuses are NOT_RUN, PASS, FAIL, SKIP and INDETERMINATE. SKIP and INDETERMINATE do not satisfy a mandatory gate. A requirement can be mandatory while its implementation is absent.

## 4. Change control

For a behavioral change record: decision ID, date, decision-maker, reason, alternatives, PN/SRS IDs, design/contracts/tests affected, migration/rollback impact and actual approval status. Update the PRD/SRS baseline and structured counterparts together; regenerate views and validate links, mappings and fixtures. Preserve deprecated IDs and keep a changelog.

For frozen API/event contracts, incompatible semantic changes require a major version; compatible additions require minor; explanatory corrections may be patch. An expanded data/consent boundary requires a new explicit decision even if wire-compatible. Never invent `approved_by`, an approval date or a result receipt.

Before approving a baseline, review product scope, requirement completeness/testability, architecture feasibility, interface maturity and verification coverage. Assign actual reviewers when available. A document review does not authorize public release, prove native behavior or approve unresolved scope.

## 5. Readiness and open work

| Area | Current maturity | What must happen before affected implementation/acceptance |
| --- | --- | --- |
| PRD/SRS and traceability | Draft, internally checkable | Product/engineering review and controlled correction of gaps |
| Game-state intake (M1) | Proposed specification and schemas | DEC-GSI-INTAKE capture-spike confirmation and owner acknowledgement |
| Events and audio (M2) | Proposed specification, catalog and schemas | DEC-EVENT-AUDIO review (mute semantics acknowledged and DEC-HEALTH-DANGER decided 2026-11-11) |
| Interfaces and media trust | Draft contracts, partial schemas | DEC-INTERFACES and DEC-PACK-CRYPTO protocol freeze |
| Original UX | Behavioral/layout specification | DEC-VISUALS annotated designs and measured Windows evidence |
| Local models, game catalogs and risk evidence | Requirements present; artifacts not qualified | Named model/data/risk decisions and held-out evidence |
| Voice buffers, completion and retention | Constraints specified; design choices open | DEC-VOICE-BUFFER, DEC-SESSION, DEC-RETENTION |
| Optional services/commercial authority | Extension/deferred boundaries | Explicit contract, service ownership and authorization |
| App validation and distribution | NOT_RUN, not approved | Required native/live/acoustic/resource receipts and release decision |

The 92 rows are the registered inventory, not a proof that every possible source behavior has been extracted. Design annexes elaborate these rows; review any unmatched normative clause as a coverage gap before claiming completeness. Do not expand scope to resolve a documentation ambiguity.

## 6. Reading conventions and standards

PRD, SRS, SAD/SDD, interface/data design, test/UAT plans and traceability are deliberately tailored document roles. The directory names and Markdown format are project choices. This package is informed by conventional requirements and architecture documentation practice; it does not assert a formal standards-conformance assessment.

Schemas provide neutral shapes and closed allowlists, not complete production protocols. Authentication, duplicate-key rejection, bounds, canonicalization, races, clocks and semantic comparisons also need design and executable tests. Read the [ICD](../design/ICD.md), [decision log](DECISION-LOG.md) and [risk register](RISK-REGISTER.md) before freezing an affected interface.

Where information is incomplete, resolve the named decision into a concrete neutral specification. No original repository or hidden historical document is required to understand an obligation already stated here.

### 6.1 Coordination-ledger files and promoted records

1. A coordination-ledger file (`coord:`, outside the repository) that holds an owner approval, acceptance or decision text on which a requirement, decision record, specification or code depends is promoted: copied unchanged into `docs/governance/records/YYYY-MM-DD-<slug>.md` with a first provenance line (coord path and sha256 of the original) and linked in INDEX section 12.
2. Large or binary design bundles and governing agent reports that the repository cites are listed in the INDEX "External records" table without being copied. Handovers, morning summaries, past release checklists, RCAs after the fix, translations, generated pages, scripts, run folders and evidence corpora stay in the ledger and are not indexed.
3. A repository document cites a coord file only through the logical root `coord:`, never an absolute drive path. A coord file is not evidence of approval by itself.
4. Once a decision text is transcribed into DECISION-LOG and decisions.json, the coord original may carry a first line "transcribed into <DEC id> on <date>; the repository record governs" (a ledger edit by the lead).

## Change record for DEC-GSI-LOCAL-SESSION-20261223 (2026-12-23, same baseline version)

The 2026-12-23 owner decision (recorded by an agent) adds DEC-GSI-LOCAL-SESSION-20261223: a game whose payloads name no match is followed as a local session with no match-history entry. GSI-INTAKE-SPEC section 6 gains the local-session row and the row for a missing match id after leaving or restarting, and DDD names both session-start evidences. PN-002; DATA-004, MEM-006 and UI-002 keep their text. No contract, schema or diagram changes, and the runtime-state format is unchanged, so no migration; rolling back restores the earlier behavior. Native and live evidence remain NOT_RUN.

## Change record for DEC-MEASURE-HEALTH-20261221 (2026-12-21, same baseline version)

Governance assigns requirement ids for the P-HEALTH-only approval recorded as DEC-MEASURE-HEALTH-20261221: product need PN-024 and requirements MEASURE-001 (separate default-off consent), MEASURE-002 (closed event DTO and send gate) and MEASURE-003 (revoke, delete and installation id rotation) under CMP-ONLINE and CMP-PERFORMANCE, with verification procedure TP-20. The ids are an agent draft for the owner's review; their target milestone M5 and the split into three requirements are the drafting agent's entries, not owner picks. SECURITY-PRIVACY gains a P-HEALTH row in the route matrix and a short consent section, and its diagnostics row names the one exception; the PRD, SDD allocation and TEST-PLAN are aligned. SRS, RTM and Gherkin are regenerated from the registry. The other three purposes stay not approved and have no id; DEC-RETENTION and DEC-PRIVACY-LEGAL stay open; no code is authorised. Evidence is NOT_RUN.

## Change record for DEC-BENCHMARKS-BRACKET-20261221 (2026-12-21, same baseline version)

The 2026-12-21 owner decision (recorded by an agent) adds DEC-BENCHMARKS-BRACKET-20261221 and requirement STATS-005 under PN-008 and CMP-READMODEL: a separate default-off opt-in `benchmarks_bracket_on` that adds the player's chosen bracket (1–8) to the OpenDota hero benchmarks request. STATS-002 and the PRD and SECURITY-PRIVACY wording for the pick-card route now state that the approved ceiling allows an optional manually selected bracket while the current implementation sends the own hero ID only; sending a bracket on that route needs an owner-approved change request and a consent specification naming the field. HERO-BENCHMARKS, SDD allocation, product-needs, SRS, RTM and Gherkin are aligned. No diagram changes (DGM-005 lists no benchmarks field). Provider terms for OpenDota remain open; native and live evidence remain NOT_RUN.

## Change record for DEC-MIXER-APPLY-LOG-20261213 (2026-12-13, same baseline version)

The owner decision in chat 2026-12-13 ("อนุญาตฟิลด์เพิ่ม ร่างแก้ MEDIA-009", recorded by the lead; the wording is an agent draft pending the owner's confirmation) adds DEC-MIXER-APPLY-LOG-20261213 and amends MEDIA-009 and AC-MEDIA-009 to list the permitted log fields, including two timing lines per slider or mute apply, so that the UI-011 100 ms bound can be measured from the app log. SRS and Gherkin are regenerated from the registry; the RTM is unchanged. No threshold is added and no pass or fail logic is added. Runtime and native evidence remain NOT_RUN; the T3 code is not merged.

## Change record for DEC-ANALYTICS-PARITY-20261211 (2026-12-11, same baseline version)

The 2026-12-11 owner approval of the Analytics design adds DEC-ANALYTICS-PARITY-20261211, amends UI-021 and UI-023 (and UI-022 and UI-024 for placement only) and adds UI-028 to UI-036 under PN-008 for phases 0 and 1: the section frame, the ten-tab match page, the Overview, Scoreboard, Log, Graphs and Maps tabs, Profile › Maps and the visual module contract. The owner approved the design on 2026-12-11 and later confirmed the requirement wording, which is an agent draft (“ยืนยันข้อกำหนดตามที่แนะนำ”; record `governance/records/2026-12-11-analytics-parity-owner-confirmation.md`). DEC-ANALYTICS-LAYOUT and DEC-MATCH-SUMMARY carry an amendment note. Both owner records are promoted under section 6.1 and the design bundle is listed in the INDEX. SRS, RTM, Gherkin, PRD, SDD, UX-SPEC, the domain state and DGM-017 (source, image and validation entry) are aligned. DEC-RETENTION and DEC-PRIVACY-LEGAL stay open and untouched; no threshold is added. Runtime and native evidence remain NOT_RUN.

## Change record for DEC-LAB-DEBUG-CLIPS (2026-12-11, same baseline version)

The owner decision in chat 2026-12-11 (relayed by the lead, recorded by an agent; pending formal baseline entry) adds DEC-LAB-DEBUG-CLIPS and requirement LAB-002 (Lab-only scoreboard debug clips: two launch switches, local only, unredacted, stop at a 1 GB cap without deletion) under PN-002 and CMP-RECORDER, with verification procedure TP-18. SECURITY-PRIVACY, DDD and KOHBOR-LAB are aligned; LAB-001 is unchanged. SRS, RTM and Gherkin are regenerated. No diagram changes. LAB-002 evidence is NOT_RUN in the registry; synthetic tests exist but no receipt is bound to a commit.

## Change record for DEC-REPLAY-AUTOFETCH (2026-11-27, same baseline version)

The 2026-11-27 owner-approved CR-REPLAY-AUTOFETCH adds DEC-REPLAY-AUTOFETCH and requirement MEM-008 (opt-in replay fetch via OpenDota and Valve's replay host, off by default, automatic at match end, download deleted after parse), and amends MEM-007's no-network rule and UI-002's match ID use to allow that fetch only. REPLAY-PIPELINE and UX-SPEC are aligned. SRS, RTM and Gherkin are regenerated. No diagram changes. Runtime and native evidence remain NOT_RUN.

## Change record for DEC-POSTGAME-BREAKDOWN (2026-11-27, same baseline version)

The 2026-11-27 owner-approved CR-POSTGAME-BREAKDOWN adds DEC-POSTGAME-BREAKDOWN and amends UI-002's post-game summary: result banner with the match ID, hero header with opt-in benchmark comparison, final inventory, Summary/Timeline/Replay tabs, hero cards that keep their last observed state, and Stage 2 embedding the UI-023 summary blocks. The rule that raw match IDs are never displayed is replaced for the post-game summary only; they are still never logged or persisted from GSI. UX-SPEC and REPLAY-PIPELINE are aligned. SRS, RTM and Gherkin are regenerated. No diagram changes. Runtime and native evidence remain NOT_RUN.

## Change record for DEC-MATCH-SUMMARY (2026-11-26, same baseline version)

The 2026-11-26 owner-approved CR-MATCH-SUMMARY adds DEC-MATCH-SUMMARY and requirement UI-023 (Analytics match summary tab) under PN-008 and CMP-READMODEL, and moves the summary view-model files from UI-021's implementation references to UI-023. SRS, RTM and Gherkin are regenerated from the structured requirements. No diagram changes. Runtime and native evidence remain NOT_RUN.

## Change record in version 0.3.7

The 2026-11-21 owner-approved CR-ORB-MIXER updates DEC-EDGE-ORB and DEC-PICK-STATS, adds UI-011 and MEDIA-009, revises UI-009/UI-010/STATS-002/003, and updates PN-013/014. SRS, RTM and Gherkin are regenerated from the structured requirements. Draft Bar projection advances to 1.2.0 for picked-hero strike-out via 5b. Diagram sources remain unchanged pending offline regeneration. Runtime and native evidence remain NOT_RUN.

## Diagram control in version 0.3.1

The diagram catalog owns view IDs, purposes, document/requirement mappings and guard notes; `.mmd` files own editable figures. SVG and atlas HTML are generated views and must match source hashes. Each diagram describes the same draft baseline, not a new approved requirement or permission. Keep source, image, notes and RTM consistent; review the governing text whenever an arrow, branch or transition changes. Render success is not semantic correctness or application evidence.
