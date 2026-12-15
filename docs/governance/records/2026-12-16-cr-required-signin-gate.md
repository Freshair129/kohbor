# CR draft: Required sign-in gate (CORE-001 and related text), 2026-12-16

Status: **DRAFT. The owner's six statements of 2026-12-16 are recorded as decisions (section 2); the text of this change request and the requirement edits that follow from it are NOT yet read or approved by the owner.** Drafted and applied to the documents by an agent (governance-change route); recorded by an agent. No code, build, release, push or spend is authorised by this record. An agent review is not an owner approval.

Owner's request, as relayed by the lead session (English paraphrase; the original Thai of 2026-12-16 was not available to this session): the app should require sign-in; whoever downloads it must have a signed-in account to use it, as the player's reference product (Highground) does. Six answers to the plan's open questions were then relayed in the same terms (section 2). Machine record: `DEC-REQUIRED-SIGNIN-GATE-20261216` in `contracts/decisions.json`; human record in `docs/governance/DECISION-LOG.md`.

Sources read: `coord:reports/2026-12-15-required-signin-build-plan.md` (design and build plan; its section 4 is the outline of this CR, sections 1.3 and 1.4 the live-match and gate-scope rules, section 2 the state machine and the Thai screen proposals) and `coord:reports/2026-12-15-audit-decision-pack.md`; `DEC-AUDIT-PACK-A-20261215` (decided: D11 30 days, D8 Google only during alpha, D6 random installation id). The plan's statements about code were read by its author on `origin/main` at `f7ad6247`; this session read no code.

## 1. What this CR does

| Item | Change |
| --- | --- |
| CORE-001 | Statement, failure behavior and acceptance now say what the gate is: 30-day offline validity counted from the last successful online refresh; the revoked and expired states; the live-match deferral; the gate scope (what stops, what never stops); a clock set back counts as expired validity; the build-flag trigger replaces "when the online service is released". Open dependencies add DEC-MON-AGE-20261211 and DEC-SIGNIN-FALLBACK. |
| PRD rule 1 | Same trigger edit, plus one sentence for validity and revocation. |
| ACCOUNT-005 | Sign-out is refused during a match; the sign-in screen it returns to follows the gate rules. |
| ACCOUNT-006 | "Without prompting" is limited to the offline validity period; when it has run out CORE-001 applies. |
| SRS persona table and scope paragraph | The "Guest player" row becomes "Signed-in player, offline"; "Guest team-status sharing" becomes team-status sharing between signed-in players. |
| SECURITY-PRIVACY | Rule 14 amended: validity is a time limit on offline use and its expiry shows a sign-in-needed screen; the deferred-until-release clause in the account paragraph is replaced by the flag trigger. |
| ACCOUNT-REGISTRATION-UX | A1, A1b, A1c and the website headline gain a dated required-sign-in reading; section 6.11 adds the gate screens G1 to G10 with the plan's Thai wording, **marked as not reviewed by a native Thai speaker**. |
| TEST-PLAN, NFR, UAT-PLAN | TP-01 trades "guest" profiles for never-signed-in profiles and adds the new cases (TP-01a to TP-01h); the NFR matrix and UAT-01 follow. |
| FEATURE-CATALOG, DEC-SIGNIN-FALLBACK, DEC-MON-ACCOUNT-REQUIRED-20261211 | Trigger wording updated; the stale "players without Google stay guests" interim is marked impossible; a dated amendment is appended to the parent decision. |
| `contracts/requirements.json` | CORE-001, ACCOUNT-005, ACCOUNT-006 edited by text; SRS, RTM and scenarios regenerated with `tools/render_requirements.py`. No new requirement id, no new implementation or evidence reference (verification stays NOT_RUN). |

## 2. The owner's six statements (decided 2026-12-16, relayed by the lead)

1. **O1 and O2, trigger.** Sign-in becomes required before use. The gate ships as the Cargo feature `required-signin`, **off by default in code on main**, and is **turned on for the next alpha build (alpha.6) only after slices S3 to S5 pass and the owner has run a native test.**
2. **D8 for the alpha, no allow-list.** Any Google account may sign in. There is no allow-list of approved testers now; one is not requested and would be a new feature. Google only for the alpha, as already fixed.
3. **O3, scope.** While gated, the whole control UI and all player-facing outputs (overlay, orb, HUD, draft strip, timers, announcer, voice, alerts) stop. Intake, the tray, Quit and the updater never stop. Local data on disk is kept.
4. **O4, live match.** The gate never locks during a match (Draft to PostGame); the lock is deferred to the end of PostGame. The sign-in browser is never opened during a match. Sign-out is refused during a match.
5. **O5, provider.** Supabase Auth now; the gate logic is provider-neutral.
6. **D11, offline validity.** 30 days from the last successful online refresh (already decided in DEC-AUDIT-PACK-A-20261215).

The owner's statements are the only approval recorded here.

## 3. Not decided and not touched

- Lawyer items: D1 lawful basis, D9 minimum age, D10 terms and privacy notice, and Part B and Part C of the audit pack. The terms, age-band and consent screens (plan slice S7) are out of scope; no wording is proposed.
- Whether a second sign-in provider is added before the public opening (D8 beyond the alpha).
- The migration policy for installed alpha testers (plan section 3): the plan's proposal (signed-in testers grandfathered once; guests meet G10 then G1) is **not** recorded as decided.
- The milestone mismatch of ACCOUNT-005 and ACCOUNT-006 (M6, extension) against CORE-001 (M1, mvp). Text is aligned; milestones are not changed.
- The numbers the plan proposed beyond the 30 days: the three-day "near the end" notice (G4b) and the 24-hour clock-set-back tolerance are proposals in the plan and appear in this record only as proposals; they are not requirement thresholds.
- ACCOUNT-002 (a line saying the gate reads only the account id and session state), the Rule 26 successor note, ALPHA-LAUNCH and the alpha acceptance list.
- Any code, release, signing, push, pull request or merge.

## 4. Impact

Requirements: no new id; CORE-001, ACCOUNT-005 and ACCOUNT-006 change in text and acceptance. Thresholds: none changed (30 days is the owner's number from DEC-AUDIT-PACK-A-20261215). Evidence: `new_build_status` stays NOT_RUN; required classes unchanged (CORE-001 keeps synthetic, native, live). Tests later (plan slices): synthetic table-driven gate tests with an injected clock; native Lab-exe run; the live-match case needs a fresh owner go-ahead and cannot be claimed from a replay. Rollback: revert the commit; the flag is off in code, so nothing ships by this text alone.

## 5. What the owner must read and sign

1. That sections 1 and 2 state what he said and nothing more.
2. The CORE-001 statement and acceptance as edited (they name the flag and alpha.6).
3. The Thai screen wording G1 to G10 in ACCOUNT-REGISTRATION-UX 6.11 (machine-drafted; needs a native reader).
4. Which of the section 3 items he wants next.

No signature is recorded yet.
