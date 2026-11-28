# Analytics layout implementation notes

**Decision:** DEC-ANALYTICS-LAYOUT, approved by the product owner on 2026-11-25. The detailed visual and interaction source remains `F:\kohbor-coord\design\analytics-layout-20261125\DESIGN.md`; its `prototype.html` is a visual reference, not application evidence.

## Implemented wiring

The renderer uses the pane model and controls, square-map/timeline composition, shell-header toolbar, Replay/Analytics stat icons, the shared hero-card display preference, replay status tray, selection actions and compact card density. The layout decision is recorded in `docs/governance/DECISION-LOG.md`.

Replay status rendering consumes `heroes[].mods_long` and `heroes[].mod_stacks` from schema 3.2. It shows permanent effects with `∞`, active aura intervals, positive stack counts and a readable unit/team source; `subtle` modifiers are hidden. Permanent buffs occupy the left end of the tray. Icon resolution uses only local icons and retains its category glyph fallback. Schema 3.0 and 3.1 bundles keep an ⓘ note that the replay needs a re-parse with the new engine. The engine spec also records that short tower and fountain auras of 90 seconds or less can be absent from both modifier lists.

Live own and compact cards read the same preference from `apps/desktop/src/shared/heroCardDisplay.mjs`. They refresh from `HERO_CARD_DISPLAY_EVENT` and cross-window `storage` events, omit unchecked stat cells and status placeholders, and suppress derived regeneration labels when that group is unchecked. Existing 12 px Live text and field-card sizing rules remain in `heroCard.css`; the CSS stat grid reflows the cells that remain. Live still has no admitted status producer, so its status group controls only the existing placeholder row.

The setting remains presentation-only. `HeroCardDisplaySettings` and `HeroCardDisplayControls` own the shared Settings and Analytics surfaces; no separate Live copy of the thirteen booleans is maintained.

## Evidence boundary

Pure model tests cover the five target window sizes and map-side calculations, size-class storage/reset, toolbar collapse order, checkbox reflow, modifier priority/overflow, quote composition and compact density. Source and Node fixture checks do not prove rendered geometry or Windows native behavior. Those acceptance checks remain separate and are not implied by this wiring.

## OpenDota hero benchmarks

The Analytics compare tab's optional all-rank hero benchmark behavior, consent, ID mapping fallback, request budget, cache and synthetic evidence boundary are documented in [HERO-BENCHMARKS](HERO-BENCHMARKS.md).

## Post-match match summary

The summary tab combines the match header, two five-player hero-card strips, the existing advantage and lane views, destroyed-building map/list, team scoreboards, grouped draft, teamfights and remaining objective tracks. Its view model reads the local knowledge digest as-is: K/D/NW/LH/DN, GPM/XPM, hero damage, purchase timings, final inventory, lanes and result provenance stay attached to their source fields. Assists stay unknown with the digest reason; totals are shown only when five observed heroes have known values. Final-item minutes are matched by item ID and omitted when no purchase time is recorded.

Destroyed-building markers use the local replay map calibration and bundled map icon; if either is unavailable or a position cannot be mapped, the page shows the loss list with the reason. No replay fields are added to provider context. The page uses the existing Command Deck tokens and a 12 px minimum for its text. Node fixture checks are synthetic; renderer and Windows native acceptance remain separate.

## Analytics jungle map (UI-024)

`JungleMapTab.tsx` renders the Replay/????? Analytics tab using Command Deck tokens and the local 7.42 map asset. `jungleMapModel.mjs` owns pure gold, chance, zone, route and own-replay calculations; `jungleMap.css` constrains the tab to the Analytics viewport and keeps scrolling inside the information pane. Localized interface copy lives in `apps/desktop/src/copy.ts`.

`apps/desktop/src/assets/replay-packs/7.42/jungle-data.json` is the single source for 7.42 camp coordinates, size and zone plus unit bounties and side/size creep groups. Every data entry carries source labels. The renderer reads the file directly and the Rust `reference_camps_742` table parses the same file with `include_str!`, so camp positions have one home. Group-selection chance remains labelled as an assumption. The five owner-listed discrepancies retain both totals and a ?????????? mark; Dark Troll states that skeleton gold is excluded. No host command was added, so `ANALYTICS-HOST-API.md` needs no change.

Schema 3.3 remains restricted to verified replay-library admission; the new own-route projection requires a ready, hash-linked bundle and the library's verified own-hero identity. The route panel uses the replay's camp coordinates and the existing nearest-camp rule, counts rows it cannot place, and never substitutes a manually selected hero. Saved routes use local storage behind try/catch and are capped at 20 named entries. No network request is made.

Source and synthetic checks cover model math, bundle admission and data integrity. They do not establish rendered layout at 1366?768 or 1920?1080, Windows-native behavior, or live-match correctness; those remain native acceptance work.
