# Analytics layout v3: one-row bar, resizable panes, bigger map, summary beside the replay, buff icons and a configurable hero card

Date: 2026-11-25. Author: design agent (Claude), on the lead's request. Status: **proposal for owner review**; nothing here is approved, and no repository file was changed.

Companions in this folder: `prototype.html` (working mockup, sample data), `README.th.md` (owner summary and decisions).

Sources read (read-only), all in `F:\kohbor-wt\integ` at `23d22e5` (`integ/combined-evening`) unless noted:
`apps/desktop/src/analytics/**`, `apps/desktop/src/replay/MatchViewPanel.tsx`, `matchViewer.mjs`, `matchViewer.css`, `replayPack.mjs`, `apps/desktop/src/live/heroCard.css`, `heroCardModel.ts`, `HeroCard.tsx`, `statIcons/**`, `apps/desktop/src/styles.css`, `docs/design/visuals/command-deck/tokens*.css`, `contracts/replay-bundle.schema.json`, `docs/design/REPLAY-ENGINE-PROVENANCE.md`; the pinned engine source `F:\gsi-log\replay-engine-rs` at `5db8002` (engine 0.3.0, the commit Kohbor pins); `F:\kohbor-coord\design\analytics-v2-20261125\DESIGN.md`; `F:\kohbor-coord\reports\2026-11-25-ux-pipeline-review.md` sections D and E; four local replay bundles (modifier names only were read out; no player names or match IDs appear in this document).

Evidence labels: **[V]** verified in source or data, **[M]** measured in `prototype.html` (a mockup, not the app), **[C]** computed estimate, **[A]** assumption to confirm.

---

## 0. The owner's points and the short answers

| # | Owner feedback (2026-11-25) | Answer in this design |
|---|---|---|
| 1 | Top space is wasted; controls in one row; buttons get cut off | One 48 px row holds the page title, the match picker and five icon buttons. Everything else moves into two menus. No control ever shrinks its label: it either fits, or it is an icon with a tooltip (section 2) |
| 2 | Lane strip is ugly | Removed from the replay. Kill score moves into the two team column headers. Lane information returns later as a category inside สรุป (section 4.1) |
| 3 | Minimap is very small; where does the summary live? | The left panel is gone. The map is the centre of the page: 640 px at 1920×1080 against about 318 px today [M]/[C]. The summary lives in the **right pane, above the chat** (section 4) |
| 4 | Select a sentence and send it to chat without switching tabs | Selecting text shows three actions. "ถาม AI เรื่องนี้" puts the sentence as a quote chip in the composer, which is directly below the summary in the same pane (section 4.2) |
| 5 | Drag to resize and collapse panels | Four drag handles, five collapsible regions, keyboard control, remembered per window size class, one-click reset (section 3) |
| 6 | Buffs and debuffs missing; stat numbers should be game icons | Status tray with icons, rings and seconds on the ability row; stat icons replace text labels. Duel-win and tower buffs are **absent from the bundle**, dropped by the engine, not by the UI (section 5.5). They need an engine change |
| 7 | (added) Let the user choose what the hero card shows, for Live and replay together | One shared setting with 13 checkboxes; hidden cells are not rendered and the card closes up (section 6) |

---

## 1. Layout principles ("the way Apple would")

1. **Content first.** The replay (map and ten cards) is the content. Chrome is one thin row. A control that is used once per match does not get a permanent place.
2. **One primary thing per region.** Bar: which match. Stage: what happened. Side pane: what it means, and questions about it.
3. **Restraint.** One accent for selection (`--accent`), team colours only for teams (`--ally`, `--enemy`), `--warning` only for gold and sample or old-data notices, `--critical` only for crowd control. No new colour tokens. HP and mana fills reuse the viewer's existing bar colours.
4. **One spacing scale.** 4, 6, 8, 12, 16 px. Gaps between panes are exactly the 8 px drag handles, so resizing never changes rhythm. Radii: 12 px panes, 8 px controls (Command Deck `--r-card`, `--r-control`).
5. **Hit targets.** Every control is at least 32 px high with an invisible 40 px hit area (`::after` inset −4 px). Icon buttons are 32×32. Drag handles are 8 px wide with a 1 px visible line that becomes 3 px on hover, focus and drag.
6. **Text never truncates silently.** Each label has a defined behaviour when space runs out: wrap (summary, chat, tooltips, menus), drop in a defined order (picker segments), or become an icon with `title` and `aria-label` (bar buttons, stat cells, hero name on a narrow card). `text-overflow: ellipsis` is not used on this page.
7. **Text floor.** 12 px minimum outside the hero card. Inside the card the approved 9–13.5 px exemption applies at scale 1; the card scale never goes below 0.85, which keeps the smallest card text at about 8.4 px. That is below the exemption's 9 px, so it is listed as decision D6.
8. **Progressive density.** A region that gets smaller shows less, in fixed steps (full card, compact card, roster strip), never a squeezed version of the same thing.
9. **Unknown is a state.** "—" with a reason in the tooltip; one notice per cause, not one per field.

---

## 2. Top bar

### 2.1 Where the row goes

Today the page spends two rows before content: the shell page header (`styles.css` `.shell-page-header`, `min-height: 80px`, eyebrow "DOTA 2" plus a 28 px `h1`) and the Analytics bar (`AnalyticsPage.tsx:758-790`, `analytics.css:2`), about 126 px together [C].

Proposal: on the Analytics page the shell header becomes **one 48 px row** that contains the Analytics controls. The shell already has the slot (`App.tsx:294` `shell-page-head-tools`). This saves about 78 px of height [C]. The shell header is shared by all pages, so this is decision D1; the fallback is to keep the 80 px shell header and put the same one-row bar under it.

### 2.2 Controls, left to right

| Pri | Control | Form | Notes |
|---|---|---|---|
| P0 | Page title "Analytics" | text, 18 px | Replaces the eyebrow and 28 px heading on this page |
| P0 | Match picker | one grouped control: `‹` · button · `›` | Button shows hero portrait · date time · own hero · result (dot plus word) · duration. Click opens the replay library (the existing overlay). Replaces the `<select>`, the five fact pills (`AnalyticsPage.tsx:773-776`) and the "คลังรีเพลย์" button |
| P0, conditional | Parse status and action | chip plus one button | Only when the match is not ready: "กำลังแยก…", "แยกไม่สำเร็จ · ลองอีกครั้ง", "แยกรีเพลย์นี้" |
| P1, conditional | Old-bundle chip | warning chip with "แยกใหม่" | Only for a 3.0 bundle (section 7) |
| — | flexible space | | |
| P1 | ฮีโร่ของฉัน | portrait plus label; opens a hero list | Replaces label + select + "นี่คือฉัน" (`:779-784`). When unknown it reads "เลือกฮีโร่ของฉัน" and keeps the label at every width |
| P1 | Cards toggle | icon button, pressed state | Collapses or restores both card columns |
| P1 | Side pane toggle | icon button, pressed state | Collapses or restores the summary and chat pane |
| P2 | Card display settings | icon button, popover | Section 6 |
| P2 | Layout menu | icon button, menu | Per-region checkboxes, "โฟกัสแผนที่", "คืนค่าเลย์เอาต์เริ่มต้น" |
| P2 | More menu | icon button, menu | คลังรีเพลย์, เปลี่ยนฮีโร่ของฉัน, แยกรีเพลย์นี้ใหม่, ข้อมูลวิเคราะห์ที่บันทึกไว้, ปุ่มลัด |
| shell | Status and mute | existing shell tools | Status line collapses to one dot button with the detail in its tooltip and popover |

Moved out of the bar:

- "โหมดอ่าน" (`:785`): no longer needed; the side pane is resizable up to 640 px.
- "ข้อมูลวิเคราะห์" (`:786`): More menu.
- "ข้อความยินยอมเปลี่ยน · อ่านอีกครั้ง" (`:787`): a notice row at the top of the assistant section, where it applies, plus a dot on the side pane toggle while that pane is collapsed.
- "ผู้ช่วย AI ยังไม่เปิดให้ใช้ในรุ่นนี้" (`:789`): one line in the assistant section header.

### 2.3 What collapses at each width

Widths are the **measured bar width** (container query), not the viewport, so Windows scaling and the expanded left rail are handled.

| Bar width | Picker shows | ฮีโร่ของฉัน | Status | Icon buttons |
|---|---|---|---|---|
| ≥ 1181 px | portrait · date time · hero · result · duration | portrait + label | dot + "ระบบพร้อม" | all five |
| 981–1180 px | portrait · date time · hero · result | portrait only (tooltip) | dot only (tooltip) | all five |
| 760–980 px | portrait · short date · hero · result | portrait only | dot only | all five |
| < 760 px | portrait · hero · result dot (word in tooltip and `aria-label`) | moves into More | dot only | cards and side toggles stay; card settings and layout move into More |

Rules: the hero name and the result are never dropped; segments are removed whole, never cut; the full string is always in the picker's `title` and `aria-label`. The prototype implements the first two steps as container queries. Its bar showed no overflow (beyond 1 px of rounding) at the five window presets, whose bars are all wider than 1180 px, so the collapse steps themselves were not exercised by the automated run [M]; the < 760 px step is specified but not built in the prototype.

---

## 3. Pane system

### 3.1 Regions

```text
┌ Analytics ‹ [24 พ.ย. 21:14 · Legion Commander · ● ชนะ · 37:02 ▾] ›      ฮีโร่ของฉัน │▥ ▤│ ▣ ≡ ⋯ │ ● 🔈 ┐ 48
├───────────────┬─┬───────────────────────────────┬─┬───────────────┬─┬───────────────────────┤
│ Radiant 14 ‹  │ │                               │ │      › 9 Dire │ │ [สรุป|เทียบ|รายงาน AI|โน้ต] ▾│
│ ┌───────────┐ │ │                               │ │ ┌───────────┐ │ │  summary text, quotable │
│ │ card      │ │ │                               │ │ │ card      │ │ │  timestamps are links   │
│ ├───────────┤ │H│           square map          │H│ ├───────────┤ │H│                         │
│ │ card      │ │1│                               │2│ │ card      │ │3├────────── H4 ───────────┤
│ ├───────────┤ │ │                               │ │ ├───────────┤ │ │ ผู้ช่วย               ▾ │
│ │ card      │ │ │                               │ │ │ card      │ │ │  messages               │
│ ├───────────┤ │ ├───────────────────────────────┤ │ ├───────────┤ │ │                         │
│ │ card      │ │ │ ▶ 10× 14:20/37:02 ──●─┆─┆──── │ │ │ card      │ │ │ [quote chip]            │
│ ├───────────┤ │ │ เหตุการณ์ใกล้เวลานี้ † † †     │ │ ├───────────┤ │ │ [ถามเกี่ยวกับแมตช์นี้…] │
│ │ card      │ │ └───────────────────────────────┘ │ │ card      │ │ │                    [ส่ง]│
└───────────────┴─┴───────────────────────────────┴─┴───────────────┴─┴───────────────────────┘
   card column        centre: map + transport         card column        side pane
```

| Region | Content | Collapsed form |
|---|---|---|
| Radiant column | header (team, kill score at the current time, winner chip when known) and 5 cards | 56 px roster strip: portrait, HP and mana bars, up to 3 status dots |
| Dire column | mirror of the above | 56 px roster strip |
| Centre | square map, then the transport directly under it | never collapses; minimum map side 300 px |
| Side pane | summary section over assistant section | 40 px rail with two vertical buttons, "สรุป" and "ผู้ช่วย" |
| Summary section | 4 tabs and their content | 38 px header |
| Assistant section | messages and composer | 38 px header |

The lane strip (`AnalyticsPage.tsx:834`, `MatchupStrip`) is not rendered. Kill score moves into the column headers.

### 3.2 Sizes: defaults, minimums, maximums

Size class is chosen from the **measured page width** (ResizeObserver on the page element, as proposal R-05 in the review asked).

| Class | Page width | Side pane default | Card column default | Card density by default |
|---|---|---|---|---|
| XL | ≥ 2000 px | 520 | 400 | full |
| L | 1500–1999 | 420 | 344 | full |
| M | 1180–1499 | 340 | 292 if that leaves a map ≥ 400 px, else 240 | full or compact |
| S | < 1180 | 300; collapsed below 1000 | 232 | compact |

| Dimension | Min | Max | Snap |
|---|---|---|---|
| Card column (one value for both columns, so the map stays centred) | 232 px | 420 px | dragged 56 px below min: collapses to the roster strip |
| Side pane | 300 px | 640 px | dragged 56 px below min: collapses to the rail |
| Summary : assistant split | each at least 120 px (summary) and 150 px (assistant) | — | a section dragged under 72 px collapses to its header |
| Map side | 300 px | limited only by space | `min(centre width, centre height − transport − 6)` |
| Card scale `--hc-scale` | 0.85 | 1.2 (full), 1.1 (compact) | continuous: `min(column width ÷ 344, column height ÷ (5 × card height + gaps))` |

Automatic fallbacks, in order, when the window is too small for the stored sizes (stored values are kept, only the applied values change):

1. Side pane is clamped so that two roster strips and a 300 px map still fit.
2. Card columns are clamped to what leaves a 300 px map.
3. Full cards that do not fit five-high at scale 0.85 become compact cards.
4. Compact cards that do not fit become roster strips.
5. Below about 880×440 page pixels the existing "ขยายหน้าต่างเพื่อดู Analytics" state is shown.

Cards never scroll and never overlap.

### 3.3 Results per window size [M]

Measured in the prototype with estimated client areas (window minus about 80 px of title bar and taskbar). The prototype shell uses 72 + 44 px rails, 16 px side padding, a 48 px bar and a 24 px footer; the real shell has 24 px padding and a 28 px footer, so real numbers will be about 16 px narrower. Card heights at scale 1: full 170 px, compact 103 px, compact-and-selected 227 px.

| Window | Client area used | Page | Cards | Scale | Side pane | **Map side** | Today |
|---|---|---|---|---|---|---|---|
| 2560×1440 | 2560×1360 | 2412×1288 | full, 400 px | 1.16 | 520 | **1068 px** | not measured |
| 1920×1080 | 1920×1000 | 1772×928 | full, 344 px | 1.00 | 420 | **640 px** | about 318 px (v2 design G.1) |
| 1920×1080 at 125 % | 1536×784 | 1388×712 | compact, 292 px (five full cards need 746 px, 680 available) | 1.02 | 340 | **440 px** | page height under 760 px shows "enlarge window" (`analyticsModel.ts:40`) [C] |
| 1440×900 | 1440×820 | 1292×748 | compact, 240 px | 1.00 | 340 | **448 px** | about 300 px |
| 1366×768 | 1366×688 | 1218×616 | compact, 240 px | 0.87 | 340 | **374 px** | "enlarge window" [C] |
| 1366×768 at 125 % | about 1093×550 | about 945×478 [C] | roster strips | — | collapsed to rail | about 360 px [C] | "enlarge window" |

At every size the user can trade: collapse the side pane, narrow the cards, or use "โฟกัสแผนที่" (both columns to roster strips and the side pane to the rail), which gives a map as tall as the page allows.

### 3.4 Handles

| Handle | Between | Drag | Double-click |
|---|---|---|---|
| H1, H2 | card column and map (linked: both set the same card width) | horizontal | default card width, both columns expanded |
| H3 | stage and side pane | horizontal | default side width, expanded |
| H4 | summary and assistant | vertical | default split (56 : 44), both expanded |

- Markup: `<div role="separator" tabindex="0" aria-orientation aria-valuenow aria-valuemin aria-valuemax aria-controls aria-label>`. The label names the action and the keys in Thai.
- Pointer: `pointerdown` + `setPointerCapture`; moves are throttled with `requestAnimationFrame`; during a drag `user-select: none` on the body. Values are written to CSS custom properties on the page element, so React does not re-render during the drag; state and storage are committed on `pointerup`.
- The card columns live inside the viewer's shadow root (`MatchViewPanel.tsx:493-505`). Custom properties inherit through the shadow boundary, so the shadow CSS reads `var(--an-card-w)` and `var(--hc-scale)`; H1 and H2 are React elements laid over the viewer at the same offsets. No viewer rewrite is needed.
- No library. The prototype implements all of this in about 90 lines of plain JavaScript.

### 3.5 Collapse and expand

- Each region header has a chevron button. The bar has the two toggles. The Layout menu has one checkbox per region.
- Collapsed regions keep a visible stub (strip, rail or header) that expands on click, so nothing disappears without a way back.
- Summary and assistant cannot both be collapsed; collapsing the second one expands the first. To hide both, collapse the side pane.
- When the assistant is unavailable (not enabled in this build, `AnalyticsPage.tsx:839` shows the chat only in developer mode today) the assistant section is a 38 px header with the reason, and the summary takes the full height [M].

### 3.6 Keyboard

| Key | Action |
|---|---|
| `Tab` | Bar → Radiant cards (one stop) → H1 → transport → H2 → Dire cards (one stop) → H3 → summary tabs → summary text → H4 → composer |
| `F6` / `Shift+F6` | Jump between regions: Radiant cards, transport, Dire cards, summary, composer |
| On a handle: `←` `→` (or `↑` `↓` on H4) | Resize by 16 px; with `Shift` by 64 px |
| On a handle: `Home` / `End` | Minimum / maximum |
| On a handle: `Enter` | Collapse or expand the region it controls |
| `Ctrl+\` | Toggle the side pane |
| `Ctrl+Shift+\` | Toggle both card columns |
| `Ctrl+J` | Toggle the assistant section; when it opens, focus the composer |
| `Ctrl+0` | Reset the layout |
| On a card: `↑` `↓` | Previous or next hero of that team (roving tabindex; also selects) |
| On a card: `I` | Open the full buff and debuff list for that hero |
| `Space`, `←`, `→` outside inputs | Play or pause, seek ∓5 s (existing, `analyticsModel.ts:152-158`) |
| `Ctrl+Shift+A` / `Ctrl+Shift+N` | Ask AI about the selection / save it as a note |
| `Esc` | Close the open menu or popover |

`Ctrl+B` stays with the shell's left rail (`shell/railPreference.ts:35-36`). None of these combinations is used elsewhere in the renderer [V, by search]; whether WebView2 reserves `Ctrl+0` (zoom reset) in the packaged app must be checked on Windows [A].

### 3.7 Persistence and reset

- Storage: `localStorage`, key `kohbor.analytics.panes.v1`, following the existing pattern (`shell/railPreference.ts:6`, `shell/glassPreference.ts:6`): `try/catch` around every read and write, and the page works with defaults when storage is unavailable.
- Shape: `{ "L": { cardW, sideW, split, rad, dire, side, sum, chat }, "M": {…} }`. One entry **per size class**, so a layout tuned on a 2560 px monitor does not arrive on a laptop.
- Stored values are the user's intent; applied values are clamped every time (section 3.2). Unknown keys and out-of-range numbers fall back to defaults.
- Reset: Layout menu "คืนค่าเลย์เอาต์เริ่มต้น", `Ctrl+0`, or double-click a handle for that handle only. Reset affects the current size class.
- The selected summary tab and the hero-card display setting (section 6) are stored separately.

---

## 4. Where the summary lives, and annotation to chat

### 4.1 Decision: the side pane, summary above the assistant

| Option | Read while watching | Map size | Selection to chat | Verdict |
|---|---|---|---|---|
| A. Right pane, summary over assistant | yes, always | large | same pane, zero travel | **recommended** |
| B. Bottom drawer under the map | yes | loses height, which is what limits the map | far from chat | no |
| C. Floating sheet over the map | covers what is being watched | — | — | no |
| D. Keep the left panel | yes | small (today's problem) | chat is on the other side | no |

Why A: the two reading surfaces sit together, so the quote lands directly below where it was selected; the stage keeps all remaining width; and when the assistant is not available the summary simply takes the whole pane. The lead's starting proposal reached the same answer; this design keeps it and adds the rail, the snap rules and the per-size defaults.

Tabs: **สรุป · เทียบ · รายงาน AI · โน้ต** as a segmented control (the existing four, `knowledge/index.tsx:290`). The four labels need about 250 px and the pane minimum is 300 px, so they never scroll. `←` `→` moves between tabs.

Lane information: a "เลน" heading at the end of สรุป, empty for now with one muted line, and filled by the later lane work. Nothing about lanes is drawn on the replay.

### 4.2 Annotation without switching tabs

Quotable areas: the summary section body (any tab) and assistant answers.

1. **Select text** with the mouse or `Shift+arrows`. A small toolbar appears above the selection (below it when there is no room):
   - **ถาม AI เรื่องนี้**: adds a quote chip above the composer, expands the assistant section if it was collapsed (and the side pane if it was a rail), moves focus to the composer. The summary tab does not change and does not scroll.
   - **ไปที่ mm:ss**: shown only when the selection contains a time or the paragraph carries one. Seeks the replay.
   - **จดโน้ต**: saves the text with its source and time as a note, and shows "จดโน้ตแล้ว · ดูโน้ต". The current tab stays; the โน้ต tab shows a count.
2. **Without selecting**: every paragraph has a quote button that appears on hover and on keyboard focus and opens the same toolbar for the whole paragraph. This is the keyboard path and the touch path.
3. **Quote chip**: up to two lines of the text (the only place a line clamp is used, and the full text is sent), the source ("จาก สรุป › สรุป · 14:18") and a remove button. At most three chips per question. Sending with chips and no typed question sends "ช่วยอธิบายข้อความนี้".
4. **What is sent**: each chip becomes a Markdown block quote followed by its source line, placed before the question. No new request field is needed; it is plain text in the existing question. The 600-character cap per quote protects the context budget.
5. **Assistant unavailable**: "ถาม AI เรื่องนี้" is hidden; the other two actions work.
6. **Notes**: uses the existing `analytics_note_save_text` command (`commands.rs:906`, already called from `AnalyticsPage.tsx:551`), which creates one note per call. Appending many quotes to one running note would need a host change; this design does not require it [V for the command; A for whether one note per quote is acceptable to the owner, decision D7].

---

## 5. Hero card

### 5.1 Rows

Same structure as the locked card (v2 design F.1), with three changes: stat labels are icons, the buff chips become an icon tray, and regeneration moves onto the bars.

| Row | Content | Change |
|---|---|---|
| `pt` + `top` | portrait with level; hero name; K/D/A; LH/DN; net worth with the gold icon | The name is shown when the column is at least 330 px wide; below that the portrait, `title` and `aria-label` carry it |
| `bars` | HP and mana bars with "current / max" centred | **Regen at the right end of each bar** ("+7.4", "+2.1"), as the game HUD does. This frees the stat row |
| `ab` | ability tiles with level pips | **Status tray** fills the rest of the row (section 5.3) |
| `it` | 6 items, 3 backpack, TP, neutral, gold in hand | Tiles 27×20.5 px at scale 1 so the row fits 344 px without wrapping |
| `st` | STR, AGI, INT, damage | Icon + value + green bonus; the primary attribute value is in `--warning` |
| `dv` | armour, magic resistance, spell amp, attack speed / move speed, evasion, status resistance, lifesteal | Icon + value; zero values are muted, not removed |

Heights in the prototype at scale 1 and 344 px: top 18, bars 25, abilities 31, items 21, attributes 15, derived 32; card 170 px [M]. The v2 design computed 138 px for the text-label card; the icon rows and the tray cost about 30 px. That is why 1920×1080 at 125 % falls to compact cards (section 3.3) and why the display setting (section 6) matters: hiding four rarely used cells returns 16 px per card [M].

### 5.2 Stat icons

- The implementation exists: `matchViewer.mjs:83-92` renders icons when `statLabelMode` is `"icon"`, with the Thai and English name in `aria-label`. Analytics passes `statLabelMode="text"` at `AnalyticsPage.tsx:835`. The change is to pass `"icon"`, enlarge the icon, and add `title` so a mouse user also gets the full name.
- Icon size: `calc(14px × --hc-scale)`. Today it is 10 px (`heroCard.css:442`), too small to recognise.
- Catalogue: `live/statIcons/catalog.ts` (15 keys). Thirteen icons are game assets in `assets/dota/<build>/stat-icons/`; spell amp, status resistance, GPM and XPM are Kohbor-drawn SVGs in `live/statIcons/`. All are local.
- Tooltip text comes from `accessibleLabel`, for example "ARM — เกราะ (Armor)". A "ปุ่มลัด และความหมายไอคอน" entry in the More menu lists them all for first-time users.
- Net worth and gold in hand also get the gold icon. K/D/A and LH/DN stay as numbers with tooltips; they are in the top row, which the owner did not ask to change.

### 5.3 Status tray: buffs and debuffs

Placement: right part of the ability row, the way the game HUD puts statuses above the ability bar. No extra row and no extra height.

| Aspect | Rule |
|---|---|
| Data | Hero `mods`, entries `[start, end, name, source]`. Active at time t when `start ≤ t ≤ end` |
| Classes | **Control** (enemy source and `isControlEffect`, `replayPack.mjs:89-94`), **debuff** (enemy source), **buff** (self, ally, or a non-hero source on the hero's side). Unknown source: treated as buff, tooltip says "ไม่ทราบที่มา" |
| Shape and colour | Buff: circle, ring in `--text-2`. Debuff: rounded square, ring in `--enemy`. Control: rounded square, ring and seconds in `--critical`, plus a 1 px outer line; the card border also turns `--critical`. Shape, colour and position all differ, so colour is never the only signal |
| Order on screen | Game order: buffs on the left, a 1 px divider, debuffs on the right with the most urgent at the right edge |
| Duration | Ring sweeps down as the time runs out (`conic-gradient`). Seconds under the icon: one decimal under 10 s, whole seconds under 60 s, "1m" above, "∞" for a permanent status |
| Stacks | Small count badge at the top right (only when the bundle provides it; see 5.6) |
| Icon size | 20 px at scale 1, number 9 px (inside the card exemption) |
| How many | As many as fit: `floor((tray width + gap) ÷ 23 px)`, clamped to 2–8. With four abilities on a 344 px card that is 8; with six abilities, 6 [M]/[C] |
| Who is cut | Priority: control, then other debuffs by least time left, then buffs by least time left, permanent buffs last. Control effects are never cut while a slot exists |
| Overflow | The last slot becomes "+N". Click it, or press `I` on the focused card, to open a list of everything: icon, name, class, source hero, time left, grouped ดีบัฟ / บัฟ. Nothing is dropped silently |
| Duplicates | Same modifier name from several sources: one icon, the longest remaining time, the sources listed in the tooltip |
| Tooltip | "Duel · ควบคุม · จาก Legion Commander · เหลือ 3.2 วินาที". Display name from the bundle's name table (`S.D.names`) with `prettyMod` as fallback; the raw modifier name is shown only in developer mode |
| Alert | Today an active alert **replaces** all chips (`matchViewer.mjs:430`). New: the tray always stays; the alert is the card border plus the control icon; its sentence is in the tooltip and on the timeline |
| Compact card | Same tray. Roster strip: up to 3 dots, control first |
| Hidden statuses | A small patch-scoped list hides cosmetic or bookkeeping modifiers. Seen in the samples: `*_arcana_kill_effect`, `*_retribution_tracker`, `modifier_pudge_meat_hook_reveal`. A hidden name still appears in the developer-mode list |
| Not focusable one by one | Ten cards × eight icons would be eighty tab stops. The card is one stop; `I` opens the list as text |

### 5.4 Mapping a modifier to an icon

There are no buff icons as such, and the installed stats export has no modifier table: `assets/dota/6989/stats.json` lists a `modifiers` array for 0 of 1,654 abilities [V]. So the icon is resolved from the name, in tiers. The first hit wins.

| Tier | Rule | Example |
|---|---|---|
| 0 | Override table shipped in the replay pack (patch-scoped JSON): `{ modifier: { icon, kind? } }` | `modifier_eul_cyclone` → `items/cyclone`; `modifier_item_dustofappearance` → `items/dust`; `modifier_item_invisibility_edge_windwalk` → `items/invis_sword`; tower aura → `abilities/tower_armor_aura`; fountain → `abilities/fountain_heal` |
| 1 | `modifier_item_<x>…`: longest underscore-token prefix of `<x>` that is a file in `items/` | `modifier_item_phase_boots_active` → `items/phase_boots` |
| 2 | Longest token prefix that is a file in `abilities/`, then in `items/` | `modifier_legion_commander_duel` → `abilities/legion_commander_duel`; `modifier_rune_haste` → `abilities/rune_haste`; `modifier_black_king_bar_immune` → `items/black_king_bar` |
| 3 | Compare with underscores removed against the **source hero's** ability names from the bundle (`abil[].n`) | `modifier_windrunner_shackle_shot` ↔ `windrunner_shackleshot`; `modifier_phantom_assassin_stiflingdagger` ↔ `…_stifling_dagger` |
| 4 | Generic modifier with a hero source: the source hero's cast that ended within 3 s before `start` (the viewer already pairs casts and modifiers, `matchViewer.mjs:1064-1085`). The tooltip says it is inferred: "น่าจะมาจาก …" | `modifier_stunned` from Earthshaker 0.3 s after Fissure → Fissure icon |
| 5 | Kohbor-drawn category glyph chosen by keyword (stun, silence, root, slow, disarm, break, invisible, heal, shield, damage up, armour down), with the source hero's portrait as a corner badge when known | `modifier_silence`, `modifier_break` |
| 6 | Generic ▲ (buff) or ▼ (debuff) glyph | anything else |

Coverage on the four local bundles: 149 distinct modifier names, 5,706 intervals. Tiers 1–2 alone resolve 126 names and 4,621 intervals (81 %) [V, by running the rule against the local asset file names]. The 23 unresolved names are generic states (`modifier_stunned`, `modifier_silence`, `modifier_break`, `modifier_knockback`, `modifier_bashed`, `modifier_invisible`), compound spellings (`dragonknight_breathefire`, `drowranger_wave_of_silence`, `forcestaff`, `stiflingdagger`, `shackle_shot`), irregular item names (`eul_cyclone`, `dustofappearance`, `invisibility_edge`, `urn_damage`) and cosmetic markers. Tiers 0, 3, 4 and 5 are designed for exactly these. One wrong hit was seen and belongs in tier 0: `modifier_dragon_knight_frost_breath_slow` resolves to `dragon_knight_frost`, which is the right family but should be confirmed.

The resolver is a pure function `(modifierName, sourceHeroId, bundle, pack) → { kind, icon | glyph, inferred }` with a unit test over a names-only fixture of the 149 names. A name that falls to tier 6 is logged once in developer mode so the override table can grow.

### 5.5 Finding: why the Duel-win buff and the tower buff do not appear

**They are not in the bundle. The engine drops them before the UI sees anything.** The UI has separate, smaller problems.

Engine (`F:\gsi-log\replay-engine-rs\src\combat.rs` at `5db8002`, the pinned commit, `docs/design/REPLAY-ENGINE-PROVENANCE.md:8-10`):

1. **Whitelist.** A modifier added to a hero is kept only if it was applied by an **enemy hero**, or its name contains one of 58 substrings in `SELFBUFF` (`combat.rs:14-22`; the test is at `:242-243`). "duel" is not in the list. The Duel-victory damage bonus is applied by Legion Commander to herself, so it fails both tests and is skipped at `:244-246`.
2. **Auras and fountain are excluded by name.** `:244`: `nm.contains("aura") || nm.contains("fountain")` → skip. A tower's protective aura is named as an aura and comes from a building, not an enemy hero, so it fails twice.
3. **Only closed, short intervals are written.** An interval is emitted only when a matching remove event arrives (`:249-254`) and only if it lasted at most 90 s (`:251`, `30 * 90` ticks). A permanent modifier never gets a remove event, so it would be lost even if it passed the whitelist. Modifiers still active at the end of the replay are lost the same way. A re-application while the first is open overwrites the start time (`:247`).
4. **No stack count.** `Mod` has `t0, t1, name, src` only (`:56-61`). A Duel bonus is a stack that grows; there is nowhere to put the number.
5. The contract does not constrain this: `mods` is only `{ "type": "array" }` (`contracts/replay-bundle.schema.json:214`).

Data check on the four local bundles (all schema 3.0): three contain Legion Commander. On her own hero object there are **zero** modifiers with "legion" in the name. `modifier_legion_commander_duel` appears 23 times, always on an enemy (the Duel itself). No name in any bundle contains "tower", "aura" or "fountain". Source kinds: 3,980 from another hero, 1,703 self, 23 from neutral creeps, none from buildings [V].

The exact game names of the missing modifiers (expected: `modifier_legion_commander_duel_damage_boost`, `modifier_tower_aura_bonus`) are from memory of the game files and must be confirmed from a raw combat-log dump [A].

Renderer (smaller, but real):

- `modsAt` keeps at most 6 after de-duplication (`matchViewer.mjs:378-387`) and `cardHTML` shows the first 3 (`:426`).
- The sort puts control first, then debuffs (`:385`), so **own buffs are the first to be cut**: a hero with three debuffs shows no Black King Bar or rune even though they are in the data.
- An active alert replaces every chip with one alert chip (`:430`).
- Chips are text only, and in the shared card the row is `overflow: hidden` with `white-space: nowrap` (`heroCard.css:434-435`), so a chip that does not fit is clipped without notice.
- The up-to-9 concurrent statuses seen on one hero (median of each hero's maximum: 5) show that 3 is too few [V].

Live cards: there is no buff source at all (`HeroCard.tsx:38` "บัฟ: ยังไม่มีแหล่งข้อมูล", `heroCard.css:80`). This design does not change that.

### 5.6 What to do about it

Now, in the renderer, with today's bundles (3.0 and 3.1): the tray, icons, priority and overflow list of 5.3–5.4. Enemy-applied debuffs and the whitelisted self buffs (BKB, runes, Blade Mail, Windrun, consumables and the rest) become visible and are no longer cut after three. One "ⓘ" in a team column header and one line in the overflow list say: "บัฟถาวร ออร่า และจำนวนสแต็ก ยังไม่มีในข้อมูลรีเพลย์". The UI never shows an empty tray as "no buffs" for those categories.

Engine request (draft, for the owner to send to the engine session; a schema bump to 3.2 with the usual golden tests and re-pin):

1. Record every modifier whose parent is one of the ten real heroes, **without the name whitelist**, and classify instead of filtering. Prefer the modifier entity state (the active-modifiers table: creation time, duration, stack count, aura flag, caster) over combat-log add and remove pairs, because permanent and aura modifiers are visible there.
2. Keep `mods` unchanged for compatibility. Add, on each hero object (it is open, `additionalProperties: true`, schema `:239`):
   - `mods_long`: `[start, end | null, name, source, flags]` for intervals longer than 90 s or still open at the end (`end: null`), `flags` containing `"aura"` and/or `"permanent"`;
   - `mod_stacks`: `[time, name, count]` step series for stacking modifiers.
3. Source for non-hero casters: the unit name (for example a tower) and its team.
4. Report which names were added by removing the whitelist on one sample replay, and the bundle size change.

Renderer after 3.2: permanent buffs sit at the left end of the tray with "∞" and a stack badge; aura buffs show while active. Absent keys on older bundles keep the "ⓘ" note. The prototype's "ข้อมูลบัฟ: หลังอัปเดตตัวแยก (ข้อเสนอ)" switch shows this state with a Duel stack on Legion Commander and a tower aura on a hero by a tower.

Not recommended: deriving "Duel wins" in the renderer from deaths during a Duel, or a tower aura from position. Both are inferences presented as buffs, and both can be wrong (a death in a Duel is not always a Duel win; aura range depends on tower state). Offered only as decision D4.

### 5.7 Card density

| Density | When | Shows | Size at scale 1 [M] |
|---|---|---|---|
| Full | column ≥ 292 px **and** five full cards fit the height at scale ≥ 0.85 | all rows | 344 × 170 px |
| Compact | otherwise | portrait, top row without the name, bars, abilities with the tray. The **selected** hero's card shows every row | 240 × 103 px; selected 240 × 227 px |
| Roster | column collapsed, or compact does not fit | portrait, two thin bars, status dots; hover or focus shows the full card as a popover | 56 px wide |

The v2 design said the card only scales and never rearranges (F.2 item 4). Compact density breaks that rule on purpose, because scaling alone cannot give a readable card and a large map at 1440×900 and below. This is decision D3; the alternative is full cards at 0.85 with a map of about 330 px at 1440×900 [C].

---

## 6. Hero card display settings (owner request added 2026-11-25)

"Let us configure the hero card. The config applies to both the Live page and the Replay/Analytics cards. Use checkboxes for what to show."

### 6.1 One setting, two renderers

There are two card implementations [V]:

- Live: React, `live/HeroCard.tsx` (`OwnHeroCard`, `CompactHeroCardItem`), cells from `statCells()` (`heroCardModel.ts:150-163`), drawn in `CardSections` (`HeroCard.tsx:158-207`); the compact own-field card further limits them with `compactOwnFieldStats` (`heroCardModel.ts:139-145`).
- Replay and Analytics: HTML strings in a shadow root, `matchViewer.mjs` `statsHTML` (`:507`), `derivedHTML` (`:487`), `barsHTML` (`:534`) and the status row (`:430`).

Both already share one key list and one icon catalogue: `STAT_KEYS` and `STAT_ICON_CATALOG` in `live/statIcons/catalog.ts`. The setting is defined on those keys, so one stored object drives both:

```ts
// live/heroCardDisplay.ts (new, pure)
export type HeroCardGroup =
  | "attrs" | "dmg" | "reg" | "arm" | "mr" | "amp" | "as" | "ms" | "ev" | "sr" | "ls" | "rates" | "status";
export interface HeroCardDisplay { v: 1; show: Record<HeroCardGroup, boolean> }
export const GROUP_KEYS: Record<Exclude<HeroCardGroup, "status">, readonly StatKey[]> = {
  attrs: ["str", "agi", "int"], dmg: ["dmg"], reg: ["reg"], arm: ["arm"], mr: ["mr"], amp: ["amp"],
  as: ["as"], ms: ["ms"], ev: ["ev"], sr: ["sr"], ls: ["ls"], rates: ["gpm", "xpm"],
};
export function visibleStatKeys(d: HeroCardDisplay): ReadonlySet<StatKey>;   // the only mapping both renderers use
export function readHeroCardDisplay(storage): HeroCardDisplay;              // defaults on missing or invalid data
export function writeHeroCardDisplay(storage, d): void;
```

| Renderer | How it applies the setting |
|---|---|
| Live full and team cards | `view.stats.filter(cell => visible.has(cell.key))` at the point where `displayedStats` is chosen (`HeroCard.tsx:163`) |
| Live compact own-field card | `COMPACT_OWN_FIELD_STAT_KEYS ∩ visible`. The compact card can only show fewer cells than its own list, never more |
| Replay and Analytics | `mountMatchView(…, { visibleStats, showStatus })`; `statsHTML`, `derivedHTML` and `barsHTML` skip hidden keys; the tray is not rendered when `status` is off. `MatchViewerSurface` gets a matching prop |
| Live "status" | Live has no buff source, so the checkbox changes nothing there today; it will apply when a source exists. The row says "รีเพลย์" beside it |
| Replay "GPM / XPM" | The replay card has no GPM or XPM cell today; the checkbox applies to Live only and says "เฉพาะหน้า Live". If the owner wants earned-gold rate on replay cards (available in 3.1), that is a separate, small addition |

Storage: `localStorage` key `kohbor.hero-card.display`, same pattern as the rail and glass preferences. Other windows of the app (the second-monitor Live view) pick up a change through the `storage` event; whether every Live window shares the same web origin must be confirmed, otherwise a Tauri event carries it [A]. This is a display preference, not a requirement or threshold, and it stores no match data.

### 6.2 The groups

| Checkbox (Thai label) | Keys | Icon | Where it shows | Default |
|---|---|---|---|---|
| STR / AGI / INT (one set) | str, agi, int | primary_strength / agility / intelligence | attribute row | on |
| พลังโจมตี | dmg | damage | attribute row | on |
| ฟื้นฟู HP / มานา | reg | health_regen, mana_regen | on the bars in replay (section 5.1); a cell in Live until Live adopts the same placement | on |
| เกราะ | arm | armor | derived grid | on |
| ต้านทานเวท | mr | magic_resist | derived grid | on |
| เพิ่มพลังเวท % | amp | spell_amp (Kohbor SVG) | derived grid | on |
| ความเร็วโจมตี | as | attack_speed | derived grid | on |
| ความเร็วเคลื่อนที่ | ms | move_speed | derived grid | on |
| หลบหลีก | ev | evasion | derived grid | on |
| ต้านทานสถานะ | sr | status_resistance (Kohbor SVG) | derived grid | on |
| ดูดเลือด | ls | lifesteal | derived grid | on |
| GPM / XPM | gpm, xpm | gold_coin, xp (Kohbor SVGs) | Live only | on |
| บัฟและดีบัฟ | — | — | status tray, replay only today | on |

Defaults: **everything on**, which is exactly what each card shows today, so nobody's card changes until they choose. Two presets beside "คืนค่าเริ่มต้น": "แสดงทั้งหมด" and "เฉพาะค่าหลัก" (STR/AGI/INT, damage, armour, magic resistance, move speed, statuses). The alternative default is decision D5.

Portrait, level, name, K/D/A, LH/DN, net worth, bars, abilities and items are always shown: they identify the hero and its state, and hiding them would make cards on the two sides incomparable. Making those rows optional too is possible with the same mechanism and is left for a later request.

The order of cells is fixed and not user-sortable, so a stat is always in the same relative place on all ten cards.

### 6.3 Reflow without gaps

- A hidden cell is **not rendered** (no `visibility: hidden`, no placeholder).
- Attribute row: a wrapping flex row; remaining cells close up to the left.
- Derived grid: column count is computed from the number of visible cells n: `n ≤ 4 → n columns, one row`; `n > 4 → ceil(n ÷ 2) columns, two rows` (so 5 → 3 + 2, 6 → 3 + 3, 7 → 4 + 3, 8 → 4 + 4). Cells fill row by row, left to right. In a compact card the grid is capped at 3 columns.
- A row with no visible cell is removed, including its gap. The card gets shorter.
- All ten cards in a view always use the same setting, so they stay the same height and aligned.
- The card scale is then recomputed (section 3.2): shorter cards grow, up to the maximum scale, or let full cards fit where only compact fitted before. In the prototype, hiding spell amp, evasion, status resistance and lifesteal turns the derived grid into one row of four and the card goes from 170 to 154 px [M].
- With everything off, the card is portrait, top row, bars, abilities and items. That is allowed.

### 6.4 Where the setting lives

1. **Settings page**, a new section "การ์ดฮีโร่" (`settings/SettingsPage.tsx` renders `SETTINGS_SECTIONS`; the nav is `.settings-nav`). It holds the same checkbox list beside a live preview card, plus the note that the setting applies to Live and replay. This is the canonical home and the place a user would look.
2. **Quick access**: a card-settings icon button in the Analytics bar and on the Live page's card area header. It opens a popover with the same component. Changes apply at once; there is no Save button. `Esc` closes it and returns focus to the button.

One component, `HeroCardDisplaySettings`, is used in both places. Not chosen: a gear on every card (ten gears, and it would suggest a per-card setting, which this is not).

Accessibility: native checkboxes with visible labels and the stat icon beside each; groups have headings ("หลัก", "ป้องกันและเวท", "โจมตีและเคลื่อนที่", "อื่น ๆ"); each row is at least 32 px high.

---

## 7. States

| State | Bar | Stage | Side pane |
|---|---|---|---|
| No replay in the library | picker reads "ยังไม่มีรีเพลย์"; toggles disabled | one empty state: what Analytics does, how a replay gets here, primary button "เพิ่มไฟล์ .dem…" | collapsed to the rail |
| Nothing selected | picker reads "เลือกรีเพลย์" | same empty state with "เปิดคลังรีเพลย์" | rail |
| Queued or parsing | status chip | progress panel. A determinate bar only if the host reports progress; otherwise an indeterminate bar and the sentence "ระบบไม่ทราบเวลาที่เหลือ". No skeleton numbers | summary: "สรุปจะพร้อมเมื่อแยกรีเพลย์เสร็จ"; composer disabled with that reason |
| Failed / needs data pack | chip plus "ลองอีกครั้ง" | reason in plain Thai, mapped from the host's reason code; never a raw code | as parsing |
| No map calibration or no pack for the patch (blank today, `MatchViewPanel.tsx:452-454`) | — | "แผนที่ของแพตช์นี้ยังไม่พร้อม": cards still render, the map area shows the message | normal |
| Ready, bundle 3.1 | normal | normal; winner chip in the winning team's header | normal |
| Ready, bundle 3.0 | warning chip "บันเดิล 3.0 · แยกใหม่" | no winner chip; result in the picker is "—" with the reason in the tooltip; no hero-damage cell (as the code does today, `matchViewer.mjs:408-412`) | one notice at the top of สรุป and เทียบ naming the four missing things (winner, draft, gold earned, hero damage) with "แยกใหม่"; those fields show "—" |
| Unknown single value | — | "—" in the cell; tooltip gives the reason; the row keeps its position | "—" |
| Buff categories the engine does not record | — | "ⓘ" in a column header and one line in the status list | — |
| Assistant not enabled in this build | no notice in the bar | "ถาม AI เรื่องนี้" hidden | assistant section is a header with "ยังไม่เปิดให้ใช้ในรุ่นนี้"; summary takes the full height |
| Assistant enabled, consent missing or changed | dot on the side pane toggle while collapsed | — | notice row at the top of the assistant section with "อ่านและยินยอม" |
| Window too small (below about 880×440 page px) | — | "ขยายหน้าต่างเพื่อดู Analytics" with the needed size | hidden |
| Playing | — | only the clock, map, bars and trays update; pane sizes and scroll positions do not move | summary does not auto-scroll |

A background parse finishing must not reset what the user is watching (review finding E.2, `AnalyticsPage.tsx:177-239`). That is a separate fix, but this layout depends on it for the pane state to feel stable.

---

## 8. Implementation slices (one worker, in order)

Write area for all slices: `apps/desktop/src/analytics/**`, `apps/desktop/src/replay/MatchViewPanel.tsx`, `matchViewer.mjs`, `matchViewer.css`, `apps/desktop/src/live/heroCard.css`, `heroCardModel.ts`, `HeroCard.tsx`, new `live/heroCardDisplay.ts`, `apps/desktop/src/settings/**` (S7), `App.tsx` and `styles.css` only if D1 is approved, and `apps/desktop/tests/**`. No new dependency. Tests are unit and DOM-structure tests (synthetic evidence); each slice also needs one look in the real Windows build, which is a different evidence class and is listed separately.

| Slice | Change | Acceptance checks |
|---|---|---|
| **S1 Pane model** | New pure module `analytics/analyticsPanes.ts`: size class, defaults, clamping, fallbacks, density and scale (section 3.2). Replaces `analyticsLayout` (`analyticsModel.ts:25-60`). Storage read and write | Unit tests: the six page sizes of 3.3 give the listed class, density and collapsed flags; map side ≥ 300 or the next fallback applies; invalid stored JSON gives defaults; values are clamped, not rewritten. No DOM |
| **S2 Pane shell** | `AnalyticsPage.tsx`: remove the left `aside` (`:797-831`), the drawer and reading mode, and `MatchupStrip` (`:834`). Add the side pane with summary section (the four existing tab components, unchanged) over the assistant section (existing feed and composer). Four `role="separator"` handles, collapse buttons, rail. CSS in `analytics.css` | Drag each handle with the mouse: sizes change, release persists, reload restores. Keyboard table of 3.6 passes for handles. Double-click resets. Collapsing the summary and then the assistant re-expands the summary. With developer mode off the assistant is a header and the summary is full height. No horizontal scrollbar at any of the six sizes |
| **S3 Stage** | `MatchViewPanel.tsx` overrides (`:493-505`): columns from `--an-card-w`, continuous `--hc-scale`, map side from measured space, transport directly under the map in one row plus the event strip, team headers with kill score and winner chip | Map side within 4 px of S1's value at the six sizes; five cards never overflow their column (scrollHeight = clientHeight); the transport is as wide as the map (minimum 480 px); the event strip hides when the centre is under 470 px high; the lane strip is not in the DOM |
| **S4 Top bar** | One row (section 2). Picker, conditional chips, ฮีโร่ของฉัน, two toggles, three icon buttons, two menus. If D1 is approved: render it in the shell header slot and add a compact header variant for this page | At bar widths 1400, 1100, 900 and 700 px: no element overflows the bar, no ellipsis, hero name and result always present, every icon button has `title` and `aria-label`. Menus open with click and `Enter`, move with arrows, close with `Esc`, return focus. The old pills, the reading-mode button and the bar-level AI notice are gone |
| **S5 Annotation** | Selection toolbar, paragraph quote buttons, quote chips, note saving through `analytics_note_save_text`, seek | Select in สรุป → "ถาม AI เรื่องนี้" → a chip appears, the composer has focus, the selected tab is unchanged and its scroll position is unchanged. Three chips maximum. Sent question contains each quote as a block quote with its source. "ไปที่" appears only with a time and seeks to it. `Ctrl+Shift+A` and `Ctrl+Shift+N` work on a keyboard selection. With the assistant unavailable the ask action is absent and the note action works |
| **S6 Stat icons** | Pass `statLabelMode="icon"` (`AnalyticsPage.tsx:835`); icon size 14 px × scale; `title` on each cell; regen on the bars; item tile sizes of 5.1 | Every stat cell has an image and an accessible name from the catalogue; no text label remains in Analytics cards; at 344 px and scale 1 no card row wraps; a Live card screenshot is unchanged (Live is not touched in this slice) |
| **S7 Card display setting** | `live/heroCardDisplay.ts`, `HeroCardDisplaySettings` component, Settings section, quick buttons, wiring into `HeroCard.tsx` and `matchViewer.mjs` | Unit: `visibleStatKeys` for all-on, all-off and the core preset. DOM: with four derived cells hidden, the Live card and the replay card both render exactly the remaining keys, in catalogue order, with no empty cell elements and the grid column count of 6.3. Changing the setting in Analytics changes an open Live view without reload. Missing or corrupt storage gives all-on |
| **S8 Status tray** | `modsAt` returns every active status with class, source and remaining time; resolver of 5.4 with the override table; tray rendering, overflow, list popover, hide list; alert no longer replaces the tray | Resolver unit test over the 149-name fixture: tiers 1–2 resolve at least the 126 names listed in the fixture, and no name throws. Synthetic bundle with 10 concurrent statuses on one hero: control effects are shown first, "+N" equals the hidden count, the list shows all 10. A hero with 3 debuffs and Black King Bar shows the BKB icon. The "ⓘ" note is present on 3.0 and 3.1 bundles |
| **S9 Compact and roster** (only if D3 is approved) | Compact density and roster strip, selected-card expansion, roster popover | At 1292×748: compact cards, map ≥ 440 px, the selected card shows all rows and nothing overflows. Collapsing a column shows five roster items that select a hero on click and on `Enter` |
| **S10 Engine data** (separate session; owner sends the request) | Section 5.6 request; then accept schema 3.2 and render `mods_long` and `mod_stacks` | Engine: golden tests for a replay with Legion Commander and for a hero under a tower. Kohbor: a 3.2 bundle shows the permanent stack with its count; 3.0 and 3.1 bundles are unchanged and keep the note |

Suggested order: S1 → S2 → S3 → S4 (the layout the owner asked for) → S6 → S7 → S8 (the card) → S5 → S9. S10 runs in parallel in the engine repository.

Windows checks to record as their own evidence (not replaceable by the tests above): the page at 1366×768, 1440×900, 1920×1080 at 100 % and 125 %, and 2560×1440; drag smoothness while the replay is playing; `Ctrl+0` and `Ctrl+\` in the packaged WebView2 build.

---

## 9. Owner decisions

Listed with options and a recommendation in `README.th.md`. In short:

| ID | Decision | Recommendation |
|---|---|---|
| D1 | Merge the Analytics bar into the shell header (one 48 px row) or keep the 80 px shell header | merge |
| D2 | Summary home: right pane above the assistant, or another place | right pane |
| D3 | Compact card density on small windows, or full cards only | compact |
| D4 | Duel-win and tower buffs: wait for the engine, or show a derived estimate now | wait; send the engine request |
| D5 | Hero-card setting defaults: all on, or a shorter default | all on |
| D6 | Minimum card scale 0.85 (smallest card text about 8.4 px) | accept for cards only |
| D7 | "จดโน้ต": one note per quote (works today) or one running note per match (needs a host change) | one per quote now |
| D8 | Keyboard shortcuts of 3.6 | accept; verify `Ctrl+0` on Windows |

---

## 10. What was verified, and limits

Verified in the prototype (Chromium, automated): layout at five window presets with no card or bar overflow; mouse drag of the side-pane handle (420 → 569 px) and of a card handle past the snap point (collapsed to 56 px); persistence written on release; keyboard resize, `Home`, `Enter` on handles; selection toolbar, quote chip, focus move, quoted send, note saving, seek from a paragraph; the 3.0, no-assistant, parsing and empty states; card setting reflow. **Not confirmed by the automated run:** mouse drag of the summary/assistant handle (the 8 px target was missed at the test scale; its keyboard path and its code path are the same as the others), and anything in the real app.

Limits:

- The prototype is a mockup. Its numbers come from sample content and a simplified shell; section 3.3 must be re-measured in the app.
- Hero stats, statuses, summary text and chat in the prototype are invented and marked "ตัวอย่าง". Hero names are game hero names; there are no player names. To look right it embeds about 100 small local game icons (downscaled) from `apps/desktop/src/assets/dota/6993`; the file is for local review and should not be published or shared outside the team without the rights owner's view. The map is a schematic drawing, not the game map.
- The data finding rests on four local bundles, all schema 3.0, and on the engine source at the pinned commit. No 3.1 bundle was available locally; the engine's modifier code is the same file for both, so the finding holds for 3.1 [V for the code, A for the absence of a 3.1 sample].
- The modifier names for the Duel bonus and the tower aura are unconfirmed.
- This document does not change requirements, thresholds or the bundle contract. The engine request and the 12 px text-floor exemption are owner decisions.
