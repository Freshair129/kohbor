---
title: "Analytics host API for W4"
doc_id: "ANALYTICS-HOST-API"
status: draft
version: "0.2.0"
updated: "2026-12-24"
owner_role: "Engineering lead (host-core, ui-overlay)"
approval_status: "not_approved"
authority: "Implementation note of the Analytics host wire shapes; elaborates UI-025 and UI-026. The requirement registry and the code govern; this note changes no requirement or contract."
---

# Analytics host API for W4

This note records the host wire shapes affected by W3. Existing Analytics Tauri invoke arguments use camelCase; the Game Data commands below use snake_case as declared by their command wrappers. JSON reply fields and event payloads use the names shown below.

## Local conversation and usage storage

```text
analytics/
  settings.json
  usage/
    YYYY-MM.jsonl
  <match_key>/
    conversations/
      <conversation_id>/
        meta.json
        messages.jsonl
```

The Analytics host stores conversation text with its match and usage accounting in monthly files without match identity. A conversation folder is named by its client-created UUIDv7. `meta.json` is rewritten atomically; `messages.jsonl` has one display-text line per message. A submitted chat question is appended before a provider request. When the action ends, one assistant line records the display text received so far and its `complete`, `cancelled` or `failed` status. Provider thinking, tool-call blocks and tool results stay in memory for that action and are not persisted. Appends share the Analytics store write lock; an incomplete final JSONL line is ignored on read and truncated before the next append. Message count and usage totals in `meta.json` are projections rebuilt from the files when they disagree.

Each provider HTTP request, including retries and model-list connection tests, appends one closed-code usage line to `usage/YYYY-MM.jsonl`, using the UTC month of `started_at_ms`. Usage lines contain request metadata, measured bytes/timing, reported token counts and nullable cost/version values; they never contain question or answer text, notes, keys, endpoints or paths, match identity, heroes or players. At most 24 monthly files are retained; a newly created 25th month removes the oldest file while keeping the just-appended month. The existing `analytics_ledger_list` command maps the newest 200 calls back to its existing row shape. Migrated `v: 0` ledger rows remain part of global usage totals and the existing ledger reply; they are never attributed to a conversation's totals.

Migration is lazy and idempotent. On the first usage access, `ledger.json` rows are copied to monthly JSONL as `v: 0` records with the legacy fields only and no IDs. On first chat access for a match, `chat.json` becomes one conversation with UUIDv7 message IDs, preserved row order, null creation/action IDs, and the same display-text extraction used by the transcript. It is active when there is no active conversation already; if `chat.json` is unmatched beside existing conversations, it is imported as archived so a downgrade and later upgrade preserve both histories. Rows without display text are skipped. Each migration writes and flushes its new files, reads them back and compares counts before removing the old file. Conversation creation and chat migration stage complete folders before publishing UUID folders; retries recognize already-published rows, and both old files remain in place when migration fails. A malformed usage line is skipped by projections and left untouched; a torn final line is repaired on the next append.

`analytics_chat_submit`, `analytics_chat_transcript`, `analytics_chat_start_from_summary` and `analytics_ledger_list` keep their existing request and reply shapes. Starting a chat from a recap archives the current conversation, creates a new active conversation and writes the same recap note as before; it no longer erases the archived text. Report reply cost fields are unchanged.

## Changed command replies

### `analytics_knowledge_get`

Request:

```json
{"matchId":"12345"}
```

Reply keeps the existing wrapper and adds an on-screen-only `personal_averages` projection. `digest` contains match facts and has no `lanes[].personal_average`, `meta.result.own_side`, or `meta.result.own_result`. `viewer` carries the selected own hero and the session-only `own_side` / `own_result` values. The wrapper fields are:

```json
{
  "digest": {"knowledge_version": 6, "meta": {"result": {"winner": "radiant"}}, "lanes": []},
  "bundle_hash": "<sha256>",
  "bundle_available": true,
  "own_hero_id": "npc_dota_hero_axe",
  "viewer": {"own_hero": "npc_dota_hero_axe", "own_side": "radiant", "own_result": "win"},
  "personal_averages": {
    "top": null,
    "mid": {"value": 4.5, "n": 6, "label": "ค่าเฉลี่ยของคุณ", "source": "ประวัติของคุณในเครื่อง", "trial_label": "ทดลอง · เกณฑ์ชั่วคราว"},
    "bot": null
  },
  "notes": [],
  "reports": [],
  "chat_history_estimated_tokens": 0,
  "chat_history_token_budget": 12000,
  "chat_history_over_budget": false,
  "provisional_threshold_label": "เกณฑ์ชั่วคราว",
  "report_cost_estimate_usd": null,
  "report_cost_reason": "provider token pricing is not verified in this build"
}
```

The replay digest also carries `deaths[].killer_kind` as `hero`, `other`, or `unknown`, preserving the difference between an explicitly non-hero killer and missing killer identity. The engine does not emit `opponent_stats`: `match` remains a closed object. Engine 0.5.0 / schema 3.3 adds these per-event source fields instead:

```json
{
  "match": {
    "meta": {
      "camps": [{ "id": 1, "x": 100, "y": 200, "type": "ancient" }],
      "gold_unattached": 0,
      "neut_gold_unattached": 1
    },
    "heroes": [{
      "id": "npc_dota_hero_axe",
      "neut_gold": [[600, 1, 100], [620, null, 25]],
      "neut_gold_unattached": 1
    }],
    "deaths": [{
      "hero": "npc_dota_hero_lina",
      "killer": "npc_dota_hero_axe",
      "gold_lost": 300,
      "bounty": { "npc_dota_hero_axe": 250 }
    }]
  }
}
```

`deaths[].gold_lost` is a non-negative integer or null with `gold_lost_reason`. `deaths[].bounty` is a recipient-hero-to-integer map or null with `bounty_reason`; absent recipient keys mean zero for that death. `heroes[].neut_gold` is a list of `[time, camp_id_or_null, gold]` rows or null with `neut_gold_reason`. `meta.camps` is a list of `{id, x, y, type}` records or null with `camps_reason`; when a camp type is null it also has `type_reason`. The per-hero and match-level unattached counts are non-negative integers.

The host computes the digest's `opponent_stats` from those source fields; it never reads `match.opponent_stats`:

```json
{
  "opponent_stats": {
    "kill_gold_by_victim": {
      "complete": true,
      "complete_by_player_hero_id": { "npc_dota_hero_axe": true },
      "by_player_hero_id": { "npc_dota_hero_axe": { "npc_dota_hero_lina": 250 } }
    },
    "gold_lost_by_killer": {
      "complete": true,
      "complete_by_player_hero_id": { "npc_dota_hero_axe": true },
      "by_player_hero_id": { "npc_dota_hero_axe": { "npc_dota_hero_lina": 300 } },
      "other_by_player_hero_id": { "npc_dota_hero_axe": 0 }
    },
    "neutral_kill_gold_by_camp": {
      "complete": true,
      "complete_by_player_hero_id": { "npc_dota_hero_axe": true },
      "by_player_hero_id": { "npc_dota_hero_axe": { "R1": 100 } },
      "zone_names": { "R1": "ป่า Radiant 1 (R1)" },
      "unattached_by_player_hero_id": { "npc_dota_hero_axe": 1 }
    }
  }
}
```

For each player hero, `kill_gold_by_victim` sums that hero's bounty over deaths of each enemy and is complete only when every enemy death has a non-null bounty and `meta.gold_unattached` is zero. `gold_lost_by_killer` sums each own-hero death's `gold_lost` by enemy killer; it is complete for that player only when every such death has a non-null value. Gold loss not attributed to an enemy hero is accumulated separately in `other_by_player_hero_id`, never under an enemy hero. If a hero-shaped killer is absent from the roster, its side is unknown and that player's aggregate stays incomplete. Incomplete per-player maps are null, not partial sums or estimates. Schema 3.0, 3.1 and 3.2 bundles produce `opponent_stats: null`.

Neutral gold is summed internally by each bundle's camp id, then mapped by the camp's world position in `meta.camps`. Bundle camp ids can differ between patches and are never used as zone keys. The owner-approved 7.42 reference table and Thai labels live in the host's jungle-zone module. A camp maps only when its nearest reference is within 600 world units and the next-nearest reference is more than 600 units farther away; null positions, unmatched positions and ambiguous positions are excluded. Despite its compatibility name, digest field `neutral_kill_gold_by_camp` uses stable zone ids such as `R1` and includes `zone_names`. Per-hero `neut_gold_unattached` is exposed to explain omitted records. If the hero's neutral-gold field is null or no row resolves to a zone, the host leaves the stat unknown with the newer-engine explanation. Unknown values are never estimated or filled with zero.

Replay bundles contain no player account IDs by engine privacy rule. The local bundle-identity matcher is defensive but cannot match a valid engine bundle; with a real bundle and no local-history link, own hero and result remain `— ไม่ทราบ`. The host digest still excludes account IDs.
The host builds provider snapshots from `digest` plus the session block. It never includes `personal_averages` in a provider request. Old cached digests are scrubbed before use. An old AI report is not reused in provider context unless both prompt and knowledge versions match the current versions and the report is not stale.

### `analytics_chat_submit`

Request and immediate reply are unchanged:

```json
{"matchId":"12345","question":"Why did mid fall behind?","selectedHero":null,"scrubberTimeS":null}
```

```json
"<request-id>"
```

The transcript contains only user and assistant display text. Earlier actions are sent as plain text turns without thinking or tool blocks. Tool-call and tool-result blocks from the active action remain in memory until that action finishes. Anthropic builds its system content and tool definitions once per action and reuses them for every call in its tool loop; tool blocks are finalized before each returned assistant turn is added to that action's in-memory history, including empty thinking blocks. When a provider rejects tools, the action retries from prior stored history plus the current question without tools or earlier in-action turns. The history-token budget is applied to the projected provider request.

### `match_history_clear`

Request has no arguments. Reply remains:

```json
{"cleared":true}
```

In addition to local and OpenDota history, the host deletes lane rows, calibration output, pending lane transaction data, and the separate lane de-duplication token file.
The lane rows use schema 2. A valid legacy schema-1 lane store is atomically cleared once on its first read or write; later schema-2 rows are retained. The separate `lane-history-seen.json` file stores bounded HMAC-SHA-256 tokens of bundle hashes keyed by the installation key, never the raw bundle hash.

## New commands

### `analytics_match_data_delete`

Supply exactly one target. Use `matchId` for a match (the host derives its keyed analytics folder), or `orphanKey` returned by `analytics_orphans_list` for a folder with no library entry.

```json
{"matchId":"12345"}
```

```json
{"orphanKey":"<64 lowercase hex characters>"}
```

Reply:

```json
{"deleted":true}
```

`deleted` is false when the requested analytics folder is already absent. Invalid target combinations, match IDs or folder keys are rejected with a Tauri command error. The host accepts only validated match keys and deletes one direct child of the app-data `analytics` directory. It does not accept a path and does not touch the replay library or replay bundles.

### `analytics_orphans_list`

Request has no arguments. Reply contains opaque keys only; it does not return match IDs or paths.

```json
{"orphan_keys":["<64 lowercase hex characters>"]}
```

Only direct, valid keyed directories without a `ReplayLibrary` entry are returned. Malformed names and paths that do not resolve directly inside the analytics directory are excluded.

## Analytics events

### `analytics://tool-activity`

Emitted before and after each tool execution. `status` is `started`, `completed`, or `failed`; `tool` is an allowlisted tool name or `unknown`. Inputs, outputs, and tool IDs are not emitted.

```json
{"request_id":"<request-id>","tool":"get_deaths","status":"started"}
```

### `analytics://complete`

Cancellation completions may include a stable `reason_code`; a match barrier uses `match_phase_started`. The same request can still include the existing `error`, usage, and byte-count fields.

```json
{"request_id":"<request-id>","error":"Request cancelled","reason_code":"match_phase_started"}
```

## Chart text sent in RULES

`kohbor-chart` accepts `type`, optional `title` / `unit`, and inline named series. Bar charts use `categories` and `values`; line charts use `points` with numeric `x` and numeric-or-null `y`. Host RULES include one example of each. They no longer ask the model to use chart references because the current host path does not resolve them.

```kohbor-chart
{"type":"bar","categories":["Radiant","Dire"],"series":[{"name":"Hero kills","values":[12,9]}]}
```

```kohbor-chart
{"type":"line","from":0,"to":600,"series":[{"name":"Axe","points":[{"x":0,"y":300},{"x":600,"y":4200}]}]}
```

## Game Data commands (UI-025)

These commands serve the separate ข้อมูลเกม planning module. They read the local installed game and do not make network requests. The renderer combines the snapshot with the patch-versioned `apps/desktop/src/assets/game-data/7.42/rules.json` file.

### `game_data_snapshot`

The request uses the exact `unit_ids` key:

```json
{"unit_ids":["<unit-id>"]}
```

The reply is a `GameDataSnapshot` with snake_case fields: `available`, `reason`, `game_build`, `sources` (`path` and `sha256` for each source file) and `units` keyed by unit ID. Each unit can carry Thai and English localized names, stats, bounty and ability data. An ability carries its ID, localized name/description/notes, per-level values and selected text locale. Missing values remain null or absent according to their field type. The host caches parsed data by game build and returns only requested unit IDs.

An unavailable install returns `available: false` with `INSTALL_UNAVAILABLE`; a missing build returns `BUILD_UNAVAILABLE`; an unreadable VPK returns `VPK_UNREADABLE`; a failed blocking worker returns `WORKER_FAILED`. Ability text selects Thai first and English as fallback, substitutes value tokens, renders unresolved values as “—”, and strips game markup to plain text. The UI shows the patch/build warning when the installed build is not named by the rules file while retaining the values.

### `creep_portrait`

The request also uses a snake_case key:

```json
{"unit_id":"<creep-unit-id>"}
```

The reply is either null or a `PortraitResponse` containing `width`, `height`, `mime` and `base64`. The host accepts neutral and lane creep IDs, loads candidate portrait files from the local game package, bounds the decoded image and response size, and keeps decoded data in the in-memory portrait cache. Missing local portraits return null; no game image is stored in the repository.

