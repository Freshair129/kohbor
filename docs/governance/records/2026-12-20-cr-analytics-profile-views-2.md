# CR record: Analytics phase 2, Profile views Overview, Trends and Breakdown (UI-046 to UI-048), 2026-12-20

Status: **APPROVED by the owner on 2026-12-20 and applied.** Owner words (Thai, chat with the lead, relayed): after the lead presented nine proposed values (O-1 to O-9) with a reason and an alternative for each, the owner answered "ตามเสนอทั้งหมด" ("as proposed, all of them"). Drafted by an agent (governance-change route); recorded by an agent. No code is authorised by this record.

The full draft, with the data check behind the views, is `coord:reports/2026-12-20-cr-analytics-profile-views-2.md`. This record keeps only what was decided and applied. The ids UI-046 to UI-048 are the next free ids at the time of applying (UI-045 is the passive voice indicator on the edge orb).

## 1. What this CR does

| Item | Change |
| --- | --- |
| UI-046 (new, P1, M5) | Profile › Overview: totals of the scope with wins, losses and unknown results, win rate over known results only; the three heroes with most matches (a tie goes to the newest match); the ten newest matches as win, loss or unknown; a link to Profile › Maps instead of a map of its own. Acceptance AC-UI-046. |
| UI-047 (new, P1, M5) | Profile › Trends: one of net worth, last hits, kills, deaths, assists and hero damage as a line over the matches of one patch in date order; every match a point; a moving average of the last five matches from the fifth match on. Acceptance AC-UI-047. |
| UI-048 (new, P1, M5) | Profile › Breakdown: results split by side, game mode, duration (under 30 minutes, 30 to under 45, 45 or more) and weekday in local time; role and lane listed as not available. Acceptance AC-UI-048. |
| UI-028 | The built Profile views become Overview, Matches, Heroes, Maps, Trends, Records, Activity and Breakdown; only Home, Heroes and Visual Lab stay disabled. |
| UX-SPEC, PN-008, SDD allocation | Analytics paragraphs amended; PN-008 and the SDD allocation list UI-046 to UI-048. |
| DEC-ANALYTICS-PARITY-20261211 | A dated amendment inserted as text (`contracts/decisions.json` was not re-serialized). |

## 2. Rules fixed by this CR

- No new threshold on a result and no minimum number of matches: every figure shows the number of matches behind it. The numbers of section 4 are display choices.
- Unknown is "—", never zero; a win rate counts only matches with a known result.
- Local only: replay library rows and ready digests; no network request, no data about other players, no score, grade, rank or win probability.
- Trends averages digest values and so needs one patch; Overview and Breakdown count matches and may span patches, with the scope chip naming them.

## 3. Not in this CR

Home and the "three habits" (their minimum samples are still the owner's); the Heroes section and one-hero pages; Visual Lab; a signature map inside Overview; peers, chat and any name or word of another player; outside data, win probability and benchmarks; retention; class S views and any entitlement gate (CR-8 deferral stands); role and lane splits (parser work); GPM and XPM; parser additions; any code.

## 4. What the owner signed (all as proposed)

| Id | Value |
| --- | --- |
| O-1 | Recent form: the 10 newest matches in the scope |
| O-2 | Favourite heroes: top 3 by number of matches, a tie to the hero of the newest match |
| O-3 | Moving average: the last 5 matches, drawn from the 5th match on, raw points always drawn |
| O-4 | Trends axis: match order by date, one patch at a time |
| O-5 | Duration rows: under 30 minutes, 30 to under 45, 45 or more |
| O-6 | Trends metrics: the same six values as Heroes and Records |
| O-7 | Overview does not embed the signature map; it links to Profile › Maps |
| O-8 | Breakdown splits: side, mode, duration, weekday; role and lane shown as not available |
| O-9 | Cost of reading digests: measure first, no tuning in the MVP |

## 5. Impact

Requirements: three new rows, one wording change to UI-028, no change to an existing threshold. Evidence: `new_build_status` NOT_RUN for all three; required classes synthetic and native; none has an implementation ref or receipt yet. Open for the build task: confirm that `game_mode` and the owner's side reach the digest the renderer reads and whether a mode id has a name in Kohbor's own game data (if not, the mode split shows "not available" and the rest stands); measure the cost of reading many digests (1, 20 and 100 matches; no tuning in the MVP). The build is a separate task with its own claim (`apps/desktop/src/analytics/**`, domain `ui-overlay`). Rollback: revert the commit.
