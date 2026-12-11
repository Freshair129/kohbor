Promoted record. Original: `coord:design/analytics-domain-20261210/OWNER-APPROVAL-20261211.md` (sha256 `51fde7fc1868acf9e623c8cbf40b3cafa3aaa47c0d94d6c36e4681f79a20dda2`). Written by an agent (analytics-domain session) from the owner's chat on 2026-12-11. It holds the owner's brief, the answers on scope and tab count, and the approval "อนุมัติ แทนของเดิม" of the Analytics design in place of the layout of UI-021 to UI-024, with later addenda. The file was appended after earlier hashes were quoted (other coord files cite other hashes); the hash here is that of the whole file at promotion. It is not an approval of requirement wording. The repository decision DEC-ANALYTICS-PARITY-20261211 governs where they differ. The copy below is not edited.

# Owner approval record: Analytics design replaces the current Analytics layout (2026-12-11)

Recorded by an agent (session "analytics-domain-plan", model claude-fable-5-2). This file records what the product owner typed in chat with that session. It is not itself the governing record: the governing record is the decision and requirement text that the governance session writes into the repository. Until then no requirement, decision record or source file has changed.

## 1. The owner's words, in order (verbatim, Thai)

| # | Agent's question (summary) | Owner's words |
|---|---|---|
| 1 | (owner's own brief) | "ออกแบบตามภาพจร ิงจาก STRATZ และ ตามspecของdotabuff ต้องการให้มีเหมือน stratz และ dotabuff รวมกัน โดย ให้ kohbor ชูเรื่อง viaslize data เช่น heatmap และสามารถเพิ่มวิชชวลดาต้าอื่นๆเข้ามาได้ แต่ขั้นต่ำต้องมีเท่าสองเจ้า เขียนspec ,wireframe,sitemap มา  โดยคำนวนถึง ux ui การใช้งานจริงของuserต้องใช้งานง่ายและสวยงามเหมือนเกมส์AAA" |
| 2 | Where does "at least what both have" stop: my matches and profile only, or world pages too? | "แมตช์+โปรไฟล์ของฉัน" |
| 3 | Match page: 8 merged tabs as drafted, or 10 tabs like STRATZ? | "10 แท็บแบบ STRATZ" |
| 4 | (sent while the agent was working) | "เขียนspec 8 แท็บไว้ด้วย" |
| 5 | "อนุมัติให้ดีไซน์นี้แทนเลย์เอาต์ Analytics เดิม (UI-021 ถึง 024) ไหม?" Choices shown: "อนุมัติ แทนของเดิม" / "ยัง ขอดูก่อน" | "อนุมัติ แทนของเดิม" |

Channel: owner in chat with the analytics-domain session, 2026-12-11. Decided by: product owner. Recorded by: an agent.

## 2. What was in front of the owner at answer 5

The four files below, as they stood when the owner answered. Copies are frozen in `approved-20261211/` (same folder as this file).

| File | SHA-256 |
|---|---|
| `ANALYTICS-SPEC-20261211.md` | cbb04ee2b5539bc8911d836c2c65635bf21f0a5c9be6c04fdb26b17ab2fe8f04 |
| `ANALYTICS-SITEMAP-20261211.md` | cc4d6ef7889a2a2a1a1d93a08b59c44d02d333fe99c12485f6ebd7e874396795 |
| `analytics-wireframe-20261211.html` | ae21e7b5bc47212b90765740f4a71c29f023432f274419bd989e681c77a7a769 |
| `DRAFT-CR-ANALYTICS-MATCH-PAGE.md` | c056286c3d4ce9105fc56d1dad0d89fac6bba653b3682c6f29f75192a866c2b4 |

The wireframe uses seeded sample data and says so on screen. The owner saw a design, not measured behaviour.

## 3. What the approval covers (the agent's reading; the owner corrects it if wrong)

1. Analytics is organised as five sections (Home, Matches, Profile, Heroes, Visual Lab) and the match page has ten tabs in STRATZ's order, as in spec sections 5 to 7.
2. That design takes the place of the current Analytics workspace layout governed by UI-021 to UI-024 and DEC-ANALYTICS-LAYOUT.
3. The scope is the owner's own matches and profile. World pages are out.
4. The 8-tab design stays on record as a variant (spec Appendix A). It is not the chosen design.

## 4. What the approval does not cover

1. It is not an approval of requirement text. The 15 `PROPOSED-AN-*` rows are placeholders; ids, wording and acceptance text are the governance session's to write and the owner's to confirm.
2. It sets no threshold and no pass line.
3. It does not decide the open items of spec section 16: outside data for comparison numbers, scores and win probability (item 2); chat and peers (item 5); who sets the lane-outcome rule and the habit minimum samples (item 6); retention (item 7); the Dotabuff check (item 8); the content of the Performance tab (sub-question of item 3).
4. It does not decide two things the design left unstated (found by the agent after the approval; see section 5).
5. It grants no commit, push, pull request, merge, release or deletion. No code is authorised by this file alone: the build needs the requirement change in the baseline and a claim on the write area.
6. DEC-RETENTION and DEC-PRIVACY-LEGAL stay open.

## 5. Gaps the agent found in its own design after the approval

The owner was asked about "UI-021 to UI-024". The design documents describe the layout of UI-021 and UI-023 content, but say nothing about two of the four:

| Requirement | What it governs | State in the approved design | Agent's proposal (not approved) |
|---|---|---|---|
| UI-022 | The consented replay assistant (right pane today) | Not mentioned anywhere in the spec, sitemap or wireframe | Keep UI-022 unchanged in behaviour and consent rules; only its place changes: a collapsible right pane available on every match tab |
| UI-024 | The replay jungle section (observed gold per camp, own hero's camp order) | Not mentioned by name; the Maps › Farm layer and Focus › "own map and route" overlap it | Keep UI-024's content and schema rules; place it in Maps › Farm and Focus |

Neither is retired by the owner's words. Until the owner says otherwise, both stay as they are and only their position on the page is open.

## 6. Addendum (appended after the record above was hashed; the hash in other files refers to sections 1 to 5)

| # | Agent's question | Owner's words |
|---|---|---|
| 6 | "ผู้ช่วย AI วางเป็นแถบขวาพับได้ในทุกแท็บของหน้าแมตช์ไหม?" Choices shown: "ใช่ ทุกแท็บ" / "เฉพาะ Playback" | "ใช่ทุกแท็บ" |

This answers finding F2: the UI-022 assistant is a collapsible right pane on every match tab. Its rules and consent requirements are unchanged (the owner was told so in the same message). Still open: F1 (previous/next-match keys), F3 (jungle section place), Performance-tab content.

## 7. Addendum 2: the remaining three inputs (appended after section 6)

Agent's message before the answer listed three open items and the agent's proposal for each (section 3 of `DRAFT-DEC-ANALYTICS-PARITY-20261211.md`):
- F1: keep `[` `]` for playback speed (as in the viewer today); previous/next match on Alt+Left / Alt+Right.
- F3: the UI-024 jungle section (observed gold per camp, own hero's camp order) sits in Maps › Farm and Focus; content and schema-3.3 rules unchanged.
- Performance tab: this match against the owner's own earlier matches on the same hero or role (local only, own history).

| # | Owner's words (verbatim) |
|---|---|
| 7 | "ที่เหลือ 3 เรื่องเอาตามที่แนะนำ" |

Meaning (agent's reading): all three proposals above are accepted as written. Ctrl+J for the assistant stays as proposed. Still not decided by the owner: wording of any requirement, thresholds, outside data, chat and peers, "three habits" minimum samples, retention.
