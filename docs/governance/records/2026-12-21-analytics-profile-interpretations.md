# Record: owner acceptance of nine build interpretations of the Analytics Profile views, 2026-12-21

Status: **ACCEPTED by the owner on 2026-12-21.** Owner words (Thai, chat with the lead session): "ตามนี้ทั้งหมด" ("as listed, all of them"), given after the lead had set out nine interpretations, each with the situation it affects on screen, what was built and the alternative. Recorded by an agent; this is not an agent approval.

Where they come from: the pull request descriptions of PR 259 (UI-041 to UI-044, section "Interpretations to confirm", items 1 to 5) and PR 272 (UI-046 to UI-048, section "Interpretations awaiting the owner", four items). The change requests CR-ANALYTICS-PROFILE-VIEWS-1 and CR-ANALYTICS-PROFILE-VIEWS-2 (records of 2026-12-18 and 2026-12-20) did not define them, so the build chose them and listed them as open.

## 1. What was accepted

| Id | Where it shows | Accepted rule | Alternative not taken |
| --- | --- | --- | --- |
| I-1 | Profile › Heroes and Records (PR 259) | A single patch is needed. A scope with several patches, or an unknown patch, is refused by naming the patches. Matches and Activity may show all patches. | Mix patches with a visible marker. |
| I-2 | Profile › Records (PR 259) | For Deaths the best value is the lowest, printed as "lower is better". | Omit Deaths; show lowest and highest. |
| I-3 | Which hero a match counts for (PR 259) | The own hero of a row is the replay entry hero, else the library row `own_hero` (`replayEntryHero(entry) ?? entry.own_hero`). | Replay entry hero only; the rest fall into the unknown row. |
| I-4 | Heroes, Records and any view that reads digests (PR 259) | A ready row whose digest cannot be read is left out of the figures and counted ("skipped, unreadable"). | Count it as unknown, or block the view. |
| I-5 | Profile › Activity (PR 259) | The PC's local time zone; the newest 53 weeks; older matches are counted as outside the range. | UTC; a year chosen by the player. |
| I-6 | Profile hero filter (PR 272) | One filter narrows Overview, Trends and Breakdown together; choosing a favourite hero in Overview sets it. | A filter per view. |
| I-7 | Profile › Trends (PR 272) | The moving average (window of five, owner value O-3) runs over the last five drawn points of the chosen value, so a match missing that value is skipped. The axis is match order (owner value O-4). | A missing value breaks the average at that point. |
| I-8 | Profile › Breakdown (PR 272) | Side and mode are read from the digest of every ready match in the scope, on any patch; duration and weekday need no digest. | One patch only, as Trends. |
| I-9 | Profile › Breakdown (PR 272) | A game mode id that Kohbor has no name for is shown as the recorded id; no name table is added. | A mode name table (needs a correct source and is a new data set). |

I-7 repeats two owner values only to state what is new: the window of five and the match-order axis were already decided in CR-ANALYTICS-PROFILE-VIEWS-2 (O-3, O-4); only the skipping of a match without the value is new.

## 2. What this record does not decide or change

- No requirement wording, threshold, minimum sample or acceptance scenario changes. UI-041 to UI-044 and UI-046 to UI-048 keep their text; the rules above describe how the shipped build behaves where the text is silent.
- Real bundles: that they carry `meta.game_mode` and `heroes[].side` is **not observed** (read from code and fixtures). If Breakdown puts every match in the unknown row for side or mode, the parser lacks the field and any fix is parser work outside these requirements.
- Cost of reading digests (O-9): one measurement of 21 reads on the owner's machine is in `coord:reports/digest-read-timing-20261221.md`; nothing has been tuned (owner 2026-11-30, no performance tuning in the MVP).
- Evidence classes are unchanged: this record adds no evidence and records no native or live PASS for UI-041 to UI-044 or UI-046 to UI-048; the PR descriptions name their checks as synthetic, and native checks stay with the owner's Lab build.

## 3. Follow-up, 2026-12-21: what real bundles carry (read-only check on the owner's machine)

Done after section 2 was written, by reading the replay library files in the owner's app data folder (no second app instance, nothing changed, no match id or player name recorded here).

- 25 replay folders; 20 have a bundle (`match.json`), 5 have only `meta.json` and so have no digest to read.
- `meta.game_mode` is present in all 20 bundles and is 22 in every one. The UI table `GAME_MODES` in `apps/desktop/src/replay/matchBundle.ts` already names 22 "All Pick", so I-9 (an unnamed mode shows its recorded id) was not triggered by these bundles, and the "no name table is added" in I-9 means no new table: the existing one is used. Breakdown › Game mode will show one row for these 20 matches.
- The raw hero entries have no `side` field; each has `team`, which is 2 for five heroes and 3 for five heroes in every one of the 20 bundles. The host builds `side` for the digest from `team` (2 radiant, 3 dire; `side()` in `apps/desktop/src-tauri/src/analytics/knowledge.rs`).
- **Still not observed:** the digest the renderer actually receives (it is not stored on disk), and whether the owner's own hero id is found in it for every match. If it is not, that match falls into the unknown row of the side split. Native and live results remain NOT_RUN.

The wording "not observed" in section 2 and in the DECISION-LOG entry of the same day was true when written and is left as the record of that moment; this section supersedes it for `game_mode` and `team` only.
