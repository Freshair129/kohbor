---
title: "OpenDota hero benchmarks in Analytics compare"
doc_id: "HERO-BENCHMARKS"
status: draft
version: "0.2.0"
updated: "2026-12-21"
owner_role: "Engineering lead (ui-overlay)"
approval_status: "not_approved"
authority: "Implementation note for optional OpenDota hero benchmarks under DEC-POSITIONING-20261125 item 2, the DEC-COACH-REVIEW item 3 amendment and DEC-BENCHMARKS-BRACKET-20261221 (requirement STATS-005). The decisions govern; this note adds no data flow beyond them."
---

# OpenDota hero benchmarks in Analytics compare

**Scope:** STATS-005, DEC-POSITIONING-20261125 item 2, the DEC-COACH-REVIEW item 3 amendment and DEC-BENCHMARKS-BRACKET-20261221. This feature is a display aid for the selected replay hero. It does not change coaching thresholds or submit benchmark values to an advisor.

## Consent and requests

The separate `benchmarks_on` preference is off by default. Enabling it is explicit consent for the host to send the selected hero ID to OpenDota for `GET /api/benchmarks?hero_id=<id>`. The hero ID is the only variable part of that path unless the bracket opt-in below applies. The renderer passes a local canonical hero key to the host; it is never sent to OpenDota.

**Bracket opt-in.** A second preference, `benchmarks_bracket_on`, is off by default and is useful only while `benchmarks_on` is also on. Only when both are on and the player has chosen a bracket (1–8) in the existing hero-stats settings (`prefs.bracket`; none means all ranks), the host sends `GET /api/benchmarks?hero_id=<id>&bracket=<n>`. With the opt-in off, or all ranks chosen, nothing about rank is sent and the request is the hero-ID-only request above. The bracket is a rank filter the player chose: it is never read from the game or an account, and the renderer never supplies it to a command (the host reads the stored preference). Users who enabled `benchmarks_on` before this opt-in existed keep sending the hero ID only until they switch it on. The provider's published API (OpenAPI 31.1.1, read 2026-12-21) lists `bracket` as an optional integer on `/api/benchmarks`, 1 = Herald to 8 = Immortal, omitted = all ranks; the rule for any other route that would send a bracket is in STATS-005.

The host first looks for the selected canonical key (`npc_dota_hero_*`) in the existing hero-stats cache, and uses that table only while its separate hero-stats consent is active. If the cache is absent or lacks the hero, the enabled benchmarks host may fetch `GET /api/heroes`, with no query or other parameters, and cache its public key-to-ID map with the fetch time. That request uses the same benchmarks budget. If neither source yields an ID, the view remains unknown and no `/api/benchmarks` request is made.

No account ID, match ID, player name, measured or detected rank, local hero measurements, or other match data are sent; the chosen bracket is sent only under the bracket opt-in. Both requests use the existing OpenDota WinHTTP transport. The consent text of `benchmarks_on` names its possible data items (the selected hero ID and the parameterless public hero list); the consent text of `benchmarks_bracket_on` names the added field (`bracket`, 1–8, the player's chosen filter) and the recipient (`api.opendota.com`).

## Budget, cache, and withdrawal

The separate `hero-benchmarks-request-ledger.json` permits at most four requests in a rolling 24-hour window, shared by `/api/heroes` and `/api/benchmarks`. It follows DEC-PICK-STATS revision 4: an attempt counts after connect or send is attempted, whether it succeeds or fails; local setup failures and cancellation before send do not count. The ledger survives withdrawal so turning the switch off and on cannot reset the quota.

`hero-benchmarks-cache.json` stores the public hero map and benchmark curves keyed by numeric hero ID and, for bracket requests, bracket; each has a fetched-at time. The key of an all-ranks entry is unchanged. Each new hero or bracket choice can use one request of the unchanged budget. Turning `benchmarks_bracket_on` off persists it as false, cancels in-flight work, rejects late results, and deletes the bracket-specific cached values. Turning `benchmarks_on` off persists `benchmarks_on: false`, cancels in-flight work, rejects late results, and deletes the complete benchmarks cache. A deletion error is returned to the UI. No match identifier or replay-derived value is stored in this cache.

## Compare view

The compare tab uses local bundle values for GPM, XPM, last hits per minute, hero damage per minute, and kills per minute. It interpolates each available OpenDota curve on the device and labels the result as an estimate. Missing replay values, benchmark curves, malformed fields, or an unknown hero ID remain unknown; none becomes zero.

The view identifies the data as OpenDota benchmarks and names what it covers: all ranks, or the chosen bracket when the bracket opt-in is on and a bracket is chosen. It displays the fetched date and never labels a bracket that was not requested. A bracket may return sparse or null curve points; those stay unknown and never become zero. The compare panel retains the current layout and a 12 px text floor.

## Fixture and evidence boundary

Rust parser fixtures are synthetic and follow only the documented shape: `{ hero_id, result: { gold_per_min, xp_per_min, kills_per_min, last_hits_per_min, hero_damage_per_min, hero_healing_per_min, tower_damage } }`, with each metric represented as `{ percentile, value }` points; `value` may be null. Partial fields remain unknown. Node tests use synthetic curves to verify local interpolation and disabled, loading, ready, offline, budget-exhausted, and unknown view states.

No live OpenDota request is made by the build or its tests. The only provider check recorded is one public read-only request on 2026-12-21 (curves for `bracket=3` differed from the omitted case; `bracket=8` returned sparse or null values), which is not an app run. A live request and consent-flow check remain an owner check after the build; synthetic tests do not establish provider availability or response compatibility, and provider terms for OpenDota remain open.
