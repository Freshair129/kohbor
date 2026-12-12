---
domain: commerce
tier: B
card_version: 6
verified_at_commit: 7d7375a0
verified_on: 2026-12-12
verified_by: "Claude lead session; read of listed source changes, not human or owner approval"
---

# Commerce: store, wallet, payments, entitlement

A map, not evidence. The delivery design exists as a proposal; nothing is built.

## 1. Purpose and boundary

A design of pack delivery exists as an agent proposal, not owner approved (docs/design/STORE-PACK-DELIVERY.md). No requirement is applied, no decision about it is closed, and payments are not designed. Nothing may be built, hosted, priced or paid for from this card or from that document. Later owner of: store service, catalog, wallet, entitlement. Needs `account` (who buys), `packs` (what is sold, signature) and `release-ops` (hosting).

Since 2026-12-12 the design also covers a deferred commerce module, three entitlement kinds, the entitlement snapshot and a production hosting section, still design-only: nothing built, hosted or priced; provider, seller, tax and every spend are the owner's (docs/design/STORE-PACK-DELIVERY.md; DEC-MON-MODEL-20261211; DEC-MON-SELLER-PAY-20261211).

## 2. Owner intent (a statement, not a design)

- 2026-11-13, owner statement: Kohbor has a store system (none exists in the repository) and the owner plans to produce announcer packs in volume to earn revenue; rights and licensing are handled by the owner's rights team, an owner statement that is unverified and not a rights grant (DEC-COMMERCE-INTENT).
- 2026-11-14, owner request ("เขียนเอกสาร", relayed by the coordinating session): write the store and pack delivery design as a document only. This authorised that one document. It authorised nothing else and did not widen the agent policy for this domain.
- It authorises no payment provider, price, wallet, catalog, account requirement for buying, hosting, paid service or sale of any pack (DEC-COMMERCE-INTENT).
- Engineering finishes pack production tooling first (DEC-COMMERCE-INTENT, safe interim).

## 3. Facts found in the repository

- Store, wallet and payments are a later service that needs separate design and operational authorization (docs/product/FEATURE-CATALOG.md, capability table).
- A "Control: Store" destination (catalog, wallet, inventory, history) stays visible with an honest unavailable state and never gates local gameplay (docs/design/UX-SPEC.md section 2).
- Store commerce remains undecided; the Developer-mode preview maps to [StorePage](../../../apps/desktop/src/store/StorePage.tsx), with current owner gates in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (DEC-COMMERCE-INTENT; DEC-POSITIONING-20261125).
- No code exists beyond that: CMP-ENTITLEMENT is not scheduled (docs/design/REMAINING-SYSTEM-DESIGN.md section 4; DEC-PREMIUM deferred); SUB-001, WALLET-001 and WALLET-002 are deferred (M7) and the proposed store requirements live only in the design (DEC-MON-HOSTING-SEQUENCE-20261211).
- New account or payment services need a product or contract decision, and no paid service follows from a build request (docs/governance/DECISION-LOG.md; AGENTS.md).
- Integrity is not purchase entitlement; a local import never gains store authority (MEDIA-008).
- Recommended default for a later store: signature plus entitlement, no encryption (docs/design/PACKAGE-FORMAT-REVIEW.md section 7).
- The Kohbor account service shares nothing with the owner's earlier product (docs/design/ACCOUNT-IDENTITY-REVIEW.md section 2.2).

## 4. Blocked by

DEC-ACCOUNT-ORIGIN (production hosting; alpha/beta hosting is recorded in docs/design/BACKEND-STACK.md), DEC-PACK-CRYPTO (signed packs), DEC-PRIVACY-LEGAL, DEC-PREMIUM (deferred), the nine open store decisions in design section 13, and the owner's rights review before public distribution (DEC-POSITIONING-20261125; DEC-REPLAY-INTEGRATION). The closed super-user alpha has its own scope in the alpha entry of [DECISION-LOG](../../governance/DECISION-LOG.md); it does not decide public rights or store sales. Build order and dependencies are in design section 12.

## 5. Questions for the owner (all are open decisions)

DEC-STORE-SCOPE (what is sold, account to buy, relation to premium), DEC-STORE-HOSTING (provisional: the hosting part is decided for the alpha, R2 versus Supabase Storage and production hosting are open), DEC-STORE-OFFLINE-POLICY, DEC-STORE-PAYMENT-PROVIDER, DEC-STORE-CURRENCY-TAX, DEC-STORE-REFUND, DEC-STORE-REVENUE-SHARE, DEC-STORE-RECORDS, DEC-STORE-TAKEDOWN. Recommended defaults, where the design has one, are in its section 13. Q-COM-1 in [state.json](state.json) is the follow-up for governance.

## 6. Artefacts

Governing proposal: [STORE-PACK-DELIVERY](../../design/STORE-PACK-DELIVERY.md). Hosting reference: [BACKEND-STACK](../../design/BACKEND-STACK.md). Alpha-scope reference: [ALPHA-LAUNCH](../../design/ALPHA-LAUNCH.md) and the alpha entry in [DECISION-LOG](../../governance/DECISION-LOG.md). Reads: the documents cited in section 3 (see [state.json](state.json)).

## 7. Who may write, how to claim, how to ask

Owned by `governance`. The agent policy for this domain stays questions-only (docs/governance/AGENT-REGISTRY.json); the 2026-11-14 design was a one-time owner authorisation for that document. Further design work needs the owner to say so, and then the policy may move to design-only. An agent may not price, build, host, create a provider account or key, or decide rights and licensing. Ask the owner for anything about price, provider, hosting or what is sold.
