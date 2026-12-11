Promoted record. Original: `coord:reports/2026-12-11-analytics-parity-owner-answers.md` (sha256 `5ce89787409289f9b2ae74041a5654608c9fef77e0da0380e720e94d7a0fbf05`). Written by an agent (governance session) from the owner's answers in the app's question dialog on 2026-12-11. It holds the options shown and the option the owner chose for F1 (match-switch keys), F2 (assistant and left panel), F3 (jungle section) and the Performance tab. It is not an approval of requirement wording. The repository decision DEC-ANALYTICS-PARITY-20261211 governs where they differ. The copy below is not edited.

# Owner answers: open inputs for the Analytics parity change (2026-12-11)

Recorded by an agent (governance session `governance-analytics-parity`, model claude-sonnet-5-5). This file records what the product owner chose in the app's question dialog of this session on 2026-12-11. Nothing here is an approval of requirement wording. The governing records are DEC-ANALYTICS-PARITY-20261211 in `contracts/decisions.json` and `docs/governance/DECISION-LOG.md`, and the requirement rows they cite.

Context: the owner approved the Analytics design earlier the same day (`coord:design/analytics-domain-20261210/OWNER-APPROVAL-20261211.md`). The governance session asked the four inputs that the approval left open (findings F1 to F3 of `DRAFT-DEC-ANALYTICS-PARITY-20261211.md` and the content of the Performance tab).

## Questions asked (Thai, as shown) and the option the owner chose

The owner picked one listed option per question. The option label is the owner's answer; the description under each label is the agent's text.

| # | Question (summary) | Options shown | Owner's answer (option label, verbatim) |
| --- | --- | --- | --- |
| F1 | Which keys switch to the previous and next match? The approved design uses `[` and `]`, but the replay viewer already uses them for playback speed (`apps/desktop/src/replay/matchViewer.mjs` line 1021). | "Alt+← / Alt+→ (แนะนำ)"; "Ctrl+[ / Ctrl+]"; "ไม่มีปุ่มลัดในเฟส 0-1" | "Alt+← / Alt+→ (แนะนำ)" |
| F2 | Where do the AI assistant (UI-022, right chat pane, Ctrl+J) and today's left Analytics panel (tabs สรุป/เทียบ/AI/โน้ต, notes from selected text, AI reports) sit on the ten-tab match page? | "แผงพับได้ทุกแท็บ (แนะนำ)"; "เฉพาะแท็บ Playback" | "แผงพับได้ทุกแท็บ (แนะนำ)" |
| F3 | Where does the replay jungle section (UI-024: observed gold per camp, own hero's camp order) sit first? It is inside the match viewer today; the draft proposed Maps › Farm and Focus, but Farm needs parser work and Focus is closed in phase 0 and 1. | "คงใน Playback ก่อน (แนะนำ)"; "Maps › Farm และ Focus เลย" | "คงใน Playback ก่อน (แนะนำ)" |
| P | What does the Performance tab (tab 9) hold? STRATZ's tab could not be opened and compares with other players, which the owner's boundary leaves out. | "เทียบประวัติตัวเอง (แนะนำ)"; "ยังไม่ตัดสิน เปิดเป็นแท็บว่าง" | "เทียบประวัติตัวเอง (แนะนำ)" |

Option descriptions shown with the recommended answers (agent text, for the record):

- F1 first option: keep `[` `]` for speed; the viewer ignores keys held with Alt; to be checked in the packaged WebView that Alt+← is not taken as "back" (same caveat as Ctrl+0 in DEC-ANALYTICS-LAYOUT D8).
- F2 first option: the chat is a collapsible right pane (Ctrl+J as today) and notes/reports a collapsible left pane, usable on every match tab; the old "สรุป" and "เทียบ" tabs are replaced by Overview, Scoreboard and Focus for ordinary users; AI stays "not open in this release" and the chat stays collapsed.
- F3 first option: no behaviour change; move to Maps › Farm and Focus later in a separate change request.
- P first option: this match against the player's own earlier matches on the same hero or role, computed locally, no data about other players; closed ("not open yet") in phase 0 and 1; the wording is a requirement to be written when the tab is built.

Channel: owner in the app's question dialog, session `governance-analytics-parity`, 2026-12-11. Decided by: product owner. Recorded by: an agent.

## Relation to the owner's earlier answers to the analytics-domain session

While this session was starting, the analytics-domain session recorded the same four inputs as answered (`coord:design/analytics-domain-20261210/OWNER-APPROVAL-20261211.md` sections 6 and 7, owner's words "ใช่ทุกแท็บ" for the assistant and "ที่เหลือ 3 เรื่องเอาตามที่แนะนำ" for F1, F3 and the Performance tab). The governance session did not see those sections before it asked; the owner answered again, with the facts of F3 shown. The two sets agree on F1 (Alt+← / Alt+→), F2 (every tab) and the Performance tab (own history). They differ in time only on F3: the earlier answer accepted the draft's "Maps › Farm and Focus"; the later answer, given after being told that Farm needs parser work and Focus is closed in phase 0 and 1, is "คงใน Playback ก่อน (แนะนำ)". The agent reads them together as: the jungle section sits in the Playback tab now and moves to Maps › Farm and Focus when those open. The later answer governs the phase 0 and 1 requirement text. The owner may correct this reading.

## What these answers do not cover

1. They do not approve requirement wording, set a threshold or a pass line.
2. They do not decide the other open items of the Analytics spec section 16: outside data for comparison numbers, scores and win probability (item 2); chat and peers (item 5); the minimum samples of "three habits" (item 6); retention (item 7); the Dotabuff check (item 8).
3. They grant no commit, push, pull request or merge.
