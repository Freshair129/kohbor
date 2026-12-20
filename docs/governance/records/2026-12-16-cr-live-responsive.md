# CR: Live page at several window sizes (reduced cards), UI-002 and UI-017, 2026-12-16

Status: **The owner approved the design and confirmed this wording in chat on 2026-12-16.** The owner's words were "ใช้การ์ดย่อ", "อนุมัติแบบ" and "ยืนยัน เริ่มได้". Drafted by an agent (Claude Fable 5.2, lead session). The design is `coord:design/live-responsive-20261216/` (outside the repository). Its mock is a drawing with synthetic data, not evidence about the application. Nothing is verified.

Provenance for the quoted owner words and confirmed CR wording: `coord:design/live-responsive-20261216/CR-DRAFT.md`, SHA-256 `6579e5ddd437fa4fcf7b56f2b31aca8eb030958099135dc42bd0dd797bc50a34`.

Documentation routing: Doc Router searched `UI-002` (62 hits), `UI-017` (24), `reduced card` (0 before this change), `Live field` (6) and `DEC-LIVE-IDLE-BOARD-20261216` (5) across docs/INDEX.md, requirements and decisions, UX-SPEC, the Idle Board CR, DECISION-LOG and CHANGELOG. The requirement registry is the normative home; UX-SPEC holds design conventions; decisions stay synchronized in contracts/decisions.json and DECISION-LOG; this record is indexed in docs/INDEX.md. The existing Idle Board CR remains unchanged.

## 1. Why a change request is needed

The owner asked for the Live page to display at several sizes after seeing a screenshot at about 960×1032 that showed only "หน้าต่างเล็กเกินไป". The baseline requires one arrangement with full replay-structure cards and shows the window-too-small state when they do not fit. This changes the requirement before implementation; it is not a code defect.

## 2. What the owner decided

| # | Decision | Source |
| --- | --- | --- |
| 1 | When ten full cards do not fit, show reduced cards and keep all ten heroes on the page. | Owner, chat, "ใช้การ์ดย่อ" |
| 2 | Approve the responsive design, including its arrangement preference (comfortable map, then the card showing the most sections, then the largest map), both teams below the map in stacked arrangements, a one-row header, pixel floors as design conventions, the 12 px text floor and no scrolling. | Owner, chat, "อนุมัติแบบ" |
| 3 | Confirm this wording and tell the lead to start the plan. | Owner, chat, "ยืนยัน เริ่มได้" |
| 4 | Reject showing only our team and scrolling. | Alternatives rejected in the confirmed CR. |

## 3. What this CR changes

| Item | Change |
| --- | --- |
| UI-002 statement, failure behavior and AC-UI-002 (`contracts/requirements.json`) | Full cards remain when ten fit; otherwise use the same card with sections removed in the specified order. Keep all ten stable slots and choose among the three arrangements from the measured box. The window-too-small state is limited to the stated minimums. Four responsive checks are added to acceptance. |
| UI-017 statement (`contracts/requirements.json`) | Use the UI-002 reduced card in the centred layout when ten full cards do not fit. |
| Decision (`contracts/decisions.json`, `docs/governance/DECISION-LOG.md`) | Add DEC-LIVE-RESPONSIVE-20261216 as decided by the product owner on 2026-12-16, with the quoted owner words and rejected alternatives. |
| UX-SPEC | Add one Live subsection for design conventions, not acceptance thresholds. It records the 320 px comfortable minimap, the 200 px minimap floor with ten 40 px portrait cards, full-card floors of 260×114 with wide stats and 224×156 otherwise, the 54 px minimap toolbar, reduced-card section order, one-row header collapse order, reachable second-monitor switch, and the fit-check rule for final cell floors. |
| Generated SRS, RTM and scenarios | Regenerated from the registry by `tools/render_requirements.py`; no hand edits. |
| CHANGELOG and INDEX | Add one dated change entry and one row for this record. |

Differences from the mock: the build keeps the existing 54 px minimap toolbar; the mock's 64 px / 40 px scoreboard is not built.

## 4. Not in this CR

UI-016 pinned (second-monitor) mode is unchanged and keeps its own window-too-small rule. The layout of the post-game summary and draft centre at small sizes is unchanged. The application window minimum is not changed. No new data, source, cloud call, telemetry, performance ceiling or resource ceiling is added. No application code is in scope. The pending wording of the Idle Board CR remains unchanged.

## 5. Impact and evidence

Requirements UI-002 and UI-017 are amended; there is no new requirement row. UI-016 is unchanged. The design pixel values are conventions in UX-SPEC, not acceptance thresholds. `new_build_status` and verification fields remain unchanged. Nothing is verified: the design mock is a drawing with synthetic data, not application evidence. Source checks and generated views do not establish synthetic, native or live acceptance. The build must set and then record the final cell floors using its fit check. The lead refreshes `package-manifest.json` after staging. Rollback: revert this document and registry change.

## 6. Questions for the owner

2. Window minimum. The application currently has a 1280×720 minimum. Lower it to 480×400, another value, or leave it? This is a `host-core` file and a separate task.
3. UI-016 pinned second-monitor mode with reduced cards: open as a follow-up when the owner wants it.
