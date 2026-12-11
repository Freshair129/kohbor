# Post-game final hero cards — wireframes

Status: design proposal (agent-authored, not owner-approved). Read `DESIGN-BRIEF.md` first.
All sizes are CSS px at the 1300 x 725 window. ASCII drawings are not to scale; the numbers are the spec.
The sample values below are layout placeholders only. They are not fixtures and must not be shipped as data.

## 1. Card anatomy (340 x 115)

```
 4   8                                                                    8  1
+--+----------------------------------------------------------------------+-+   -- border 1
|  |                                                    padding-top 6     | |
|A | +------+  Name 14/19 600 ......... [You]        12 / 3 / 18          | |  R1  44
|C | | PORT |  meta 12/16 muted                      K / D / A  (caption) | |
|C | | 44x44|                                        18/22 mono 700       | |
|E | +---(Lv)                                                             | |
|N |                                              gap 4                   | |
|T | LH/DN 291/1   GPM 540   XPM 864        |          Net worth 12/18    | |  R2  18
|  |                                  gap 4 |                             | |
|4 | [it][it][it][it][it][it]               |             24,310 16/24    | |  R3  24
|  |  6 x (33x24), gap 3 = 213              |  96 wide, right-aligned     | |
|  |                                              gap 4                   | |
|  | ==========================================--------------------       | |  bar 4
|  |                                                    padding-bottom 5  | |
+--+----------------------------------------------------------------------+-+   -- border 1
     <------------------------ content 319 ------------------------------>
```

Vertical sum: 1 + 6 + 44 + 4 + 18 + 4 + 24 + 4 + 4 + 5 + 1 = 115.
Horizontal sum: 4 (accent) + 8 + 319 + 8 + 1 = 340.
R1 columns: 44 | gap 8 | name block (min 96) | gap 8 | KDA block (max 120).
Lower block columns: 215 (stats over items) | gap 8 | 96 (net worth, spans R2 + R3 = 46 high).
Level badge: 20 x 20 circle, centre at the portrait's bottom-right corner minus 6 px, 1 px `--c` border.

## 2. State: FULL

```
+==+----------------------------------------------------------------------+
|R | +------+  Bristleback                            7 / 7 / 25          |
|A | |      |  Final                                  K / D / A           |
|D | |    (26)                                                            |
|  | LH/DN 291/1   GPM 540   XPM 864                      Net worth       |
|  | [##][##][##][##][##][##]                               24,310        |
|  | ================================================------------         |
+==+----------------------------------------------------------------------+
```

- Left accent `--ally` (Radiant) or `--enemy` (Dire); R1 tinted with the team surface, fading to `--surface`.
- Bar: fill width = net worth / highest net worth among shown cards with a value. Leader has a 2 px end cap.

## 3. State: OWN

```
+==+======================================================================+   1 px --accent border, all sides
|R | +------+  Bristleback  [You]                     7 / 7 / 25          |
|A | |      |  Final                                  K / D / A           |
|D | |    (26)                                                            |
|  | LH/DN 291/1   GPM 540   XPM 864                      Net worth       |
|  | [##][##][##][##][##][##]                              Unknown        |
|  |                                        (no bar: net worth is null)   |
+==+======================================================================+
```

- "You" chip: 18 px high, padding 0 6 px, radius 999, 1 px `--accent` border, `--accent-surface` ground.
- The drawing shows the common case: GSI gives no net worth, so the value reads "Unknown" and the bar is absent.
  The tip says why. With a net-worth value the OWN card looks like FULL plus border and chip.
- Ground stays `--surface` (see the rejected contrast pair in the brief).

## 4. State: NEEDS_REPLAY (compact, same 340 x 115 cell)

```
+--+- - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +   dashed 1 px --stale
|r |/ / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / |   hatch (--hatch, 45 deg)
|a | +------+  Lion                                   ( Needs replay )    |   R1  44
|d | | PORT |  Final values for this hero come only from the replay.      |   message 12/18, may wrap to 2
|  | +------+                                                             |
|  |/ / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / |
+--+- - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +
```

- Content block = R1 (44) + gap 4 + message (18 or 36); it is centred vertically in the 102 px content box.
- The message starts at the name column (x = 52 from the content edge) and spans to the right edge.
- Chip: 12 px 600, `--text-2`, 1 px `--stale` dashed border, glyph "◌" before the words, radius 6.
- Left accent keeps the team colour at 45 % opacity. Portrait is the drafted hero at full opacity (the identity
  is real); no level badge, no KDA, no stats, no item wells, no bar, and no dashes.
- Not a warning: no `--warning` and no `--critical` anywhere in this state.

## 5. State: UNKNOWN-HERO

With values (rare) it uses the FULL layout; shown here combined with NEEDS_REPLAY, the usual case.

```
+--+- - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +
|d |/ / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / |
|i | +- - - +  Unknown hero                           ( Needs replay )    |
|r | |  ?   |  Slot 3                                                     |
|e | +- - - +  Final values for this hero come only from the replay.      |
|  |/ / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / / |
+--+- - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +
```

- Placeholder portrait: 44 x 44, `--ground`, dashed 1 px `--stale`, "?" 18 px 600 `--muted` (decorative,
  `aria-hidden`; the name carries the meaning).
- Name in `--text-2`; meta line shows "Slot N" so the card still has an identity of its own.

## 6. State: PARTIAL (some values null)

```
+==+----------------------------------------------------------------------+
|D | +------+  Zeus                                  12 / — / 9           |   "—" is --muted; SR reads "unknown"
|I | |      |  Final                                  K / D / A           |
|R | |    (—)                                                             |   badge: dashed border, "—"
|  | LH/DN 180/—   GPM 512   XPM —                        Net worth       |
|  | [ - - - - -  Items unknown  - - - - - ]                19,870        |   one dashed well 213 x 24
|  | ======================================----------------------         |
+==+----------------------------------------------------------------------+
```

Item wells when `items` is a shorter array (for example 4 ids):

```
 [##][##][abc][##][  ][  ]      ## icon   abc text fallback (icon failed)   blank = no item recorded
```

## 7. Full screen, replay not parsed yet (1300 x 725)

```
+----------------------------------------------------------------------------------------------------------+
| DOTA 2  Live     (status chips ...)                                    (actions ...)                      |  ~80
+--------------------------+--------------------------------------------+--------------------------------+
| RADIANT  340             |  CENTRE SUMMARY  ~545                      | DIRE  340                      |
| +----------------------+ | +----------------------------------------+ | +- - - - - - - - - - - - - - + |
| | OWN   Bristleback You| | | Win      47:29     Radiant 52 : 34 Dire| | | NEEDS_REPLAY   Lion         | | 115
| | 7/7/25  items  nw —  | | +----------------------------------------+ | | Final values come only ...  | |
| +----------------------+ | | own hero overview, items, tabs         | | +- - - - - - - - - - - - - - + |  gap 4
| +- - - - - - - - - - - + | |                                        | | +- - - - - - - - - - - - - - + |
| | NEEDS_REPLAY  Crystal| | | computed stats                         | | | NEEDS_REPLAY   Zeus         | | 115
| | Final values come ...| | |                                        | | |                             | |
| +- - - - - - - - - - - + | |                                        | | +- - - - - - - - - - - - - - + |
| +- - - - - - - - - - - + | |                                        | | +- - - - - - - - - - - - - - + |
| | NEEDS_REPLAY  Sven   | | |                                        | | | NEEDS_REPLAY   Unknown hero | | 115
| +- - - - - - - - - - - + | | +------------------------------------+ | | | Slot 3                      | |
| +- - - - - - - - - - - + | | | Not parsed yet. Replay action here | | | +- - - - - - - - - - - - - - + |
| | NEEDS_REPLAY  Lina   | | | +------------------------------------+ | | +- - - - - - - - - - - - - - + |
| +- - - - - - - - - - - + | |                                        | | | NEEDS_REPLAY   Pudge        | | 115
| +- - - - - - - - - - - + | |                                        | | +- - - - - - - - - - - - - - + |
| | NEEDS_REPLAY  Tiny   | | |                                        | | +- - - - - - - - - - - - - - + |
| +- - - - - - - - - - - + | +----------------------------------------+ | | NEEDS_REPLAY   Axe          | | 115
+--------------------------+--------------------------------------------+ +- - - - - - - - - - - - - - + |
  column height 590 = 5 x 115 + 4 x 4 (rounded)                          +--------------------------------+
```

The one action that resolves the waiting state stays in the centre summary. The cards explain, they do not
duplicate the button.

## 8. Full screen, replay parsed

```
| RADIANT                  |  CENTRE SUMMARY                            | DIRE                           |
| +======================+ |                                            | +----------------------------+ |
| | OWN  Bristleback  You| |                                            | | FULL  Lion                 | |
| | 7/7/25      24,310   | |                                            | | 4/11/19          14,020    | |
| | [6 items] ========-- | |                                            | | [6 items] =====-------     | |
| +======================+ |                                            | +----------------------------+ |
| | FULL  Crystal Maiden | |                                            | | FULL  Zeus    (leader cap) | |
| | 3/9/28      11,450   | |                                            | | 15/6/12          29,600    | |
| | [6 items] ====------ | |                                            | | [6 items] ==============|  | |
| +----------------------+ |                                            | +----------------------------+ |
|  ... 3 more              |                                            |  ... 3 more (one may be PARTIAL)|
```

Tab order: Radiant card 1 to 5, the centre summary's own controls, Dire card 1 to 5.
The detail tip opens to the right of a Radiant card and to the left of a Dire card, over the centre summary.

## 9. Focus and tip

```
+==+----------------------------------------------------------------------+
|R |##################################################################### |   outline 3 px --accent,
|A |#  card content                                                     # |   outline-offset -3 px
|D |##################################################################### |
+==+----------------------------------------------------------------------+ +----------------------------+
                                                                            | Bristleback · Radiant      |
                                                                            | Slot 1 · Level 26          |
                                                                            | Kills 7  Deaths 7  Assists 25
                                                                            | Last hits 291  Denies 1    |
                                                                            | GPM 540  XPM 864           |
                                                                            | Net worth: unknown (why)   |
                                                                            | Items: name, name, ...     |
                                                                            +----------------------------+
```

Tip: max width 280 px, padding 8 px 10 px, `--raised` ground, 1 px `--line-strong` border, radius 8,
13 px / 1.5 text (Thai), numerals mono. Top layer (Popover API or portal); gap 6 px from the card.

## 10. Implementation checklist (element to class)

Existing classes are kept; new ones are marked NEW. All are prefixed `.live-postgame-final-card`.

| # | Element | Class | Notes |
| --- | --- | --- | --- |
| 1 | List | `-list` (existing) | keep 5 equal rows, gap 4 px |
| 2 | Card `li` | (base, existing) | grid; `container-type: size`; `tabindex="0"`; `data-state="final\|needs_replay"` |
| 3 | Team modifier | `.is-radiant` / `.is-dire` (existing) | sets `--c` and `--pg-tint` |
| 4 | Own modifier | `.is-own` (existing) | 1 px `--accent` border; replaces the current inset ally shadow |
| 5 | Unknown hero | `.is-unknown` (existing) | dashed `--stale` border, placeholder portrait |
| 6 | Needs replay | `.is-needs-replay` NEW | compact layout, hatch, dashed border, accent 45 % |
| 7 | Partial | `.is-partial` NEW | hook only (tests, tip text); no visual change by itself |
| 8 | Net-worth leader | `.is-nw-leader` NEW | bar end cap |
| 9 | R1 wrapper | `-heading` (existing) | 44 px row, team tint gradient |
| 10 | Portrait wrapper | `-portrait` NEW | 44 x 44, `position: relative` for the badge |
| 11 | Level badge | `-level` (existing, restyled) | 20 px circle; `.is-unknown-value` when null |
| 12 | Name | `-name` NEW | replaces the bare `strong` selector |
| 13 | Own chip | `-you` (existing, restyled) | Bone, not ally blue |
| 14 | Meta line | `-meta` NEW | "Final" or "Slot N"; replaces the bare `small` selector |
| 15 | State chip | `-state` NEW | "Needs replay" |
| 16 | KDA block | `-kda` NEW | `-kda-value`, `-kda-sep`, `-kda-caption` NEW |
| 17 | Stats row | `-stats` (existing) | one line; each pair `-stat` NEW (`dt` label, `dd` value) |
| 18 | Unknown value | `-unknown` NEW | wraps "—"; contains a visually hidden "unknown" |
| 19 | Items group | `-items` (existing) | `role="list"`, group label "Final items" |
| 20 | Item well | `-item` NEW | 33 x 24; replaces the bare `span` selector |
| 21 | Well states | `-item.is-empty`, `-item.is-fallback` NEW | no item recorded; text abbreviation |
| 22 | Tier (optional) | `-item.is-tier-1` to `.is-tier-4`, `-item-pips` NEW | only if the owner approves the tier map |
| 23 | Items unknown | `-items-unknown` NEW | single dashed well with text |
| 24 | Net-worth block | `-networth` NEW | `-networth-label`, `-networth-value` NEW |
| 25 | Net-worth bar | `-networth-bar`, `-networth-fill` NEW | `aria-hidden`; width from `--pg-nw-ratio`; not rendered when hidden |
| 26 | Message line | `-message` NEW | NEEDS_REPLAY sentence |
| 27 | Detail tip | `-tip` NEW | top layer; `.is-toward-right` / `.is-toward-left` |

Behaviour checklist:

- [ ] No value element is rendered in NEEDS_REPLAY (no dashes in the DOM for that state).
- [ ] Every visible "—" has an accessible "unknown" (Thai: "ไม่ทราบ").
- [ ] Bar ratio uses the maximum over all shown cards of both teams with a value; no bar for a null value
      or when fewer than two cards have a value.
- [ ] `items === null` renders `-items-unknown`; a shorter array renders `-item.is-empty` for the rest.
- [ ] Icon failure (null from `dotaIcon` or image `error`) switches the well to `.is-fallback`.
- [ ] Focus ring visible on all ten cards; Escape closes the tip; the tip stays open while hovered.
- [ ] `prefers-reduced-motion: reduce` removes the bar and tip transitions.
- [ ] No text below 12 px at any container size; content moves to the tip instead.
- [ ] `data-testid`, `data-slot` and the list `aria-label` are unchanged.
- [ ] No fixture or default number appears in a card whose value is null.
