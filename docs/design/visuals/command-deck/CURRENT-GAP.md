---
title: "Command Deck — current state versus the boards, and weaknesses of the current UI"
doc_id: "CURRENT-GAP"
status: draft
version: "0.1.0"
updated: "2026-12-02"
owner_role: "UX (DEC-VISUALS proposal)"
approval_status: "not_approved"
authority: "Design reference only; agent draft, not owner approved; no DEC-VISUALS decision"
---

# Command Deck — current state versus the boards

Read on 2026-12-02 at main `03f61e25`, from source and from three screenshots of the running app (`F:\kohbor-coord\evidence\design-review-20261202\1-overview.png`, `2-live.png`, `3-packs.png`; each 1568 x 842 px, build title bar "0.4.0-alpha.4"). Nothing was run by the author of this file; the screenshots are the only runtime evidence and they show one moment each. This file decides nothing. DEC-VISUALS is still open, and the boards in this folder are a proposal.

Colours and the rail mark are not part of the gap: `apps/desktop/src/styles.css` imports `tokens.css`, `tokens.glass.css` and `tokens.govibe.css` from this folder, and the rail mark is `apps/desktop/src/assets/brand/kohbor-rail-mark.svg` (comment "final 2026-11-20"), now drawn inline in `deck-live.html` and `register.html`. The owner states the logo is decided; `contracts/decisions.json` has not recorded that (see section 4).

## 1. What the app has today, per screen, against the boards

"Built" means the source exists on main; it does not mean accepted, measured or approved.

| Screen | Built today (source) | Board and component | Gap | Constrained by |
| --- | --- | --- | --- | --- |
| Shell, left rail | Mark, game tile "D2", nine destinations in two groups, Store chip "ยังไม่เปิด", collapse toggle Ctrl+B (`shell/RailLeft.tsx`, `shell/state.ts`) | A `deck-live.html` rail and frame A2 | After the 2026-12-02 update the board matches the app. Board shows only the collapsed rail; no expanded variant is drawn | UX-SPEC §2; DEC-VISUALS acknowledgement 2026-11-20 (left and right rails) |
| Shell, header | Eyebrow "DOTA 2", page title, status-chip row on every page except Overview, second-monitor selector (Live only), Mute all (`App.tsx` lines ~287-300, `shell/StatusLine.tsx`) | A2 shell frame | Drawn as built. The board does not propose a different header | Owner decision 2026-11-23 item 5 (no chips on Overview, per the comment in `App.tsx`); UX-SPEC §4.0 "one shell status line" |
| Shell, right rail | Account flyout button plus a reserved friends slot saying "no friends system yet" (`shell/RailRight.tsx`) | A2; `social.html` D | Friends, presence and Share list services do not exist. `social.html` is design only | DEC-SOCIAL; SOCIAL-003; DESIGN-NOTES status line |
| Shell, status bar | State label, CPU, RAM, CAP, RX, PAINT with bars (`shell/StatusFooter.tsx`) | A2 | Drawn as built; unknown values are dashes in both | AGENTS.md "unknown is a real state" |
| Overview | Stats tiles, OpenDota opt-in card, best heroes (all time, month, today), recent matches, news column (`overview/OverviewPage.tsx`) | `register.html` and `glance-and-idle.html` do not cover Overview. No board covers Overview in this folder (the Overview artboard is in `docs/design/VISUAL-DESIGN-PROPOSAL.md`, not re-read for this update) | No current board to compare | UX-SPEC §2 Overview; UI-020; DEC-OVERVIEW |
| Live, map | Minimap panel and stage with state model (`live/MinimapPanel.tsx`, `MinimapStage.tsx`, `minimapStageModel.ts`) | B `minimap.html`; A map region | Board states (Lite, Stale, Calibrating, Wrong monitor, Capture lost, Vision unavailable) are only partly mapped to `minimapStageModel.ts` (it handles stale/occluded and calibrating; the others were not read). Rate and frame-age badge, marker shapes (ring ally, diamond enemy) were not verified in the app | UI-002, UI-008; VISION-001, VISION-002; DATA-005; DEC-SESSION-MONITOR |
| Live, cards | Ten replay-structure cards, five per side, own hero in its slot (`live/HeroCard.tsx`, `heroCard.css`, `deck/Deck.tsx`) | C `cards.html`; A columns | The app card is much denser (items, backpack, stat cells; UX-SPEC §4.0). The boards draw a lighter card (HP, mana, three abilities plus ultimate, age). Board features not found in the app: glance and detail modes, "missing enemy" count line with large ages, enemy slot state "Never seen" with the diamond token | UI-002, UI-017 (unknown = dash or dashed slot); DATA-005 |
| Live, second-monitor modes | Setting "จอ 2": off, left, right (`live/SecondMonitorToggle.tsx`, `App.tsx` `pinnedSecondMonitorSide`); pinned layout with map on the inner edge, enemy row above and own row below, outer-area panels, rail on the outer edge, friends rail hidden during a match (`live/secondMonitorLayout.ts`, `secondMonitor.css`, `SecondMonitorDeck.tsx`, `PinnedPanels.tsx`) | A `deck-live.html` Monitor switch (single, LEFT, RIGHT) and the "Monitor modes" table | Before 2026-12-02 the board drew only the single-screen field. Now all three are drawn at 16:9 only. Gap that remains: board cards are lighter than the app's full cards, the scoreboard header and the contents of the five panels are placeholders, row height 176u is a drawn value (the app limits rows to 156-160 px), no other aspect ratios for pinned modes, nothing measured | DEC-LIVE-SECOND-MONITOR; UI-016, UI-017, UI-018; UX-SPEC §4.2; DEC-SESSION-MONITOR |
| Live, social | No Share list screen in `apps/desktop/src` (a search for "share list" hits only `account/accountViewModel.ts`) | D+G `social.html`; A Share list indicator and Pause sharing | Entire feature is design only | DEC-SHARE-LIST; DEC-SOCIAL; PEER-003, PEER-010; SOCIAL-003 |
| Live, events and inspector | `deck/EventFeed.tsx` exists but no other file imports it; no events panel and no inspector on Live | E `inspector.html`; A events strip (`events=strip`) | Board change 2026-12-02: the events panel left the main grid in every layout (single, 4:3, 5:4, portrait, pinned). It is now an optional one-line strip on the map frame, off by default, whose sheet scrolls inside itself, with the rule "the event log never takes height or width from the hero cards" written beside it. The app has no events strip; the inspector drawer stays history only | UX-SPEC §2 (event feed removed from Live); UI-002, UI-017; DEC-SESSION-MONITOR amendment 2026-11-30; UI-004 and UI-005 retired |
| Live, scoreboard, pinned panels, draft board, post-game | `live/ScoreboardHeader.tsx`, `PinnedPanels.tsx`, `DraftBoard.tsx`, `PostGameSummary.tsx`, `SecondMonitorDeck.tsx` | None of the boards draws these | Boards lag the app here; no board exists to review them | UI-016, UI-017, UI-018, UI-019; UX-SPEC §4.0-4.2 |
| Live, idle (no match) | Ten dashed cards and a pre-game dashboard in the centre (`deck/Deck.tsx`, `live/PregameDashboard.tsx`) | F `glance-and-idle.html`; A state "No game" | Board no-game state is one dashed block per column plus a plate on the map; the app draws ten full dashed cards | UX-SPEC §4.0 requires the ten-card field in every phase and the §4.0.1 history dashboard before and after a match |
| Packs | Tabs (library, sounds per event, last match), audio bar, toolbar, pack grid, Booster card (`packs/PacksPage.tsx`) | `docs/design/visuals/s3-audio-ui/` (separate folder) | Not covered by Command Deck boards | UX-SPEC §2 Voice Packs; DEC-VISUALS |
| Account | Avatar flyout (`shell/AccountFlyout.tsx`) | `register.html` Artboard 1 | Board draws an Account destination in the rail; the app has a flyout and an account page reached from it. The board's rail now says so in its notes | `docs/design/ACCOUNT-REGISTRATION-UX.md`; UX-SPEC §2 |
| Overlay and orb | Overlay window, HUD, orb (`HudStage.tsx`, `orb/`) | Not in this folder (`s3-audio-ui`, `S6-OVERLAY-SLICE.md`) | Out of scope for this file | UI-001, UI-003, UI-009, UI-011; DEC-EDGE-ORB; DEC-DRAFT-BAR (names only in the control-window deck, never on the overlay) |

## 2. Weaknesses of the current UI

Each item says what was confirmed, in which evidence, and what was not. Percentages are read from pixel positions in the screenshots, not measured in the running app.

**W1. Live, waiting state is mostly placeholder.** Confirmed in `2-live.png` and in source. Two columns of five dashed cards (left x 78-473, right x 1118-1512 of the 1568-px frame) fill about half the content width (790 of 1434 px, estimated), full height. The centre holds one small recap at the top (y 103-300) and about two thirds of the centre column below it is empty. The brief's "about 80 percent" is not supported by the screenshot; the drop is to about half of the content width plus an empty centre. The cards are required: UX-SPEC §4.0 says the ten-card field shows in every phase with unknown values as dashes. So the weakness is hierarchy and weight, not a missing rule. The cards repeat the same row of dashes ten times (HP, mana, ability and item slots, ten stat cells), so nothing marks which of them is the player. Dashed outlines are low weight against the dark ground; `--stale` is 4.0:1 on `--ground` (DESIGN-NOTES §6, computed from hex, strokes only); the app's rendered contrast was not sampled. The board "No game" state shows a lighter answer (one dashed block per column) but UX-SPEC §4.0 would have to change to adopt it; that is an owner question.

The owner also reports that cards compete for space on the app's Live page. In the code read, no events panel takes space from the cards on Live (`EventFeed.tsx` is not mounted); the competing items in `2-live.png` are the ten cards, the status chips and the recap, so the board's previous events-under-enemy arrangement was a board-only problem. Not verified: other window sizes and the pinned views in the running app.

**W2. Overview opens with a consent box, a failed news card and an empty column.** Partly confirmed. In `1-overview.png` the OpenDota opt-in card is the first block (y 137-238, about 12 percent of the frame height, five text lines plus a checkbox), above the user's own stat tiles. It is long, but "dominates the top" is too strong; the brief's claim is only partly kept. A second dashed opt-in card (news from GitHub) and an amber "could not load news, try again" card are confirmed in the right column (y 133-273); below them the right column is empty down to the footer. The recent-match list is cut off at the bottom edge, so the page scrolls. "Best heroes of all time" and "this month" show the same three heroes with identical numbers (one game each, 8 matches in total): data-dependent, not a layout fault. The news error comes from `overview/OverviewPage.tsx` (`client.news()`); why it failed in the screenshot is not known.

**W3. Packs shows "loading" next to an empty-looking library.** Seen once in `3-packs.png`; whether it is transient is not established and was not reproduced. In source the line "กำลังอ่านแพ็กเสียง…" appears while `listing.state === "loading"` (`packs/PacksPage.tsx` ~line 575), and the pack grid is held back until summaries load (~line 586). The count line prints `{cards.length}` unconditionally (line 567), so while loading it reads "0 · ทางการ 0 · กำหนดเอง 0": an unknown count shown as zero, which AGENTS.md "unknown is a real state" forbids. That part is confirmed from code. Whether the store on disk held packs when the screenshot was taken was not checked. The only card visible is the Booster card, which sits below the loading line, so the page reads as a lone upsell card. The three buttons beside the heading "คลังแพ็ก" (Store not open, Install pack in red, Try again) sit apart from it across the row; the red fill goes to Install while Store is outlined (observation, no requirement).

**W4. Status is said three times.** Partly confirmed. The chip row is on every page except Overview (`App.tsx`, comment citing the owner decision of 2026-11-23). On Live and Packs it shows five chips, four of them starting with a dash (unknown) in `2-live.png` and `3-packs.png`; on Packs they are unrelated to the page. The same state also appears in the footer ("ว่าง") and, on Live, in the centre panel ("ก่อนเริ่มเกม / กำลังโหลดเกม"), while the chip says "ระยะเกม: รอเข้าเกม". Two phase wordings for one moment is confirmed in the screenshot. The title itself does not repeat the chips, except that the chip "GSI · สด" uses the same Thai word as the Live title (here it means "fresh"). UX-SPEC §4.0 says one shell status line carries state and "no repeated status" appears above the map; the footer is a separate line for resource rates.

**W5. Right rail spends its width on a missing system.** Confirmed in source (`RailRight.tsx`, `data-slot="friends-reserved"`) and in all three screenshots: a narrow strip (x 1535-1568, about 2 percent of the width, estimated) whose label and note "ยังไม่มีระบบเพื่อน" wrap into a column of short lines. The right rail itself is owner-directed (DEC-VISUALS acknowledgement of 2026-11-20); the weakness is what it says and how it wraps, not its existence. UX-SPEC §4.2 collapses it in pinned mode.

**W6. Shell text is small.** Confirmed in source: status bar text is 10 px and its unit text 9 px (`shell/statusFooter.css` lines 2 and 15). The boards hold a 12-px absolute minimum for the deck (DESIGN-NOTES §4) and UX-SPEC §4.0 keeps card text at 12 px or more. The shell chrome is not governed by that rule, so this is an observation. Rail labels in the screenshots are small as well; their rendered size was not measured.

**W7. Language mix in the rail.** Confirmed: the Thai rail label for Analytics is the English word "Analytics" (`copy.ts` line 910). UX-SPEC §1 asks that English technical identifiers not leak into ordinary states without a useful explanation; whether a product term counts is an owner question. Store wraps to two lines with its "ยังไม่เปิด" chip (screenshot, `RailLeft.tsx`).

Weaknesses from the brief that could not be kept as stated: the "about 80 percent" figure in W1, and "dominates the top" in W2. Nothing else was dropped.

Not verified: any weakness at other window sizes; behaviour with real game data; the Packs state on a settled load; contrast as rendered; the Overview artboard in `VISUAL-DESIGN-PROPOSAL.md`.

## 3. Proposed adoption order

Small slices, one per row, no estimates. This is a proposal for the owner; DEC-VISUALS is open and nothing here is approved. Evidence classes: source (code and tests read), synthetic (fixtures, frozen input), native (real Windows window, DPI, focus), live (real match). A slice cannot claim a higher class than it has (AGENTS.md).

| Order | Slice | Requirements it touches | Evidence class needed |
| --- | --- | --- | --- |
| 1 | Show unknown counts as a dash while loading (Packs count line; any other `0` that means unknown) | UI-003; AGENTS.md unknown rule | source, synthetic |
| 2 | Status wording: one phase wording across chip, centre panel and footer; decide whether chips stay on Packs | UI-002; UX-SPEC §4.0 | source, synthetic |
| 3 | Right rail friends slot: shorter label that does not wrap into a column, or hide until a friends service exists | DEC-SOCIAL (no requirement id found for the slot) | source, native (rail at supported sizes) |
| 3a | Board-only: none. App: confirm in a running build that pinned left and right match the Monitor modes table in `deck-live.html` (rail on the outer edge, map on the inner edge, ten cards complete) | UI-016, UI-017, UI-018 | native (second monitor), live |
| 4 | Live waiting state: weight and hierarchy of the ten dashed cards, own hero marked, recap placement. Needs an owner call on UX-SPEC §4.0 first | UI-002, UI-017 | synthetic, native |
| 5 | Overview: collapse the two opt-in cards into one compact row; fill or collapse the empty news column | UI-020 | source, synthetic |
| 6 | Enemy slot states "never seen", "missing" (large age), count line | UI-002, UI-008; VISION-002; DATA-005 | synthetic (frozen input), then live for real capture |
| 7 | Minimap degraded states from `minimap.html` not yet in `minimapStageModel.ts` | UI-002, UI-008; VISION-001, VISION-002 | synthetic, native, live |
| 8 | Glance and detail modes on the second-monitor deck | UI-016, UI-017 | native (second monitor), live |
| 9 | Critical frame and banner for an admitted warning, reduced-motion variant | UI-008 | synthetic, native, live |
| 10 | Share list indicator and pause control | DEC-SHARE-LIST; PEER-003, PEER-010; SOCIAL-003 | blocked until the Share list service and consent decisions exist; then synthetic, live |

The inspector is not on the list: it is retired (UI-005). Cooldown zero, passive, unlearned and stale states keep the rules moved into UI-017.

## 4. What this document does not decide

- **Logo and brand mark.** The owner states the final logo exists and the app uses it. `contracts/decisions.json` DEC-VISUALS (acknowledgement of 2026-11-20) still says the logo and brand mark stay open. Recording the owner's statement is a PM action; this file records neither approval nor change.
- **Token values still unmeasured.** The contrast ratios in DESIGN-NOTES §6 are computed from hex; `needs_measurement` values in `contracts/design-tokens.json` are not closed. `contracts/design-tokens.json` was not changed.
- **Pixel approval.** No board is pixel-approved. The frame sizes in A2 (rail 72, header 76, right rail 48, status bar 28 at 1920 x 1080) are drawn for the board and were not measured from the app.
- **Native safe area.** No native, DPI or second-monitor evidence exists for these boards (DESIGN-NOTES §12).
- **Q-UI-1.** Whether the overlay carries an HP/mana own-stat row (`docs/domains/ui-overlay/CARD.md`, §4; owner: product owner).
- **Q-UI-2.** Which banner size is binding: 360x203, 720x220 or 1280x480 (same section).
- **Whether the ten-card field should stay in every phase** (W1), and whether the event feed returns to Live in any form (E, history rows).
