---
title: "Analytics layout implementation notes"
doc_id: "DESIGN-IMPLEMENTATION"
status: draft
version: "0.1.0"
updated: "2026-11-29"
owner_role: "Engineering lead (ui-overlay)"
approval_status: "not_approved"
authority: "Implementation notes for the Analytics layout under DEC-ANALYTICS-LAYOUT (owner approved 2026-11-25); elaborates UI-021 and UI-023 to UI-026. The decision and the requirement registry govern; the notes themselves are not owner reviewed."
---

# Analytics layout implementation notes

**Placement update (DEC-ANALYTICS-PARITY-20261211, 2026-12-11):** the workspace these notes describe is now the Playback tab of the match page governed by UI-029; the section frame is UI-028. The pane model, hero-card setting and status tray described here are unchanged. The summary notes below describe content that moves to the Overview, Scoreboard, Graphs, Log and Focus tabs (UI-023, UI-030 to UI-033); until those tabs are built the code stays as described.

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

The summary tab combines the match header, two five-player hero-card strips, the existing advantage and lane views, destroyed-building map/list, team scoreboards, grouped draft, teamfights and remaining objective tracks. Its view model reads the local knowledge digest as-is: K/D/NW/LH/DN, GPM/XPM, hero damage, purchase timings, final inventory, lanes and result provenance stay attached to their source fields. Assists stay unknown with the digest reason; totals are shown only when five observed heroes have known values. Final-item minutes are matched by item ID and omitted when no purchase time is recorded. Phase 1 and 2a (merged 2026-12-05, PRs #149-#152) add, in the full summary tab only (not the compact post-game view): a hero selector with net-worth, level and experience lines from `heroes[].series_per_min` (a missing minute breaks the line and the tooltip gives the reason), a killer-by-victim matrix from digest deaths (non-hero killers in an “อื่น ๆ” row, killers without identity in a separate unknown row), and a death-loss column on each scoreboard row (sum of death `gold_lost`; unknown when any death lacks it). Digests cached before these changes lack the new fields and show unknown with a reason. Evidence is source and synthetic only; native rendering and a real replay digest have not been run.

Destroyed-building markers use the local replay map calibration and bundled map icon; if either is unavailable or a position cannot be mapped, the page shows the loss list with the reason. No replay fields are added to provider context. The page uses the existing Command Deck tokens and a 12 px minimum for its text. Node fixture checks are synthetic; renderer and Windows native acceptance remain separate.

## Analytics replay jungle section (UI-024)

`ReplayJungleSection.tsx` presents replay-derived observed neutral gold by camp and the own hero's camp order inside an open replay. Planning views have moved to the separate Game Data module. The replay section retains the verified replay-library and schema-3.3 rules, counts rows it cannot place, and does not substitute a manually selected hero. It reads patch camp coordinates and zones from `apps/desktop/src/assets/game-data/7.42/rules.json`; `apps/desktop/src-tauri/src/analytics/jungle_zones.rs` includes the same file. The replay section makes no network request.

## Game Data module (UI-025, UI-026)

`GameDataPage.tsx` adds the left-rail module and remembered Jungle/Lane sub-navigation. `game_data_snapshot` reads requested units from the local install and returns build/source hashes, stats, ability values and Thai/English localized text. `creep_portrait` loads only from the local game package and returns an in-memory image response. The bundled `apps/desktop/src/assets/game-data/7.42/rules.json` contains patch-versioned rules and numeric fallbacks; it does not contain Valve artwork or localized text.

`JunglePage.tsx`, `CreepPanel.tsx` and `CreepCard.tsx` provide the planning map, sourced group and gold details, search and unit stats. Tooltip creep names use the game's localized names, and the compact creep card stays visible at the bottom of the tooltip. `LanePage.tsx` shows wave composition, gold and XP, lane gold per minute and lane creep cards; those cards omit the camp list. The 1920×1080 Jungle workspace uses three columns.

The Node and TypeScript checks exercise synthetic fixtures. The lead's browser preview uses a synthetic mock and is not native evidence. The owner's native check on the real install is pending; no native PASS is recorded.
