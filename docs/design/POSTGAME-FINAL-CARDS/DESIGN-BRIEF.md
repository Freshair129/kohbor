# Post-game final hero cards — design brief

Status: design proposal (agent-authored, not owner-approved). Design only; no source was changed.
Scope: the ten `PostGameFinalCards` items (`apps/desktop/src/live/HeroCard.tsx`, bottom), their view model
`PostGameSummaryView.frozenCards` (`apps/desktop/src/live/postGameSummaryModel.ts`) and their styles.
Note: the current styles are in `apps/desktop/src/live/live.css` lines 229-249, not in `heroCard.css`.
Companion: `WIREFRAME.md` (same folder). Out of scope: backpack, neutral item, centre summary, any new data source.

## 1. Users and context

- One user: the player, seconds after a match ends, on the Live deck (owner window 1300x725, dark theme pinned).
- Two questions, in this order: "how did I do?" and "how did the other nine do?". The second can only be
  answered after the replay is parsed. Until then nine cards have an identity at most, and no values.
- Today that waiting state shows about 100 dashes (screenshot `1.png`). It reads as broken, not as waiting.
- Viewing distance is desk distance; the cards are glanced at, then one card is inspected by hover or keyboard.

## 2. Hierarchy rationale

Reading order inside one card, strongest first:

1. Who: portrait (44 px) with level badge, hero name, team accent. Identity survives every state.
2. Result: K / D / A, the largest numerals on the card (18 px mono bold).
3. Economy: net worth value (16 px mono bold) and a full-width comparison bar on the bottom edge.
4. Build: six item wells in native 88:64 art ratio.
5. Detail: LH / DN, GPM, XPM at the 12 px floor. Labels are muted, values are not.

State is shown by structure, not by filler characters: a card without values does not draw value slots at all.
A dash appears only where a single value is missing next to known ones.

## 3. Layout spec (card 340 x 115 px, column 590 px = 5 x 115 + 4 x 4 gap, rounded)

Box: border 1 px `--line`, left accent 4 px `--c`, radius 6 px, padding 6 px 8 px 5 px.
Content box: 319 x 102 px. Rows (gap 4 px): R1 44, R2 18, R3 24, bar 4.

| Area | Size | Content |
| --- | --- | --- |
| R1 portrait | 44 x 44, radius 6 | `HeroPortrait` with `--hero-portrait-size: 44px`; level badge 20 x 20 circle overlapping bottom-right by 4 px |
| R1 name block | flexible, min 96 | line 1: name 14 px / 19 px + "You" chip (18 px high); line 2: meta 12 px / 16 px |
| R1 KDA block | auto, max 120, right-aligned | numerals 18 px / 22 px; caption 12 px / 16 px |
| R2 stats | 215 x 18 | three pairs `label value`, gap 10 px, single line |
| R3 items | 213 x 24 | 6 wells 33 x 24, gap 3 px |
| R2+R3 net worth | 96 x 46, right-aligned | label 12 px / 18 px; value 16 px / 24 px |
| Bar | 319 x 4, radius 2 | track `--line`, fill `--c` |

Gaps: 8 px between R1 columns and between the left block and the net-worth block.
List: keep `grid-template-rows: repeat(5, minmax(0, 1fr))` and gap 4 px, so slot N of Radiant stays level with
slot N of Dire and nothing moves when the replay arrives. Both columns use the same left-to-right layout and
a left accent; the Dire column is not mirrored (one reading pattern for Thai text and numerals).

Compact inner layout for NEEDS_REPLAY (same 340 x 115 cell): R1 only (portrait, name, state chip in place of
KDA) plus one message line; the block is vertically centred, the card ground is hatched and the border dashed.
No stat row, no item wells, no bar.

## 4. Type scale

Family `--font-ui`; numerals `--font-mono` with `font-variant-numeric: tabular-nums`. Nothing below 12 px.
Any line that can hold Thai uses line-height >= 1.35 (`--lh-tight`); wrapping Thai text uses 1.5 or `--lh-thai`.

| Role | Size / line | Weight | Colour |
| --- | --- | --- | --- |
| KDA numerals | 18 / 22 | 700 mono | `--text`; separators `--muted` |
| Net worth value | 16 / 24 | 700 mono | `--text` |
| Hero name | 14 / 19 | 600 | `--text` (`--text-2` when hero unknown) |
| Stat value | 12 / 18 | 600 mono | `--text` |
| Stat label, captions, meta | 12 / 18 (meta 12 / 16) | 400 | `--muted` |
| Level badge | 12 / 18 | 700 mono | `--text` on `--ground` |
| Chips (You, Needs replay) | 12 / 18 | 600 | see section 5 |
| Message line | 12 / 18 | 400 | `--text-2` |
| Item text fallback | 12 / 24 | 600 | `--text-2` |

## 5. Colour and tokens

All colours are existing Command Deck tokens (`docs/design/visuals/command-deck/tokens.css`, imported by
`apps/desktop/src/styles.css`). Ratios below were computed for this brief with the WCAG 2.x formula.

| Use | Foreground | Background | Ratio | Need |
| --- | --- | --- | --- | --- |
| Name, values | `--text` #ede6d8 | `--surface` #1c1c1c | 13.72 | 4.5 |
| Message line | `--text-2` #cbc4b7 | `--surface` | 9.83 | 4.5 |
| Labels, captions | `--muted` #a69f93 | `--surface` | 6.49 | 4.5 |
| Values on Radiant tint | `--text` | `--ally-surface` #18242f | 12.69 | 4.5 |
| Labels on Radiant tint | `--muted` | `--ally-surface` | 6.01 | 4.5 |
| Values on Dire tint | `--text` | `--enemy-surface` #2e1e12 | 12.90 | 4.5 |
| Labels on Dire tint | `--muted` | `--enemy-surface` | 6.11 | 4.5 |
| You chip text | `--text` | `--accent-surface` #34322e | 10.30 | 4.5 |
| Level badge | `--text` | `--ground` #141414 | 14.84 | 4.5 |
| Item fallback text | `--text-2` | `--raised` #272625 | 8.72 | 4.5 |
| Radiant accent, bar fill | `--ally` #7fb0e6 | `--surface` | 7.51 | 3.0 |
| Dire accent, bar fill | `--enemy` #f0914f | `--surface` | 7.20 | 3.0 |
| Bar fill against track | `--ally` / `--enemy` | `--line` #3b3936 | 5.07 / 4.86 | 3.0 |
| Filled item border | `--line-strong` #8f897e | `--surface` | 4.91 | 3.0 |
| Dashed "no data" border | `--stale` #7a756c | `--surface` | 3.72 | 3.0 (never text) |
| Focus ring | `--accent` #ede6d8 | `--surface` / `--ground` | 13.72 / 14.84 | 3.0 |

Rejected pair: `--muted` on `--accent-surface` is 4.87, too close to the limit at 12 px. The own card
therefore keeps the `--surface` ground and is marked by border and chip only.

Team tint: R1 background is `linear-gradient(90deg, var(--pg-tint) 0, var(--surface) 55%)`, where
`--pg-tint` is `--ally-surface` (Radiant) or `--enemy-surface` (Dire). Team is never colour-only: column
position, the list `aria-label` and the card label carry it too.

New custom properties (sizes and aliases only; no new colour values), scoped to `.live-postgame-final-card`:
`--pg-portrait: 44px`, `--pg-item-h: 24px`, `--pg-nw-w: 96px`, `--pg-tint`, `--pg-nw-ratio` (0-1, set inline).

### Item "rarity" feel

There is no item tier data in the repo, so the default uses only what the model knows:

| Well state | Source condition | Treatment |
| --- | --- | --- |
| Filled | `items[i]` is an id | icon, 1 px `--line-strong` border, 1 px inset `--ground` ring, radius 3 |
| Filled, icon failed | `dotaIcon` returns null or the image errors | `--raised` ground, 3-letter abbreviation, same border |
| No item recorded | `items` is an array and `i >= items.length` | 1 px `--line-subtle` border, empty, no glyph |
| Items unknown | `items === null` in a FULL or OWN card | one dashed well 213 x 24 with the text "Items unknown"; six dashes are not drawn |

Optional tier styling. DATA DECISION FOR THE OWNER: add a small static map (suggested
`apps/desktop/src/deck/itemTier.ts`, item id to tier 1-4, hand-curated, versioned with the patch). Without an
entry an item gets no tier styling; a tier is never guessed from the name or from price.
Tiers use the Bone ramp, not a rainbow, plus a pip count so the cue is not colour-only:
tier 1 `--line-strong`, tier 2 `--text-2`, tier 3 `--text`, tier 4 `--text` 2 px; 1-4 pips of 3 px in the top-left corner.

## 6. States

`dataState` is the new field (`"final" | "needs_replay"`). Derived flags: `own`, `heroId === null`, any null value.

| State | Condition | What is drawn |
| --- | --- | --- |
| FULL | `final`, every value known | full layout, bar shown |
| OWN | `own === true` (any data state) | FULL layout + 1 px `--accent` border on all sides, "You" chip, left accent stays the team colour |
| NEEDS_REPLAY | `needs_replay` | compact layout: identity, "Needs replay" chip, one message line; hatched ground, dashed `--stale` border, left accent at 45 % opacity |
| UNKNOWN-HERO | `heroId === null` | "?" placeholder portrait with dashed border, name "Unknown hero", meta "Slot N"; combines with FULL or NEEDS_REPLAY |
| PARTIAL | `final`, one or more values null | full layout; each missing value is "—" in `--muted` with accessible name "unknown"; rules below |

Partial rules: level null: badge shows "—" with a dashed border. K, D or A null: that part alone is "—".
Items null: the "Items unknown" well. Net worth null: value text "Unknown", bar removed, reason in the tooltip
and in the accessible label (the own hero's GSI record often has no net worth, so OWN is commonly partial).
Net-worth bar: width = value / max(net worth of all shown cards of both teams with a value). The bar is drawn
only when at least two cards have a value; with one value there is nothing to compare, and the tooltip says so.
The card with the maximum gets `is-nw-leader` (a 2 px `--text` end cap on the bar).
The state never implies loading: no skeleton shimmer, no spinner, no placeholder numbers.

## 7. Interaction

- Focus: each card is one tab stop (`tabindex="0"` on the `li`). DOM order is Radiant 1-5, centre summary,
  Dire 1-5. Item wells are not tab stops (60 extra stops); their content is in the card detail tip.
- Focus ring: `outline: var(--focus-ring); outline-offset: -3px` (3 px Bone, drawn inside because the list
  clips overflow). The own card's border and the focus ring differ by width (1 px against 3 px).
- Detail tip on hover or focus of a card: hero name, team, slot, level; K, D, A with full words; LH, DN, GPM,
  XPM, net worth with full Thai labels; the six item names in slot order; the bar explanation; for NEEDS_REPLAY
  the two-sentence explanation. Unknown values are written as the word "unknown", never left blank.
- Item hover: item name (`displayItemName`, fallback: id without `item_`, underscores to spaces), "Slot N",
  tier label only when the tier map exists.
- Tip behaviour (WCAG 1.4.13): stays while the pointer is on it, Escape closes it, it does not time out.
  It opens toward the centre (Radiant: right, Dire: left). The list has `overflow: hidden`, so the tip needs a
  top-layer element (Popover API or a portal); native `title` is not enough for keyboard users.
- Accessible names. Card: `{team} · {hero} · {level} · K {k} D {d} A {a} · net worth {nw} · {state}`.
  Values use real text with a visually hidden "unknown" beside each "—". The bar is `aria-hidden`; its
  meaning is in the net-worth text ("82 % of the highest shown").
- Reduced motion: the only proposed motion is the bar width growing once (240 ms, `--ease-out`) and the tip
  fade (140 ms). Under `prefers-reduced-motion: reduce` both are instant. Nothing loops.

## 8. Thai copy (Thai first; English equivalent)

| Key | th | en |
| --- | --- | --- |
| Own chip | คุณ | You |
| Meta line | ค่าสุดท้าย | Final |
| Level (label for badge) | เลเวล {n} | Level {n} |
| Level unknown | ไม่ทราบเลเวล | Level unknown |
| KDA caption | คิล / ตาย / ช่วย | K / D / A |
| LH / DN (visible short form, both locales) | LH / DN | LH / DN |
| LH / DN (tip, label) | ครีป / ปฏิเสธ | Last hits / Denies |
| GPM (tip) | ทองต่อนาที | Gold per minute |
| XPM (tip) | ค่าประสบการณ์ต่อนาที | Experience per minute |
| Net worth | มูลค่าสุทธิ | Net worth |
| Net worth, short (narrow cards) | มูลค่า | NW |
| Unknown value (visible) | — | — |
| Unknown value (accessible) | ไม่ทราบ | unknown |
| Net worth missing (visible) | ไม่ทราบ | Unknown |
| Net worth missing (tip) | ไม่มีค่ามูลค่าสุทธิของฮีโร่นี้ จึงไม่แสดงแถบเปรียบเทียบ | No net worth value for this hero, so the comparison bar is hidden. |
| Bar meaning (tip) | {p}% ของมูลค่าสุทธิสูงสุดในการ์ดที่แสดง | {p}% of the highest net worth among the cards shown |
| Bar leader (tip) | สูงสุดในการ์ดที่มีข้อมูล | Highest among cards with data |
| Bar hidden, single value (tip) | มีค่าเดียว จึงยังเทียบไม่ได้ | Only one value is known, so there is nothing to compare yet. |
| Needs-replay chip | รอรีเพลย์ | Needs replay |
| Needs-replay message | ค่าสุดท้ายของฮีโร่นี้มาจากรีเพลย์เท่านั้น | Final values for this hero come only from the replay. |
| Needs-replay tip, line 2 | แยกรีเพลย์ของแมตช์นี้เพื่อดูค่า | Parse this match's replay to see them. |
| Unknown hero | ไม่ทราบฮีโร่ | Unknown hero |
| Slot | ช่อง {n} | Slot {n} |
| Items group label | ไอเท็มสุดท้าย | Final items |
| Items unknown | ไม่ทราบไอเท็ม | Items unknown |
| Well without item (accessible) | ช่อง {n}: ไม่มีไอเท็มในข้อมูล | Slot {n}: no item recorded |
| Item tip | {item} · ช่อง {n} | {item} · Slot {n} |

Thai strings must not be truncated mid-cluster: the name uses `text-overflow: ellipsis` on one line; the
message line may wrap to two lines (line-height 1.5).

## 9. Responsive behaviour

Use container queries on the card (`container-type: size` on the `li`), not viewport queries.

| Card width | Changes |
| --- | --- |
| >= 320 px | full spec |
| 260-319 px | portrait 36; KDA 16 px, caption hidden (kept in the label); wells 27 x 20; GPM and XPM merge to "GPM/XPM 540/864"; net-worth block 80 px with the short label |
| < 260 px | portrait 32; KDA 14 px bold; R2 stats removed (still in the tip); wells 24 x 17; net worth value 14 px, no label (label in the tip) |

| Card height | Changes |
| --- | --- |
| < 100 px | R2 stats removed first |
| < 84 px | meta line and KDA caption removed; wells 20 px high |

Text never goes below 12 px; content is removed to the tip instead of shrinking. NEEDS_REPLAY: below 260 px
the message line is removed and the chip alone carries the state (the tip keeps both sentences).

## 10. Risks and open questions for the owner

1. Item tier map (section 5): approve a hand-curated static map, or ship the fill-state feel only?
2. "No item recorded": the model drops null and invalid ids (`flatMap`), so a short `items` array cannot tell
   "empty slot" from "id not parsed". The copy says "no item recorded", not "empty". Should the model keep
   slot positions (`(string | null)[]` of length 6) so a real empty slot can be named?
3. Own-hero net worth is often null from GSI. The card says "Unknown"; the centre summary says
   "after replay parse". Should the card reuse that reason text (needs `netWorthReason` per card)?
4. Alternative NEEDS_REPLAY layout: collapse those rows to 56 px and show one explanation per column. It was
   not chosen because rows would move when the replay arrives and the two columns would stop lining up.
5. Slot number in "Slot N": confirm whether `card.slot` is 0-based before display (show N + 1 if so).
6. The detail tip needs a top-layer mechanism; confirm that the Popover API is acceptable in the Tauri webview.
7. `--focus-ring` is 3 px in the tokens while `live.css` uses a 2 px ring for buttons; this brief uses the token.
8. The gradient tint and the bar animation are taste items (DEC-VISUALS); remove both without loss of meaning.
9. Existing hooks to keep: `data-testid="post-game-final-card-{team}-{slot}"`, `data-slot`, and the 12 px floor
   asserted by `apps/desktop/tests/shell-css.test.ts`.
