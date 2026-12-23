---
domain: commerce
tier: B
card_version: 9 # docs/domains/README.md
verified_at_commit: a992c131 # docs/domains/README.md
verified_on: 2026-12-23 # docs/domains/README.md
verified_by: "Reviewed all listed-artefact diffs since 423a115a; only ALPHA-LAUNCH changed and its full diff was read. No commerce write-area commits; current code/tests were inspected with targeted reads, not line by line. Not owner approval." # docs/domains/README.md
---

# Commerce: store, wallet, payments, entitlement

A map, not evidence. The delivery design remains a proposal; its proposed STORE changes are not applied to the SRS. Some scope decisions are recorded, while commerce implementation, production hosting, pricing and spend remain unauthorized (DEC-COMMERCE-INTENT; DEC-STORE-SCOPE; DEC-MON-MODEL-20261211).

## 1. Purpose and boundary

A design of pack delivery exists as an agent proposal, not an approved implementation specification (docs/design/STORE-PACK-DELIVERY.md). Its proposed STORE changes are not applied to the SRS; DEC-STORE-SCOPE records some choices. Nothing may be built, hosted, priced or paid for from this card or that document. Later owner of: store service, catalog, wallet, entitlement. Needs `account` (who buys), `packs` (what is sold, signature) and `release-ops` (hosting) (DEC-COMMERCE-INTENT; DEC-STORE-SCOPE; DEC-MON-MODEL-20261211).

Since 2026-12-12 the design also covers a deferred commerce module, three separate entitlements, an entitlement snapshot and a production hosting section. Nothing is built, hosted or priced; the seller, payment provider, tax and every spend remain the owner's choices (docs/design/STORE-PACK-DELIVERY.md; DEC-MON-MODEL-20261211; DEC-MON-SELLER-PAY-20261211; DEC-MON-HOSTING-SEQUENCE-20261211).

## 2. Owner intent (a statement, not a design)

- 2026-11-13, owner statement: Kohbor has a store system (none exists in the repository) and the owner plans to produce announcer packs in volume to earn revenue; rights and licensing are handled by the owner's rights team, an owner statement that is unverified and not a rights grant (DEC-COMMERCE-INTENT).
- 2026-11-14, owner request ("เขียนเอกสาร", relayed by the coordinating session): write the store and pack delivery design as a document only. This authorised that one document. It authorised nothing else and did not widen the agent policy for this domain (docs/design/STORE-PACK-DELIVERY.md).
- It authorises no payment provider, price, wallet or catalog implementation, hosting deployment, paid service or sale; later scope decisions do not authorize implementation or spend (DEC-COMMERCE-INTENT; DEC-STORE-SCOPE; DEC-MON-HOSTING-SEQUENCE-20261211).
- Engineering finishes pack production tooling first (DEC-COMMERCE-INTENT, safe interim).

## 3. Facts found in the repository

- Store, wallet and payments are deferred service capabilities; design exists, but implementation and operations need separate owner authorization (docs/product/FEATURE-CATALOG.md; DEC-COMMERCE-INTENT).
- A "Control: Store" destination (catalog, wallet, inventory, history) stays visible with an honest unavailable state and never gates local gameplay (docs/design/UX-SPEC.md section 2).
- Store service and sale remain unavailable; the Developer-mode preview maps to [StorePage](../../../apps/desktop/src/store/StorePage.tsx), with current owner gates in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (DEC-COMMERCE-INTENT; DEC-STORE-SCOPE; DEC-POSITIONING-20261125).
- The store UI is a Developer-mode preview with disabled buy and top-up controls; the roadmap records no backend, payments, prices, sale or wallet authority (apps/desktop/src/store/StorePage.tsx; apps/desktop/tests/store-skeleton.test.ts; docs/delivery/SPRINT-ROADMAP.md).
- CMP-ENTITLEMENT is a deferred design component; SUB-001 and WALLET-001/002 target M7/later, have no implementation references and remain NOT_RUN (docs/design/SDD.md; contracts/requirements.json).
- A new commerce backend or payment integration needs owner authorization and a product/contract decision; a build request does not authorize a paid service (docs/governance/DECISION-LOG.md; AGENTS.md).
- Integrity is not purchase entitlement; a local import never gains store authority (MEDIA-008). Recommended default for a later store: signature plus entitlement, no encryption (docs/design/PACKAGE-FORMAT-REVIEW.md section 7).
- The Kohbor account service is separate from the owner's earlier product. ALPHA-LAUNCH section 0 now describes a required-signin build and explicitly says its check was source-based, not end-to-end (docs/design/ACCOUNT-IDENTITY-REVIEW.md section 2.2; docs/design/STORE-PACK-DELIVERY.md; DEC-REQUIRED-SIGNIN-GATE-20261216; docs/design/ALPHA-LAUNCH.md section 0).

## 4. Blocked by

DEC-ACCOUNT-ORIGIN (production hosting; alpha/beta direction is in docs/design/BACKEND-STACK.md), DEC-PACK-CRYPTO (signed-pack trust), DEC-PRIVACY-LEGAL, DEC-PREMIUM (superseded for the pack relation by DEC-MON-PACK-RELATION-20261211), the seven open store decisions in section 13 (DEC-STORE-OFFLINE-POLICY, DEC-STORE-PAYMENT-PROVIDER, DEC-STORE-CURRENCY-TAX, DEC-STORE-REFUND, DEC-STORE-REVENUE-SHARE, DEC-STORE-RECORDS, DEC-STORE-TAKEDOWN), and the owner's rights review before public distribution (DEC-POSITIONING-20261125; DEC-REPLAY-INTEGRATION). The closed super-user alpha has its own scope in the alpha entry of [DECISION-LOG](../../governance/DECISION-LOG.md); it does not decide public rights or store sales. Build order and dependencies are in design section 12.

The 2026-12-22 owner note says no qualified legal or privacy review was commissioned; DEC-PRIVACY-LEGAL stays open and the before-public or before-paid items remain unreviewed (DEC-PRIVACY-LEGAL).

## 5. Questions for the owner

- DEC-STORE-SCOPE is partly decided: announcer packs first, then subscription and credits; buying and downloading require the account, with remaining details in the decision record (DEC-STORE-SCOPE; DEC-MON-HOSTING-SEQUENCE-20261211; DEC-MON-ACCOUNT-REQUIRED-20261211).
- DEC-STORE-HOSTING is provisional: alpha/beta hosting details are recorded; the production host and pack object storage remain open (DEC-STORE-HOSTING).
- Open: DEC-STORE-OFFLINE-POLICY, DEC-STORE-PAYMENT-PROVIDER, DEC-STORE-CURRENCY-TAX, DEC-STORE-REFUND, DEC-STORE-REVENUE-SHARE, DEC-STORE-RECORDS, DEC-STORE-TAKEDOWN (docs/design/STORE-PACK-DELIVERY.md section 13; contracts/decisions.json).
- Sixteen proposed STORE requirements, including the store-data allow-list, remain outside the SRS. The design assigns application to the governance lead after owner acceptance; Q-COM-1 tracks the missing acceptance record and the wording against the separate account-data allow-list (docs/design/STORE-PACK-DELIVERY.md; docs/requirements/SRS.md; docs/design/ACCOUNT-IDENTITY-REVIEW.md; [state.json](state.json)).

## 6. Artefacts

Governing proposal: [STORE-PACK-DELIVERY](../../design/STORE-PACK-DELIVERY.md). Hosting reference: [BACKEND-STACK](../../design/BACKEND-STACK.md). Alpha-scope reference: [ALPHA-LAUNCH](../../design/ALPHA-LAUNCH.md) and the alpha entry in [DECISION-LOG](../../governance/DECISION-LOG.md). Reads: the documents cited in section 3 (see [state.json](state.json)).

## 7. Who may write, how to claim, how to ask

Owned by `governance`. The agent policy for this domain stays questions-only (docs/governance/AGENT-REGISTRY.json); the 2026-11-14 design was a one-time owner authorisation for that document. Further design work needs the owner to say so, and then the policy may move to design-only. An agent may not price, build, host, create a provider account or key, or decide rights and licensing. Ask the owner for anything about price, provider, hosting or what is sold.
