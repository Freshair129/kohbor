---
title: "Minimap rune and Roshan overlay note"
doc_id: "MINIMAP-RUNE-ROSHAN-OVERLAY"
status: draft
version: "0.1.0"
updated: "2026-12-08"
owner_role: "Engineering lead (ui-overlay)"
approval_status: "owner_approved_in_chat_2026-12-03_asset_rights_review_still_required"
authority: "UI-018 implementation note (rune and Roshan minimap marks) under DEC-ROSHAN-PIT-SWITCH-20261125; timing comes from the ALERT-008 read model. It adds no timing table, data source or requirement; asset rights stay with the owner."
---

# Minimap rune and Roshan overlay note

Date: 2026-11-25  
Scope: UI-018 implementation note for the owner brief RN.

## Rune marks

The pinned minimap uses the installed game's timer icons for bounty, wisdom, lotus, and generic power runes. Before the scheduled game-clock occurrence, the icon is dimmed and grayscale with a compact counter. The counter uses rounded-up whole minutes from 60 seconds (`2m`, at most two characters) and two-digit seconds below 60 (`59` through `01`). At the scheduled spawn and during the existing three-second observed spawn window, the icon is full colour with no counter. Rune names are available only in the tooltip and accessible label. Timers remain sourced from the ALERT-008 read model; this renderer adds no timing table.

An icon that is absent or fails to load uses the existing neutral dot mark. All four requested images were found in the installed VPK. Their per-file source paths, sizes, hashes, dimensions, and decoder record are in `apps/desktop/src/assets/dota/6993/runes/provenance.json`. The destination directory label is 6993, but the read-only installed game reports Steam build ID 26908863 and ClientVersion 6996; the provenance preserves that mismatch rather than attributing the files to build 6993. These are Valve game assets. Rights review remains required before public release.

Rune positions come from ten local replay bundles tagged 7.42 (schema 3.2 / 3.3, engine 0.4.2 / 0.5.0; per-bundle Dota builds 6996 x1, 6997 x2, 6998 x1, 6999 x6), projected through the official 7.42 overview calibration (`resource/overviews/dota.txt` `pos_x -9472`, `pos_y 9472`, `scale 18.5`; record `dota-overview-1024-patch-7.42-build-6997`: `px = (x + 9472) / 18.5`, `py = (9472 - y) / 18.5` on 1024 px; see `apps/desktop/src/assets/replay-packs/7.42/provenance.json` `map_asset.calibration`). Terrain registration and the AC-5 transform measurement are recorded for the 1920x1080 p1080-default-v3 280 px crop (median 0.613 px, maximum 1.141 px). The active record has map_build=null, so it does not yet qualify UI-027 under the per-map-build rule; binding remains open. This result does not measure rune-point accuracy or other profiles (UI-027 AC-5). Selection is unchanged: bounty pickups within the first second (10 bundles x 4 spots, all `picked_up`) and power-rune events from 6:00 (223, all outcomes: picked up, bottled, not taken, still present); every selected event sits on the same four world positions in all ten bundles, so only the projection moved relative to the earlier 7.41f set (-2.0 to +10.6 px in x and -16.2 to +28.8 px in y on 1024 px). The single `gameBuild` field stays null because the bundles span four builds. When the timing rule patch differs from the position patch, the existing dashed position marker remains and the tooltip identifies both sources.

The existing replay-derived coordinate set contains bounty and power-rune positions only. The ten 7.42 bundles have no wisdom-rune or lotus position events (rune types seen: Bounty, Water, and the eight power types), so those two icons are exported but omitted from the map until their positions have a source.

## Roshan pit switch

The Roshan rule is derived from ten local 7.42 replay bundles (schema 3.2 for three, 3.3 for seven; engine 0.4.2 / 0.5.0; builds 6996-6999). Roshan follows the regular 300 s game-clock day/night cycle (day starts at 0, then day/night alternate every 300 seconds) and does not react to a forced night (Night Stalker). Eight bundles show only that cycle in `match.meta.daynight`; two contain extra night edges that lasted 10 s (one bundle) and 30 s (the other), and Roshan ignored them. Those bundles are included because every transition still lies within 0.75 seconds of a regular edge. Each clustered `world.json` Roshan (`k: "rosh"`) transition is joined to its phase. The earlier 7.41f measurement (three bundles, n=8) found the same rule; this re-measurement replaces it.

**Measured rule (patch 7.42, n=55 transitions from 10 replays):** pit X, near `(-3192, 2392)`, is used by day; pit Y, near `(2864, -2768)`, is used by night. Pit X remains active through the early day/night changes. The first observed move is at 900.36–900.81 seconds in every bundle, so the rule activates at 15:00; after activation, Roshan moves when the day/night phase changes. First-exit timing relative to the nearest phase edge has a median offset of +0.49 seconds and range -0.73 to +0.75 seconds; the -0.73 s minimum comes from one bundle whose day edge was delayed to 3601.5 s, so the switch started +0.77 s after the regular 3600 s clock time. The 55 first-exit-to-last-arrival durations have a median of 28.97 seconds and range 26.83 to 30.99 seconds; no excursion outlier was seen. The eight clean-cycle bundles alone (39 transitions) give +0.53 s / 28.65 s. The direction-to-phase mapping is consistent across all 55 transitions: X→Y at night and Y→X by day. Tracks that end outside both pit circles (Roshan killed away from a pit, five track ends in four bundles, one of them mid-walk) contribute no transition.

**Method:** use `world.qu` (8 world units per position delta); cumulatively sum `p[0]`, `p[1]`, and `p[2]` from track `t0` (time deltas are half-seconds), then decode positions. For each complete track, find the first exit from the 100-world-unit circle around the source endpoint and the last arrival into the same-radius destination circle, linearly interpolating both crossings. Join the switch start to the nearest `meta.daynight` edge, allowing up to 20 seconds. Samples are sparse while Roshan stands still, so a crossing may be interpolated across a gap of up to 7 seconds. Match IDs are not retained here or in the constants. The pooled numbers reproduce with `python tools/roshan_pit_rule.py <replay library dir>` (read-only; prints an aggregate summary without match ids). The constants and source description are in `apps/desktop/src/live/objectiveCountdownModel.ts`; the pit coordinates are projected with the same official 7.42 overview calibration as the rune positions.

The live minimap uses fresh GSI `map.daytime` and `clock_time`, with a five-second freshness limit and a phase-consistency check. The countdown uses the same compact `2m` / two-digit-seconds style as the rune marks. After movement begins, the model shows `กำลังย้าย` and the remaining seconds from the measured 28.97-second median. It places the marker at the phase's destination endpoint while that movement countdown is active. Stale or contradictory GSI timing stays unknown. The tooltip says `วัดจากรีเพลย์ 7.42 · n=55`; an ALERT-008 schedule label mismatch is identified as such because GSI provides no live game-patch field. Replay patch/build compatibility remains limited to the recorded 7.42 replay evidence (builds 6996-6999).

## Verification boundary

Pure Node tests cover the replay fixture derivation, switch boundaries, the measured walk countdown, patch-label mismatch and stale-daytime unknown state. These tests are synthetic source-level checks. No Windows native minimap capture or live-game observation is claimed by this note.
