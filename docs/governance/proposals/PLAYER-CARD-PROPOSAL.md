---
title: "Player card proposal"
doc_id: "PROPOSAL-PLAYER-CARD"
version: "0.1.0"
status: "draft"
updated: "2026-12-03"
owner: "Product owner"
approval_status: "not_approved"
authority: "Agent proposal for a new requirement. The owner said in chat on 2026-12-03 that a player card is a must have and that both kinds are wanted (live in-match card and a professional-player style card). Requirement ids are provisional; the requirements baseline, PRD and SRS are owner-reserved and unchanged."
---

# Player card proposal
Status: PROPOSAL by the PM agent, not approved, no repo edit. Owner words 2026-12-03: "must have player card"; scope answer: BOTH kinds (live in-match player card, and the professional-player style card from the reference screenshot).

## Finding from the repo (read, not run)
- UX-SPEC (docs/design/UX-SPEC.md lines 56, 102, 106) and SRS line 940: the Live field already uses the shared full hero-card structure for all ten players; there is no separate own-hero card. A "live player card" overlaps with this hero card. Observed per-player fields: level, alive/respawn, K/D/A, LH/DN, gold, HP, mana %, abilities, items, backpack, TP, neutral, admitted GPM/XPM (own hero from GSI; others only what the source admits).
- No requirement, spec or data source exists for a professional-player card (rating, role, team, price strip).
- DEC-DRAFT-BAR: player names stay memory-only; player history is a pseudonymous local table, off by default pending privacy text review (DECISION-LOG line ~343).

## Proposed requirement drafts (ids provisional; the lead assigns final ids)
PN-new-A  Live player card: each of the ten Live cards carries a player identity layer (slot, team side, role if known, name only when the source admits it and privacy rules allow), with the stat grid from UX-SPEC 4.0. Every value has an evidence class (source/synthetic/native/live); unknown shows "—", never 0.
PN-new-B  Professional-player card: a profile card (portrait, name, team, role, rating-like stats) for named professional players. BLOCKED until the owner decides: data source and licence, portrait/image rights, whether any rating is computed by Kohbor (it cannot be measured by the app), and privacy treatment for real people.
Acceptance sketch for A: given each state (live, dead, unknown field, stale), the card shows only admitted values with class tags; no invented numbers.

## Decisions needed from the owner
1. Treat A as part of the hero card (recommended, no new card shape) or as a separate card.
2. For B: data source (e.g. a public API), image rights, who is shown (pros only?), and whether to compute any rating.
3. Name display for enemies under DEC-DRAFT-BAR (memory-only) in live play.
