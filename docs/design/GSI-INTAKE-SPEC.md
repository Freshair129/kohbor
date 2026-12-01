---
title: "Game-State Intake Specification (M1)"
doc_id: "GSI-INTAKE-SPEC"
status: draft
version: "0.3.6"
updated: "2026-11-11"
authority: "DEC-BASELINE; elaborates CORE-004, CORE-005, DATA-001..004 under DEC-GSI-INTAKE"
owner_role: "Integration owner; people not assigned"
approval_status: "not_approved"
---

# Game-State Intake Specification (M1)

## 1. Status and authority

This document closes the M1-blocking gaps in game-state intake. It covers the owned game configuration, the loopback intake server, source admission, ownership verification, session boundaries, mode visibility and the freshness clock. It elaborates CORE-004, CORE-005 and DATA-001 to DATA-004. It does not change their statements, failure behavior or acceptance predicates.

The content is a **proposed freeze** under [DEC-GSI-INTAKE](../governance/DECISION-LOG.md). It falls within delegated builder authority: neutral wire names, routine implementation choices and local configuration. No reviewer has approved it. Two kinds of statement appear below:

- **Normative (MUST/SHALL):** this product's behavior. Valid whether or not an assumption holds.
- **Assumption (A-n):** an expected property of the game's integration feature. It MUST be confirmed by the M0 capture spike (§10) before M1 exit. If an assumption is false, the affected capability stays unavailable. Fixing the spec is a change-controlled correction, not an improvisation in code.

Technical identifiers that depend on DEC-NAME (for example the configuration file slug) are referenced symbolically. They remain null in [product-identity.json](../../contracts/product-identity.json) until DEC-NAME closes.

## 2. Owned game configuration (CORE-004)

### 2.1 Locating the game

1. Read the Steam installation path from the current-user registry value `HKCU\Software\Valve\Steam\SteamPath` (A-1).
2. Read `<SteamPath>/steamapps/libraryfolders.vdf`. For each library, look for `steamapps/appmanifest_570.acf`. The game directory is `<library>/steamapps/common/<installdir from the manifest>`.
3. If no library or more than one library holds the game, ask the user to choose the game folder. Validate that it contains `game/dota/cfg`.
4. MUST NOT scan whole drives, follow symlinks out of the chosen folder, or write anywhere except the owned file in §2.2.
5. Compare candidate game folders by resolved location, not by spelling. The registry value and the library list name the same library with different case and separators (seen on the owner machine: `g:/steam` and `G:\\steam`); counting them twice would report "more than one".
6. The manifest `installdir` MUST be a single folder name. A value with a separator, `..`, a drive or a root is ignored, so a manifest cannot move the owned file outside `steamapps/common`.

Failure: `GSI_GAME_NOT_FOUND` with the action "choose the Dota 2 folder". Local core keeps running.

### 2.2 File identity and ownership

- Path: `<game>/game/dota/cfg/gamestate_integration/gamestate_integration_<gsi_config_slug>.cfg`. `gsi_config_slug` is a new technical-identity field: lowercase `[a-z0-9_]{3,32}`, frozen with DEC-NAME.
- Create the `gamestate_integration` directory if it is absent. Never modify, rename or delete any other file in that directory.
- Write to a temporary file in the same directory, flush, then atomically replace.
- After each write, store the SHA-256 of the written bytes in settings (`gsi.config_sha256`).
- On a later write: if the file exists and its hash differs from the stored hash, it was edited outside the app. Do not overwrite it. Report `GSI_CONFIG_CONFLICT` and offer an explicit "replace owned configuration" action.

### 2.3 File content

The file uses the game's key-value text format (A-2). Values are proposals; the spike confirms them.

```
"<display name> intake"
{
  "uri"        "http://127.0.0.1:<port>/"
  "timeout"    "5.0"
  "buffer"     "0.1"
  "throttle"   "0.1"
  "heartbeat"  "1.0"
  "data"
  {
    "provider" "1"
    "map"      "1"
    "player"   "1"
    "hero"     "1"
    "abilities" "1"
    "items"    "1"
  }
  "auth"
  {
    "token" "<install token>"
  }
}
```

- **Data minimization:** request `provider`, `map`, `player`, `hero`, `abilities` and `items`. The `abilities` and `items` blocks are approved only for the local own-hero read model by DEC-OWN-SNAPSHOT-2-1; their values stay local and are never cloud projected. Buildings and draft data remain unrequested until their read-model contracts freeze under DEC-INTERFACES / DEC-GAME-DATA. The owner runs “ตั้งค่าการเชื่อมต่อ Dota 2” again and restarts Dota once to reload the updated file. On setup, an owned file whose SHA-256 still matches `gsi.config_sha256` is rewritten with the current block list; a different hash remains an edited-outside-the-app conflict requiring explicit replacement (§2.2).
- **Heartbeat:** `1.0` s is chosen so that a quiescent game (pause, idle, dead) still renews freshness well inside the 2,000 ms boundary of DATA-001. The game is expected to send at least one POST per heartbeat interval even without state change (A-3).
- **Install token:** 32 bytes from the OS CSPRNG, base64url without padding (43 characters). Generated once per installation. The game requires the token in plain text in the file. The app copy is stored protected with Windows DPAPI in current-user scope (§7). Rotation: an explicit user action or a detected conflict replacement. Rotation increments the source generation (§5).

### 2.4 Port selection and persistence

- Candidate ports: 3000 through 3010 inclusive, on `127.0.0.1` only.
- **First setup:** read the `uri` of every other `gamestate_integration_*.cfg` in the folder and treat their loopback ports as **claimed**. Try the remaining candidates in order, bind the first free port, write the configuration with that port and persist it in settings (`gsi.port`). (Capture 2026-11-11: another application's file claimed port 3000 while nothing listened there. Binding a port that is merely free at that moment would collide with that application later.)
- **Later start:** bind the persisted port only. Do not silently move to another port. The game reads its configuration only at launch (A-4), so a running game would keep sending to the old port.
- **Persisted port occupied:**
  - If the game process is **not** running: select the next free candidate, rewrite the owned configuration (§2.2 rules) and persist it. Report the change in status.
  - If the game process **is** running: do not rewrite. Report `GSI_PORT_UNAVAILABLE` with the action "close the program using port N, or restart Dota 2 after reconfiguring". Intake is unavailable; the rest of local core continues.
  - Game-process detection uses the process list (image name `dota2.exe`) only. It is never a memory read or an injection, and it starts no helper process.
  - If the process list cannot be read, treat the game as running: do not rewrite.
- **Single instance:** only one app instance per user session reaches intake startup. A second launch brings the running window forward and exits. Otherwise the second instance would find the persisted port occupied and, with the game closed, rewrite the owned configuration to another port and orphan the first instance.
- **All 11 candidates occupied:** `GSI_PORT_EXHAUSTED`. No configuration write.
- **Any configuration write failure** (permission, disk full, path vanished): `GSI_CONFIG_WRITE_FAILED`. Leave the previous file intact. This satisfies the CORE-004 failure behavior.

## 3. Loopback intake server

| Property | Rule |
| --- | --- |
| Bind | `127.0.0.1:<gsi.port>`; never `0.0.0.0` or IPv6 any |
| Method / path | `POST /` only; everything else gets 404/405 without parsing |
| Web content | A request that carries an `Origin` header is refused with 403 before the body is read. Browsers attach `Origin` to a POST; the game client is expected not to (A-10). Web pages, including DNS-rebinding hosts, therefore cannot make the intake read or parse a body |
| Body limit | 131,072 bytes. Reject larger bodies with 413 before parsing (`GSI_BODY_REJECTED`) |
| Parsing | UTF-8 JSON, duplicate keys rejected, nesting depth ≤ 16; parse failure is `GSI_BODY_REJECTED` |
| Authentication | `auth.token` MUST equal the install token (constant-time comparison). Missing or mismatched → `GSI_AUTH_REJECTED`, not admitted |
| Rate | Requests above 50 per second are dropped after authentication. The admission stage consumes a latest-value slot, not an unbounded queue |
| Response | 200 with empty body once the request is authenticated and handed to admission; 4xx otherwise. The response never reveals token or admission detail |
| Logging | Codes and counts only. Never log raw bodies, tokens, player identifiers or match identifiers |

A rejected request never renews freshness, never changes session identity and never advances the source sequence.

`GSI_AUTH_REJECTED` keeps the same 401 response and admission behavior. Its log emits the first rejection, suppresses repeated lines for 60 seconds, then emits one `gsi/request_rejected_summary` info line with `code`, the suppressed `count`, and `window_ms: 60000`. Other request-rejection codes retain their existing logging behavior. Log fields never include the token or payload.

## 4. Source admission (DATA-003, CORE-005)

Admission runs on each authenticated body. Field names are assumed GSI paths (A-5); the spike records the actual payloads.

| Check | Expected field (A-5) | Pass condition | Fail result |
| --- | --- | --- | --- |
| Provider | `provider.appid` | equals `570` | `invalid` (`SOURCE_INVALID`) |
| Activity | `player.activity` | equals `"playing"` | `unknown` (not playing; no own conclusions) |
| Not spectating | shape of `player` / `hero` | a single own-player object, not per-team collections (A-6) | `unsupported` (`GSI_UNSUPPORTED_SCOPE`) |
| Not custom game | `map.customgamename` | absent or empty | `unsupported` |
| Game phase | `map.game_state` | one of the supported states below | pregame/postgame states keep the session but expose no live own vitals |
| Ownership | see §4.1 | `verified` | `invalid` for own data (`OWNER_UNVERIFIED`) |
| Team | `player.team_name` | `radiant` or `dire` | team is null; own vitals still allowed |

Supported live states: `DOTA_GAMERULES_STATE_PRE_GAME`, `DOTA_GAMERULES_STATE_GAME_IN_PROGRESS`. Session-only states: `DOTA_GAMERULES_STATE_HERO_SELECTION`, `DOTA_GAMERULES_STATE_STRATEGY_TIME`, `DOTA_GAMERULES_STATE_TEAM_SHOWCASE`, `DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD`, `DOTA_GAMERULES_STATE_WAIT_FOR_MAP_TO_LOAD`, `DOTA_GAMERULES_STATE_POST_GAME`. The capture added TEAM_SHOWCASE and WAIT_FOR_MAP_TO_LOAD. The payload also carries `previously` and `added` diff blocks, which admission ignores: only the current top-level blocks count. Any other value is `unsupported`. It is never mapped to a nearby state.

### 4.1 Ownership verification

A payload is only **verified** as local-player data when all of the following hold:

1. **Authenticity.** It passed token authentication (§3). This shows it came from a game client configured by this installation.
2. **Platform identity cross-check.**
   - `player.steamid` is a 17-digit SteamID64 (A-5).
   - It equals `76561197960265728 + ActiveUser`, where `ActiveUser` is the 32-bit account ID read from `HKCU\Software\Valve\Steam\ActiveProcess\ActiveUser` (A-7).
   - The registry value is re-read when a session starts and when the identity changes.
3. **Own hero, not the selected unit.**
   - The `hero` block describes the controlled hero, not the currently selected unit (A-8).
   - Within a session, `hero.name` may change only at a session boundary. A change in the middle of a session makes ownership `mismatch`. An **empty** name during hero selection means "not picked yet" and is treated as missing, not as a change (capture 2026-11-11).
4. **Identity stability.** `player.steamid` is unchanged since session start.

Ownership states:

| State | Meaning |
| --- | --- |
| `verified` | All four conditions hold |
| `unverified` | The registry value is unavailable, zero or unreadable. This is never treated as verified |
| `mismatch` | A condition is contradicted |
| `unknown` | No admitted payload yet |

Only `verified` permits own-player conclusions or peer publication. `unverified` produces `OWNER_UNVERIFIED` with the action "sign in to Steam and restart Dota 2". The registry value is used only for comparison. It is never persisted, logged, displayed or sent.

### 4.2 Mode visibility (CORE-005)

The integration feature is expected not to expose the game mode or lobby type, for example All Pick versus Turbo, or ranked versus unranked (A-9).

- The app MUST NOT infer mode from timing, gold, score or any heuristic.
- Unless an admitted field explicitly identifies the mode, the read model reports `mode.state = "unverified"`. The UI shows "Game mode not verifiable from game data".
- Certification claims stay scoped to the NFR evidence matrix with that label.
- If the spike finds an explicit mode field, map only the documented values. All other values become `unsupported`.

Labeling every match "mode unverified" is a visible product consequence. The product owner must acknowledge it when DEC-GSI-INTAKE closes.

### 4.3 Map scoreboard projection (DATA-003, UI-002)

The Live map pane consumes the GSI paths `map.radiant_score`, `map.dire_score` and signed `map.clock_time` as three separate renderer fields. Each score is an integer in `0..=100000`; the clock is an integer in `-86400..=86400`, where a negative value is the pre-horn countdown. Missing or malformed values remain independently unknown or invalid. The current internal `combined_score` may remain as a sum for compatibility, but it cannot replace either team's score. Never fill a missing score or clock with zero. The renderer uses these fields only under the current verified-owner and source-freshness gates; an unknown or stale field renders as an em dash. These fields do not identify game mode and are not a win-probability model.

## 5. Generation, sequence and freshness clock (DATA-001)

- **`source.generation`.** A positive integer, persisted in local runtime state.
  - It increments whenever the intake binding changes: the server starts or restarts, the port changes, the token rotates, or the configuration is replaced.
  - Observations from an older generation are discarded.
- **`source.sequence`.** Assigned by the native admission stage. It starts at 1 for each generation and increments by 1 for each admitted payload. Rejected or non-admitted payloads do not consume a number.
- **Arrival time.** Captured from the OS monotonic clock (`QueryPerformanceCounter`) when the complete request body has been received, before parsing.
- **`source.age_ms`.** `floor((now_monotonic − arrival_monotonic_of_latest_admitted_payload) / 1 ms)`, evaluated whenever a snapshot is built.
- **Heartbeats renew freshness.** An authenticated, admitted heartbeat POST is a new source observation and resets the age. Payload equality with the previous body does not matter.
- **What cannot renew freshness:**
  - UI polling
  - snapshot rebuilds
  - rejected requests
  - payloads that fail admission
  - payloads from an older generation
- **Payload timestamp.** `provider.timestamp` and other payload clocks are diagnostics only. They are never used for age, ordering or session decisions.
- **Thresholds.** `fresh` when `age_ms ≤ 2000`; `stale` when `age_ms ≥ 2001` and the last admitted payload was valid. This is the semantic boundary of AC-DATA-001, now also encoded structurally in [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json).
- **HUD visibility.** `HUD_STALE_HIDE` is a 10-second presentation limit: the HUD (including its risk meter) and any live-snapshot overlay content hide after `source.age_ms > 10000`, and the HUD fields become unknown. This does not change the 2,000 ms freshness rule for admission or critical cues. The configured pause heartbeat is 1.0 s; the captured maximum gap while paused was 1,059 ms.

## 6. Session boundaries (DATA-004)

DEC-SESSION continues to own *completion* and aggregate eligibility. This section defines *start*, *continuity* and the explicit end caused by game loss.

| Situation | Evidence | Result |
| --- | --- | --- |
| New session | Admitted payload with non-empty, non-`"0"` `map.matchid` (A-5) that differs from the current session's match key | New opaque `session_id` (128-bit random), `session_epoch` + 1, event baselines re-initialized without replaying history |
| Owner change | Verified ownership with a different SteamID64 than the session owner | `session_epoch` + 1, all own values withdrawn, new `session_id` |
| Temporary invalidity, regressed clock, missing matchid, `game_state` regression | — | **Not** a new session. Keep identity and watermark; withdraw live values per DATA-002/DATA-003 |
| App restart during a match | First admitted payload whose match key and owner equal the persisted current session | Same `session_id` and same `session_epoch`. Event baselines re-initialize from the first new payload without emitting achievement or new-match cues |
| App restart, different or no persisted session | — | Treated as the "new session" row |
| Post-game | `map.game_state = DOTA_GAMERULES_STATE_POST_GAME` | Session stays current. Completion evidence is recorded only as a candidate for DEC-SESSION |
| Game window/process loss | Capture host reports `phase_reason = no_game_window`, or the observed `dota2.exe` process identity changes or disappears | End the current session, clear admitted live values and phase, and reset session-scoped detector/capture state. The next fresh admitted payload starts a new `session_id` and epoch, even for the same match key |

The host checks these loss signals on the 500 ms HUD poll. A qualified critical cue based on fresh data is not delayed or suppressed by the 10-second presentation limit.

Persistence rules:

- **Match key.** HMAC-SHA-256 of `map.matchid`, keyed with a per-installation 32-byte secret (DPAPI-protected). Neither the raw match ID nor the SteamID64 is persisted.
- **`session_epoch`.** A persisted, strictly increasing counter. It is never reset and never reused after restart, migration or corruption recovery.
  - If the runtime-state file is corrupt, start a new session with an epoch greater than any value that can be recovered from the event archive.
  - If no value can be recovered, use the current wall-clock time in seconds. This is a one-time recovery jump, logged with a code.
- **Runtime-state file.** `<data_directory>/runtime-state.json` is written atomically. `data_directory` comes from DEC-NAME.
  - Content: `schema_version`, `source_generation`, `last_session_epoch`, `current_session` (`session_id`, `match_key`, `owner_key`, `epoch`).
  - `owner_key` is an HMAC of the SteamID64 under the same per-installation secret.

## 7. Local secrets

| Secret | Storage | Purpose |
| --- | --- | --- |
| Intake token | DPAPI current-user blob in the data directory; plain text in the owned game configuration (required by the game) | Authenticate local POSTs |
| Installation HMAC key | DPAPI current-user blob | Match key and owner key |

DPAPI failure at startup sets intake to `unavailable` (`GSI_SECRET_UNAVAILABLE`). It does not fail startup. Other modules MUST make their own secret-storage decisions; OBS and cloud keys are not covered here.

## 8. Error codes added to the catalog

`GSI_GAME_NOT_FOUND`, `GSI_CONFIG_CONFLICT`, `GSI_CONFIG_WRITE_FAILED`, `GSI_PORT_UNAVAILABLE`, `GSI_PORT_EXHAUSTED`, `GSI_AUTH_REJECTED`, `GSI_BODY_REJECTED`, `GSI_UNSUPPORTED_SCOPE` and `GSI_SECRET_UNAVAILABLE`, plus the existing `SOURCE_*` and `OWNER_UNVERIFIED` codes. Each code has a localization key and a user recovery action in [error-catalog.json](../../contracts/error-catalog.json).

## 9. Read-model outputs

- Own vitals go into [own-snapshot.schema.json](../../contracts/own-snapshot.schema.json) 2.3.0, including own-player gold, kills, deaths, assists, last_hits, denies, gpm and xpm. The additive `items` field contains inventory0–inventory5, backpack0–backpack2, teleport and neutral slots with nullable name, cooldown, charges, can_cast and passive values; `empty` names map to null and `item_charges` is used only when `charges` is missing. The `abilities` field contains at most eight non-hidden ability slots with nullable level, cooldown, ultimate, can_cast, passive and active values. Both remain local to the verified own hero, use the same 2,000 ms freshness rule, and preserve unknown values as null with availability. Each field carries its own availability, so a missing HP value can be unknown while level stays observed.
- Version 2.3.0 adds the optional top-level `observed` block (owner decision in chat, 2026-12-01): every other field seen in the 2026-12-01 capture (hero xp, position, mana, buyback, status flags, talents and permanent buffs; player slot, gold sources and kill list; map game time, name, pause, winner and ward cooldown; provider name, version and timestamp; ability charges and cooldown limits; stash, second neutral and preserved neutral items). It uses the same per-field availability and 2,000 ms freshness rule, is null unless ownership is verified in pregame or live phases, stays local, and never carries `player.name`, `player.accountid` or the token. The parser is `kohbor_gsi::observed`; a test over a real payload fails if a captured field is neither read nor on the never-read list.
- Intake, ownership, session and mode health go into [runtime-status.schema.json](../../contracts/runtime-status.schema.json).
- Port and configuration preferences go into [user-settings.schema.json](../../contracts/user-settings.schema.json).

## 10. M0 capture spike (closes the assumptions)

Run on a declared Windows/Dota/Steam configuration and record each payload with the token redacted. The spike data is evidence for DEC-GSI-INTAKE, not application acceptance.

| ID | Assumption | Spike check |
| --- | --- | --- |
| A-1 | `SteamPath` registry value locates Steam | Read value on a clean profile and a non-default library |
| A-2 | Key-value configuration format and the listed keys are honored | Game delivers POSTs with the configured URI, token and data blocks |
| A-3 | `heartbeat 1.0` produces ≤ 1,000 ms (+ jitter) inter-arrival with no state change | Measure inter-arrival during pause, death and idle; record max gap. If the max gap exceeds 2,000 ms, the stale behavior is truthful and must be reported to the owner, not hidden |
| A-4 | Configuration is read only at game launch | Change the port while the game runs; observe the old port still used |
| A-5 | Field paths `provider.appid`, `player.activity`, `player.steamid`, `player.team_name`, `map.matchid`, `map.game_state`, `map.customgamename`, `hero.*` exist as named | Record the field inventory across menu, demo/bot, live and post-game |
| A-6 | Spectator and replay payloads have a distinguishable shape | Record a spectated match and a replay |
| A-7 | `ActiveProcess\ActiveUser` holds the signed-in account ID | Compare with `player.steamid` on two accounts |
| A-8 | `hero` stays the controlled hero when another unit is selected | Select an allied unit, a courier and an enemy; confirm the `hero` block is unchanged |
| A-9 | No game-mode or lobby-type field exists | Record All Pick and Turbo payloads and diff them |
| A-10 | The game client's POST carries no `Origin` header | Record the request headers of live POSTs. If `Origin` is present, the web-content rule in §3 must be corrected before it ships |

DEC-GSI-INTAKE closes when every assumption is confirmed or the spec is corrected, the fixtures in §9 are updated from the redacted corpus, and the product owner has acknowledged §4.2.

### 10.1 Results: capture of 2026-11-11

**Setup.** One owner machine: Windows build 26300, Dota 2 provider version 48, app build 26551391. The run lasted 3,042 s and captured 10,686 admitted payloads with 0 rejected requests, covering one bot match from menu to post-game plus one abandoned lobby. The redacted corpus stays local in `spike-out/`. Minimized fixtures derived from it are in `crates/kohbor-gsi/tests/captured/` and are replayed by `tests/captured_replay.rs`.

**This is spike evidence, not application acceptance.**

| ID | Result |
| --- | --- |
| A-1 | **Confirmed.** `SteamPath`, `libraryfolders.vdf` and `appmanifest_570.acf` located the game. Only one library was available (the default/non-default case was not tested) |
| A-2 | **Confirmed.** POSTs arrived at the configured URI with the token and the requested blocks |
| A-3 | **Confirmed.** Maximum gap 1,250 ms overall (at the menu). Maximum gap between identical payloads 1,085 ms. Maximum gap while paused 1,059 ms. Every gap is below 2,000 ms, so heartbeats keep a quiescent game fresh |
| A-4 | **Consistent, not isolated.** A first run with the game already open received 0 payloads; after a launch, payloads arrived. A port change was not tested in a running game |
| A-5 | **Confirmed, with additions.** All assumed paths exist. Additional diff blocks (`previously`, `added`) and fields (for example `hero.xpos/ypos`, `player.kill_list`, `map.win_team`, `map.paused`) were observed. Two extra session states were seen (above) |
| A-6 | **Not tested.** No spectated match or replay was captured |
| A-7 | **Confirmed for one account.** `player.steamid` equalled `76561197960265728 + ActiveUser` in every payload. Two accounts were not tested |
| A-8 | **Consistent, not explicitly tested.** `hero.name` stayed the same controlled hero through pre-game, live and post-game. Unit/courier selection was not recorded as a step |
| A-9 | **Partly.** No mode or lobby field appeared in `map` for this match. Only one mode was captured, so a Turbo diff is still needed |
| A-10 | **Not tested.** Added after this capture; the capture did not record request headers |

**New finding:** another application's configuration claims port 3000 (§2.4 updated).

**Status.** DEC-GSI-INTAKE stays **proposed**. It still needs A-6 (spectate/replay), A-9 (a second mode), A-7 on a second account, A-8 with explicit selection and A-10 (request headers), plus the owner acknowledgement of §4.2.

### 10.2 Results: captures of 2026-12-01

**Setup.** Same owner machine and Dota 2 provider version 48. The spike tool `kohbor-gsi-capture` (not the product) wrote redacted corpora outside the repository: a six-block capture of one match (16,887 admitted payloads in 4,577 s, 0 rejected requests, ending in the post-game state) and a fifteen-block capture of two consecutive matches (21,825 payloads, about 691 MB). This is spike evidence, not application acceptance, and it covers three heroes (Pudge, Silencer, Sniper) in two or three matches.

| ID | Result |
| --- | --- |
| G-1 | **Block list.** The installed `client.dll` registers fifteen versioned providers: `provider`, `map`, `player`, `hero`, `abilities`, `items`, `buildings`, `draft`, `wearables`, `events`, `minimap`, `roshan`, `couriers`, `neutralitems`, `league` (strings of the form `<name>_v1`). `allplayers` is not among them in this build. This comes from one file of one build and is not an official list; Valve publishes no Dota 2 schema |
| G-2 | **Content for a playing player.** `provider`, `map`, `player`, `hero`, `abilities`, `items`, `buildings`, `wearables`, `league` and `minimap` carried data. `couriers`, `draft`, `neutralitems` and `roshan` were empty objects in every payload. `events` was a list in every payload |
| G-3 | **Abilities and items.** Seen on real data for the first time. Ability slots `ability0` to `ability7`; per ability `name`, `level`, `cooldown`, `max_cooldown`, `can_cast`, `passive`, `ultimate`, `ability_active` (plus `charges`, `max_charges`, `charge_cooldown` where charged). Item keys `slot0` to `slot8`, `stash0` to `stash5`, `teleport0`, `neutral0`, `neutral1` and `preserved_neutral*`. Every field read by `admission` exists. `ability_active` was true in every payload |
| G-4 | **Cast timing.** For the ultimate (Dismember 32 of 32, Assassinate 13 of 13, Global Silence 9 of 9) the cooldown, `can_cast` and mana changed in the same payload as the cast. No field marks that a spell is being channelled or aimed. `ultimate_fired` replayed 32 of 32 casts after `kohbor-replay` was fixed to pass abilities |
| G-5 | **Rate and size.** Median gap 235 ms between payloads. Payload size median 42 KB, 99th percentile 61 KB, maximum 81 KB (limit in §2: 128 KiB; 0 payloads over) with the minimap block, which alone was 539 MB of 691 MB |
| G-6 | **Minimap block.** Objects `o0`, `o1`, ... with `unitname`, `team`, `xpos`, `ypos`, `yaw`, `visionrange`, `image` for heroes, creeps, wards, towers and other units (up to 324 objects per payload). Enemy heroes are listed only while visible (0 to 5 per payload, own team 5). A hero of the own team was listed with `team` 3 and the enemy icon for 0.5 to 1.3 percent of payloads (cause unknown); one `unitname` can appear two or three times (probably illusions, not verified). The block therefore carries hero identity and position for visible enemies |
| G-7 | **Events block.** A list that repeats recent entries. Types seen: `generic_event` (a JSON string with `CHAT_MESSAGE_*` types such as hero kill with victim, killer and assist player ids, first blood, tower and barracks kills, pause and unpause, smoke, buyback, scan), `chat_message` (other players' chat text), `bounty_rune_pickup`, `tip`, `roshan_killed`, `aegis_picked_up`. In a hero kill event `playerid1` is the victim, `playerid2` the killer and `playerid3` to `playerid6` the assists; own player id is `team_slot` on Radiant and `5 + team_slot` on Dire (checked on three own deaths). Chat text is another person's content and is never read |
| G-8 | **Other blocks.** `buildings` gives health and maximum health per tower and fort; `wearables` gives item ids; `league` gives `match_id` and selection priority; `provider` gives name, version and timestamp |

**Where the data lives.** The block list with examples, the read paths and the capture counts are in [docs/data](../data/README.md) (the single home of this data); this section keeps only the narrative.

**Use in the product.** Admission reads the fields it needs, and own-snapshot 2.3.0 carries every captured field of the six original blocks in its `observed` block (see the own-snapshot note in the read-model section above). Requesting `minimap` or `events` is **not approved**: §2.3 limits the request to blocks whose read-model contracts are frozen. The enemy positions in `minimap` and the other players' ids in `events` are local-only data (never cloud projected) and need an owner decision before they are requested. The design that would use them is [POSITION-DANGER-SIGNAL](POSITION-DANGER-SIGNAL.md).

**Not tested.** Other heroes, spectate or replay, a second game mode, a second account, request headers (A-10 stays open) and what the four empty blocks hold for a spectator.
