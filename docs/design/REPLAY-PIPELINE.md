---
title: "Replay Pipeline"
doc_id: "REPLAY-PIPELINE"
status: draft
version: "0.1.0"
updated: "2026-11-28"
owner_role: "Engineering lead (host-core, ui-overlay)"
approval_status: "not_approved"
authority: "Design of replay intake, the local library, the pinned sidecar and Match Bundle validation; elaborates MEM-007 and MEM-008 under DEC-REPLAY-AUTO-PARSE, DEC-REPLAY-AUTOFETCH and DEC-POSTGAME-BREAKDOWN. Those decisions and the requirement registry govern."
---

# Replay Pipeline

Status: RP1 host/contract, RP2 Lab viewer, RP4 library metadata/native picker and installed ability data, RP3 bundled engine pin, and the manual Lab re-parse action are implemented. Tauri bundle generation remains disabled by the base configuration.

## Flow

```text
Dota `game/dota/replays` --read-only poll every 30 s--┐
                                                     ├─> validate path/size -> available
Native IFileOpenDialog (*.dem) -> typed client -> library intake --┘
                                                        |
                                                        v
                                         queued -> wait for match_active=false
                                                        |
                                                        v
                                     verify pinned engine SHA-256 -> spawn
                                                        |
                                                        v
                                 write only to library staging directory
                                                        |
                                                        v
                          validate all bundle files, sizes and cross-file hashes
                                  | valid                         | invalid
                                  v                               v
                       atomically install folder/index       reject whole bundle
                                  |
                                  v
                                ready
```

The Dota replay folder is located from the existing game-install discovery and read without modifying it. Watching discovers numeric `<match_id>.dem` files; it never moves, copies, writes or deletes a Dota file. A watched file must have the same non-zero size on two consecutive polls before automatic queueing. Manual intake opens the Windows `IFileOpenDialog` with a `*.dem` filter and passes a one-use host token through `replay_library_parse`; the selected path stays in the host. Extension, file type, header and size are checked by the host. The Lab list response includes match date, explicit own-hero metadata when the bundle identifies one, duration and patch. Missing game installs and unknown own heroes stay explicit unknown values.

## States and commands

Watched matches become `available`. With the existing persisted `auto_analyse` setting (default on) labelled **“แยกรีเพลย์อัตโนมัติ” / “Parse replays automatically”** enabled, stable watched `.dem` entries are queued automatically, newest first. Enabling the setting queues eligible `available` entries, newest first, capped by the configured retention count. Automatic requests and explicit parse requests use the same queue; one worker runs them serially at low priority only after the existing match barrier clears. If a queued job is interrupted, or a match starts during parsing, its row returns to `available` and the job is queued again after the barrier. Actual engine, input, storage and bundle failures remain `failed` for manual retry; `needs_pack` is also not retried. Disabling the setting cancels queued automatic work and leaves a running parse to finish. Manual file picks still require an explicit parse request. User-removed watched entries stay suppressed while their source `.dem` remains in Dota's folder. A bundle becomes `ready` only after validation; an unknown patch becomes `needs_pack`; other failures become `failed` with a stable reason code displayed in Thai. State changes emit `replay-library://state-changed` with `{ "changed": true }`.

The host exposes `replay_library_list`, `replay_library_pick_file`, `replay_library_open`, `replay_library_parse`, `replay_library_reparse`, `replay_library_remove`, `replay_library_clear`, `replay_library_watcher_state`, `replay_library_retention_preview` and `replay_library_retention_save` only through the Lab/demo command handler. `replay_library_watcher_state` returns `{ "folder_found": boolean | null, "last_scan_unix_ms": number | null, "last_error_code": string | null }`; the initial unscanned state uses null values. W1 uses this state for the post-game panel. The retention controls keep a local draft; Save previews the number of bundles to evict, and a second confirmation applies the draft only if that preview is still current. `open` returns the validated manifest, match and world JSON documents with their original local match references. A user can manually re-parse a ready entry when its original `.dem` still exists. The host reads that path from the entry's `meta.json`, runs through the same single queue and match barrier, and never adds re-parse work to the automatic queue. A missing source returns `source_missing` before changing the entry or bundle. Re-parse keeps the current bundle in place while the new output is validated in staging; on success the library swaps the bundle under its operation lock, and on any failure the old bundle remains ready. The list projection exposes the admitted bundle schema and current row state. Remove and clear operate inside Kohbor's replay library. Clear cancels queued jobs and refuses while a parse is running. The native dialog runs on a dedicated COM STA thread and keeps the selected path in the host; replay bytes stay on disk and the library copies from the selected path after validation.

## Storage, limits and process controls

The library is `<app data dir>/replays/index.json` plus one folder per canonical match ID. Each match folder contains the three engine bundle files and `meta.json` (source path, `.dem` SHA-256, engine version and SHA-256, parse time, status, match date, explicit own hero, duration and patch when available). If `index.json` is invalid, the host preserves it as an `index.invalid-*.json` backup and rebuilds the index from each per-match `meta.json`. The list backfills missing display metadata from an already stored bundle, supporting entries created before RP4. List replies keep the local `match_id` for existing Analytics and replay commands and the install-keyed `match_key` for cross-view correlation. They omit `source_path`, `dem_sha256` and `engine_sha256`, retain `source_exists` and `bundle_schema`, and include `bundle_hash`: SHA-256 over the manifest and its validated per-file hashes, or null when there is no valid bundle. The renderer uses `match_id` internally and does not display it. JSON/index and metadata writes use the host atomic-write helper. Engine output is written into a fresh `.staging` directory, structurally checked, and renamed into place only after the whole bundle passes. During re-parse the original folder stays in place until validation passes; the host operation lock prevents bundle reads from observing the directory swap, and rollback restores the original folder if installation fails.

| Boundary | Limit or behavior |
| --- | --- |
| Folder watch | Poll every 30 seconds; read-only |
| Input replay | Regular `.dem`, `PBDEMS2\0` header, at most 400 MiB |
| `manifest.json` | At most 1 MiB |
| `match.json` | At most 48 MiB |
| `world.json` | At most 24 MiB |
| Library retention | Default 20 unpinned ready bundles and 2 GiB across ready bundles; pinned bundles are protected; order by match end, `.dem` modification time, then discovery; evicted rows and notes remain |
| Engine process | One parse at a time, 120-second timeout, below-normal Windows priority |
| Captured stdout and stderr | At most 1 MiB per pipe; output files are monitored against their individual caps |

The bundled executable is registered in `bundle.externalBin` as `binaries/replay-engine-rs`; the source filename carries the required `x86_64-pc-windows-msvc` target suffix. The base Tauri config can retain this setting while `bundle.active` is false: the host build config accepts and copies the sidecar, while installer generation stays disabled. At runtime the host checks the fixed application resource and executable-adjacent bundle paths first. Lab/dev builds may fall back to `KOHBOR_REPLAY_ENGINE` only if no bundled path exists. Before every spawn the selected binary must match engine 0.5.0, source commit `240f694495a3e93a82bf77f60d6295096a89eeef`, size 5,334,528 bytes and SHA-256 `c3aa986727cd53b83f560336ef60edfa47b89a6a25e0d191d706cec5e8953f4b`. The pre-pin RP1 development hash `5955ddc1b2c8bc5881876ca29e6fb73d1be7c449a6715fe76ede849f5828b46a` is not allowed and fails closed. See [REPLAY-ENGINE-PROVENANCE.md](REPLAY-ENGINE-PROVENANCE.md) for artifact provenance.

The host validates required JSON keys and value types without a new schema crate, accepts bundle schema `3.0`, `3.1`, `3.2` and `3.3`, requires the manifest and match schema values to agree, compares match IDs and engine versions across manifest/match, checks the `.dem` hash, and verifies each bundle file's recorded byte length and SHA-256. New parses produce schema `3.3`; schemas `3.0`, `3.1` and `3.2` remain readable. Schema 3.1 adds winner/draft fields plus `heroes[].gold_earned`, `gold_earned_final` and `dmg_out` (`total`, `p`, `m`, `u`). Schema 3.2 adds `meta.daynight` / `daynight_reason` and `heroes[].mods_long` / `mod_stacks`. Schema 3.3 adds per-death `gold_lost` / `gold_lost_reason` and `bounty` / `bounty_reason`, per-hero `neut_gold` / `neut_gold_reason` and `neut_gold_unattached`, and `meta.camps` / `camps_reason`, `gold_unattached` and `neut_gold_unattached`; the source types are documented by [the replay bundle contract](../../contracts/replay-bundle.schema.json). The host requires schema-specific fields and preserves nullable values with their reason fields. Any unsupported version, missing required key, oversized or malformed output rejects the full bundle.

## Privacy and failure handling

The raw match ID is retained in the local replay library's index, per-match directory and bundle, and is returned in local replay-library rows for existing commands. The renderer displays it only in the Live post-game summary (DEC-POSTGAME-BREAKDOWN), and it is not written to application logs or added to GSI/session history. Engine stdout may include paths and match metadata, so the host consumes only the success flag or a bounded error code, then discards stdout. Stderr contents are never logged; the log receives only `ENGINE_STDERR_CAPTURED`.

Replay processing has no network path. Except for the opt-in replay fetch of MEM-008 (DEC-REPLAY-AUTOFETCH, off by default), the host makes no replay network request. When that switch is on, after the player's own match ends and the match barrier clears, the host asks OpenDota for the replay location using the session's in-memory match ID, downloads the replay from Valve's replay host (plain HTTP) into a staging folder in the replay library, accepts only a Zstandard container by magic bytes (decoded with ruzstd), decompresses it under a size cap and disk floor, queues the .dem as an automatic parse and deletes the download after a successful parse or any failure; a .dem that appears in the watched folder first wins. The parser itself still has no network path: the inspected engine source uses `source2-demo` without default download features and contains no network call. This is source inspection, not a network-isolation acceptance test. Watch-pass summaries, job transitions and evictions log only counts, stable reason codes, operation/state and durations; they omit IDs and filesystem paths. Kohbor does not write Dota configuration, access game memory, inject input or automate gameplay. Reading Dota's replay folder is not game automation.

An unknown patch maps to `needs_pack`; RP1 does not fetch a pack or send replay data anywhere. Invalid input, unavailable or incorrectly pinned engine, spawn failure, timeout, output over-limit, invalid CLI response and malformed bundle map to stable failure codes. If a match becomes active after launch, the host kills the child and rejects that job. No failed or partial output is installed.

## Evidence boundary

The current pin is engine 0.5.0 and Match Bundle schema 3.3; schemas 3.0–3.2 remain admitted. Rust host unit tests and Node tests are source/synthetic checks. On 2026-11-25, an opt-in native integration test parsed one saved replay from the owner's local `F:\gsi-log\demos` folder read-only with the previous pinned 0.4.1 binary: 10,151 ms, `result=ready`. The lead separately parsed one replay read-only with 0.4.2; both historical runs are described in REPLAY-ENGINE-PROVENANCE.md. Engine 0.5.0 was not run against a replay in this update. These parser results qualify only their executable, replay and source snapshot; they do not qualify an installed app, release, live match, viewer or product acceptance.

## Viewer integration (RP2/RP4)

The Lab Match view calls `replay_library_list`, listens for state changes, opens ready entries with `replay_library_open`, and sends parse/re-parse/remove/clear actions through `replayLibraryClient`. A re-parse button appears on every ready row and includes its current bundle schema; it is disabled when `source_exists` is false. Queued, parsing, failed and ready job state is shown in the row status chip while the previous ready bundle remains openable during processing. The Match view no longer accepts bundle files directly. `clear` asks for confirmation. The renderer does not display source paths or raw match IDs. List rows display the host's match date, own hero if explicitly identified, duration if known and current status chip. The post-game panel reads `replay_library_watcher_state` and shows folder availability, last scan time and last error code without receiving a path. The native chooser button asks the host to open the Windows file dialog; drag and drop remains available.

The manual `.dem` control validates its extension in the renderer; the host validates the real file and size before queueing. A Tauri drop event also supplies filesystem paths. The file dialog is a Windows host command and no Tauri plugin or new crate is used.

Every world-to-map projection uses the calibration from the replay pack matching the bundle patch; bundle calibration is not substituted for the pack. Unsupported patches show `needs_pack`, and the viewer does not use another patch's values. Bundled replay data covers 7.41f and 7.42. The 7.41f pack keeps the image used by its fitted calibration. By the owner decision of 2026-11-28, the 7.42 pack uses the installed game's 1024 px detailed overview override `materials/overviews/dota_psd_8b4a9409.vtex_c` from build 6997. The exporter records the override and the official calibration read from `resource/overviews/dota.txt`; the reference texture named by `material` was exported separately at 1024 px from its 512 px source. Sobel edge cross-correlation registers the override to that reference (`reference_x=1.0156*candidate_x-8`, `reference_y=1.0156*candidate_y-14`; correlation `0.4957714481` identity, `0.9706959282` fitted). Since the largest official-mapping displacement is 16.1245 px, the pack stores the composed calibration and says it is “registered to the official overview”. Point overlays and the shared radius helper use the same composed coefficients; `r_px=r_world*sqrt(abs(a*c))`. Provenance records both logical material paths, the chosen override, source and output hashes, measured registration and landmark checks, and the Valve-art rights-review note. The later true 3D top-down render, hero paths and ward vision are outside this round. The other replay data records its dotaconstants source and per-input/per-output SHA-256 values. The upstream MIT note is recorded for review, not an independent rights determination.

Hero names, attack-speed tables, formulas, curated buffs and map calibration remain patch-scoped. Ability slot order and explicit ultimate markers are read from the locally exported build 6989 `stats.json` (128 hero records, 127 with named ability slots, 1,654 ability-slot rows and 134 explicit ultimate rows in this export). CC ability names are the dotaconstants-derived CC candidates intersected with those installed hero slots, so stale candidates absent from build 6989 are dropped. `AbilityBehavior` flags are preserved as source data but do not independently prove that an ability applies control; the available hero scripts exported no ability modifier rows. The UI labels this source as installed build 6989 and says patch compatibility is unverified; `stats.json` records its patch as `unverified`. The 7.42 map's reference calibration was checked against a replay by the owner/lead; this update registered the alternate image against that reference and verified measured asset landmarks, but did not parse a replay with engine 0.5.0. Thai and English viewer copy is supplied through `matchViewerCopy` for static markup, runtime DOM text and canvas labels.

The existing RP1 validation remains the authority for on-disk bundle hashes and structural checks. The renderer performs a structural admission before mounting the view. Node tests cover library state/actions, metadata view-model behavior, patch lookup, calibration choice, installed-build ultimate data, CC candidates against dotaconstants fixtures, and pack provenance. These source/synthetic checks do not establish a native dialog interaction, native WebView2 behavior or owner acceptance.

Contract 1.2.0 matches the additive engine output: world-track `hp` and `n` remain optional, `p` is exactly three numeric arrays, rune `by` remains a required nullable string, schema 3.1 adds winner/draft/gold/damage fields, and schema 3.2 adds hero modifier series plus the match day/night series. The manifest and match schema values must agree; old 3.0 and 3.1 bundles continue opening. Analytics use of `mods_long` and `mod_stacks` remains with the separate Analytics workstream.

## Roshan minimap marker

The map rule is derived from the three local schema 3.2 replay bundles tagged 7.41f. The eight complete `k: "rosh"` transitions join to `meta.daynight`: pit X near `(-3192, 2392)` is the daytime pit, and pit Y near `(2864, -2768)` is the nighttime pit after the first switch at 15:00. The median delay from a day/night edge to first pit exit is 0.41 seconds; the median walk is 29.13 seconds. The endpoint clusters and exact method, ranges and one excursion outlier are recorded in [MINIMAP-RUNE-ROSHAN-OVERLAY.md](MINIMAP-RUNE-ROSHAN-OVERLAY.md). The mark uses the selected patch pack's calibration and appears only while GSI `map.daytime` and `clock_time` are fresh and agree with the measured cycle. During the measured walk it shows “กำลังย้าย” with the remaining seconds; stale or contradictory GSI values remain unknown. The source replay data does not include a Dota build, and GSI exposes no live game-patch field. A differing ALERT-008 patch label is called out as a schedule-label mismatch, not presented as a verified live game-patch mismatch.
