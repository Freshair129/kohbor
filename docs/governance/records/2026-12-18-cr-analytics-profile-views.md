# CR record: Analytics phase 2, Profile views Matches, Heroes, Records and Activity (UI-041 to UI-044), 2026-12-18

Status: **APPROVED by the owner on 2026-12-18 and applied.** Owner words (Thai, chat with the lead, relayed): after the lead listed the three terms of section 4 with a recommendation for each, the owner answered "อนุมัติตามแนะนำ". Drafted by an agent (governance-change route); recorded by an agent. No code is authorised by this record.

The full draft, with the data check behind the views, is `coord:reports/2026-12-18-cr-analytics-profile-views.md`. This record keeps only what was decided and applied.

## 1. What this CR does

| Item | Change |
| --- | --- |
| UI-041 (new, P1, M5) | Profile › Matches: the Matches section's library list (same rows, filters and open, parse, remove actions) scoped to the owner, under the scope chip. Acceptance AC-UI-041. |
| UI-042 (new, P1, M5) | Profile › Heroes: one row per hero played: matches, known wins and losses, unknown-result count, mean kills, deaths, assists, net worth and last hits, each with its match count; win rate only over known results. Acceptance AC-UI-042. |
| UI-043 (new, P1, M5) | Profile › Records: best and worst of net worth, last hits, kills, deaths, assists and hero damage with hero, date, match count and a link to the match; ties show the newest and the tie count. Acceptance AC-UI-043. |
| UI-044 (new, P1, M5) | Profile › Activity: a calendar heat grid of matches per day in local time with counts, totals and the left-out count for unknown dates. Acceptance AC-UI-044. |
| UI-028 | The built list becomes Matches and the Profile views Matches, Heroes, Records, Activity and Maps; Home, Heroes, Visual Lab and the Profile views Overview, Trends and Breakdown stay disabled. |
| UX-SPEC, PN-008, SDD allocation | Analytics paragraph amended; PN-008 and the SDD allocation list UI-041 to UI-044. |
| DEC-ANALYTICS-PARITY-20261211 | A dated amendment inserted as text (`contracts/decisions.json` was not re-serialized). |

## 2. Rules fixed by this CR

- No new threshold and no minimum number of matches: every figure shows the number of matches behind it.
- Unknown is "—", never zero; a win rate counts only matches with a known result.
- Local only: replay library rows and ready digests; no network request, no data about other players, no score, grade, rank or win probability.

## 3. Not in this CR

Profile Overview, Trends and Breakdown; Home; the Heroes section; Visual Lab; peers, chat and any name or word of another player; outside data, win probability and benchmarks; the "three habits" and their minimum samples; retention; class S views and any entitlement gate (CR-8 deferral stands); parser additions; any code. No threshold is proposed or changed.

## 4. What the owner signed

1. Phase 2 opened for the four Profile views with the UI-041 to UI-044 content.
2. Counts instead of a minimum number of matches (O-1).
3. The six values (net worth, last hits, K, D, A, hero damage) as the only metrics in Heroes and Records (O-2).

Signed in chat on 2026-12-18 ("อนุมัติตามแนะนำ").

## 5. Impact

Requirements: four new rows, one wording change to UI-028, no change to an existing threshold. Evidence: `new_build_status` NOT_RUN for all four; required classes synthetic and native; none has an implementation ref or receipt yet. Open for the build task: confirm where the Matches list takes the result of a match from, and measure the cost of reading many digests (1, 20 and 100 matches; no tuning in the MVP). The build is a separate task with its own claim (`apps/desktop/src/analytics/**`, domain `ui-overlay`). Rollback: revert the commit.
