# Lab debug clips: design (scoreboard failure frames with the log)

- Date: 2026-12-11. Author: agent design (read-only task). Status: proposal, not owner approved. An agent design is never owner approval.
- Owner request (intent): "Why not make a debug mode that records the screen alongside the log?" Purpose: see the frame when a scoreboard read fails (`scoreboard_reader.rs`, `capture_host.rs`).
- Source read: worktree `F:\kohbor\.claude\worktrees\friendly-hopper-09bd3c`, branch `feat/enemy-timers-tap`, HEAD `ec55e01d`, with a large uncommitted diff in `capture_host.rs` (+2708 lines) and others. Line numbers below are the working tree on 2026-12-11; each insertion point also gives the code text to anchor on, because `capture_host.rs` is still moving.
- Domains: `vision-risk` (capture host, minimap recorder, new module), `host-core` (lib.rs command list, only if the optional commands are built), `governance` (requirement, decision and privacy text, owner only).

## 1. What already exists (reuse map)

| Need | Exists | Where |
| --- | --- | --- |
| Compile-time Lab gate | Cargo feature `lab` (implies `demo`), not default | `apps/desktop/src-tauri/Cargo.toml` `[features]` `lab = ["demo", "kohbor-lab/lab"]` |
| Runtime Lab gate | `lab::dev::enabled()` = `KOHBOR_LAB=1` | `apps/desktop/src-tauri/src/lab.rs:128-130`; `require()` 132-136 |
| Lab-only submodule pattern | `#[cfg(feature = "lab")] #[path = "minimap_recorder/mod.rs"] pub(crate) mod minimap_recorder;` | `lab.rs:8-10` |
| Start at app launch (not lazily) | `dev::initialize_saved` starts the minimap recorder when `KOHBOR_LAB=1` (fix of #185) | `lab.rs:84-97` |
| App data dir resolution | `data_dir_path(app)` (honours `demo_data_dir_override`) | `lab.rs:54-63`; `lib.rs:174/181` |
| Release source-scan gate (style to copy) | kohbor-lab release gate test | `crates/kohbor-lab/tests/release_gate.rs:29-60` |
| Existing frame recorder (LAB-001 / AC-5) | `minimap_recorder`: bounded `sync_channel(8)` + one worker thread, PNG writer, byte caps, `cap_reached`, warn `minimap_recorder_stopped` "minimap recorder stopped for this session" | `minimap_recorder/mod.rs:573-580` (caps 5 GB total, 1 GB per match, queue 8), `1291-1304` (non-blocking `try_send`, drop counter), `1381-1532` (service), `1578-1666` (worker), `1670-1681` (`log_recorder_stop`), `1686-1711` (OnceLock service, `submit_from_capture_host`) |
| Capture-thread hook pattern | `#[cfg(feature = "lab")]` block that hands an `Arc<[u8]>` to Lab's queue, "no crop, encode, filesystem work, or blocking send on the capture thread" | `capture_host.rs:4636-4726` |
| PNG encoder, no new dependency | `encode_png_bgra(width, height, stride, bgra)` BGRA to RGBA8 PNG, filter 0, flate2 default level, 4096 px limit; private `fn` | `minimap_recorder/mod.rs:1794-1840` (chunks 1842-1852, CRC 1854+) |
| Test PNG decoder | `decode_test_png` | `minimap_recorder/mod.rs:521` (tests) |
| Other PNG writers (not reused) | `portraits.rs:389` (`encode_png`), `kohbor-asset-export.rs:1471` | |
| Compression dependency | `flate2` (workspace, `rust_backend`) is the only image-related crate. No `png`, `image`, `jpeg`, `gif` crate; no ffmpeg/video use anywhere in Cargo files | `Cargo.toml` (workspace) line 20; desktop `Cargo.toml` `flate2 = { workspace = true }` |
| Atomic file write | `atomic::write(target, bytes)` tmp + `sync_all` + rename | `apps/desktop/src-tauri/src/atomic.rs:15-28` |
| Safe directory helpers | `safe_directory`, `safe_directory_if_present`, `safe_regular_file_if_present`, `directory_bytes` (symlink-safe) | `minimap_recorder/mod.rs:1146-1220` |
| Size cache (avoid rescans) | `SizeCache` rescan every 120 frames | `minimap_recorder/mod.rs:576, 769-835` |
| Logger | `crate::logging::emit` / `log_info!`/`log_warn!`; max 16 scalar fields, arrays dropped; file entry has `ts`, `level`, `module`, `event`, `msg`, `fields`, `v`, `commit` (no `seq` in the file, `seq` only in `tail`); files under `<app-data>/logs`, 2 MB x 5 | `logging.rs:16-27, 532-570, 1880-1890, 2053-2057` |
| Log facade privacy rule | "Host code must never pass player names, OCR text, raw payloads, screenshots ..." | `logging.rs:1877-1879` |
| Capture source | DXGI Desktop Duplication, `DXGI_FORMAT_B8G8R8A8_UNORM` only, tight BGRA rows, crop-only CPU readback through staging textures | `crates/kohbor-capture-native/src/dxgi.rs:408, 578-720, 885-910`; `lib.rs:139, 177-250` |
| Frames per cycle | One primary crop (minimap) + one optional secondary crop (scoreboard OR top bar) from the same acquired frame | `capture_host.rs:3568-3609` (`grab_pair`) |
| Secondary staging | One staging texture, recreated whenever the requested size changes (already alternates top bar band / scoreboard grab) | `dxgi.rs:785-797` |
| Minimap crop | 280 x 280 at (0,800), profile `p1080-default-v3`, 1920x1080 at 96 DPI only; BGRA 313,600 B | `kohbor-capture-native/src/region.rs:12-23` |
| Scoreboard crop | `GRAB_RECT` x 80, y 90, 620 x 730 (output space 1920x1080); BGRA 1,810,400 B | `scoreboard_reader.rs:53-65` |
| Scoreboard cadence | panel sample every 300 ms (about 3.3 Hz) while the gate holds; read at opening edge, +1 s refresh, then at most every 2 s | `scoreboard_reader.rs:29-36`; due logic 1466-1485 |
| Scoreboard gate (in-match only) | Sample only with supported output, capture active, phase Live/Pregame with `in_match`, fresh GSI of this epoch, draft memory on the same epoch, occlusion known | `capture_host.rs:3811-3905` (`scoreboard_sample_due`), `5425` (`scoreboard_gate_failure`), watchdog 3907-3926 |
| Where the scoreboard pixels live | `self.scoreboard_buffer: Vec<u8>` filled by `grab_pair`, wrapped in `ScoreboardFrame`, zeroed after the read | `capture_host.rs:2012, 4072-4078, 4226-4227` |
| Panel pre-check numbers | `panel_check(&frame)` -> `PanelCheck { coarse, flat }`; `rejected_by_flat_clause()`; `panel_row_stats(&frame)` -> per-row `PanelRowStat` with `passes()`, `flat_dark()`; `PANEL_MIN_ROWS = 8`, `PANEL_FLAT_MIN_ROWS = 7` | `scoreboard_reader.rs:91, 107, 273-304, 306-370` |
| Scoreboard module privacy statement | "pixels include player names and avatars ... zeroed after the read, never stored and never logged" | `scoreboard_reader.rs:21-23` |
| Lineup projection for recorders | `recorder_lineups` (hero ids only) | `draft_bar.rs:295-317` |
| OBS clip planner | `kohbor-recorder` pure pre/post-roll planner (OBS-002/003, paused) | `crates/kohbor-recorder/src/lib.rs:1-9`; not reused (OBS-specific) |
| Hotkey pattern (optional manual trigger) | `RegisterHotKey` only, remappable | `show_hotkey.rs:1-23`, `hotkeys.rs` |
| Overlay capture policy | Overlays are VISIBLE to capture by default (DEC-OVERLAY-CAPTURE-VISIBLE-20261209); `KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE=1` hides them | `overlay_capture_exclusion.rs:1-10` (working tree) |

Not found: a whole-frame grab, a video encoder, an existing Lab debug-clip or screenshot feature, a log line `id`. Trigger log lines already carry `game_clock_s` and an `emitted` counter, which is what the sidecar keys on.

## 2. Proposed design (smallest that meets the brief)

### 2.1 Scope and gate

- New module `apps/desktop/src-tauri/src/lab_debug_clips/mod.rs`, declared in `lab.rs` next to the minimap recorder: `#[cfg(feature = "lab")] #[path = "lab_debug_clips/mod.rs"] pub(crate) mod debug_clips;`. Not compiled without `--features lab`; debug builds without the feature do not get it either (stricter than `any(feature="lab", debug_assertions)`, same as the minimap recorder).
- Runtime: starts only when BOTH `KOHBOR_LAB=1` and `KOHBOR_LAB_DEBUG_CLIPS=1` are set at launch. No persisted setting, so every normal start is off. Init in `dev::initialize_saved` (`lab.rs:84-97`) after the minimap recorder start.
- Off = the service is never created; each capture-thread hook is one `OnceLock::get()` returning `None`. No memory, no thread, no files.
- Local only: no network code, no upload, no telemetry, nothing in runtime status beyond an optional Lab command result.

### 2.2 Phase A (recommended first, no capture-pipeline change): scoreboard crop ring

The reader only ever sees the 620 x 730 scoreboard crop; a failed or false read is explained by those pixels (tooltip over row 0, panel animating in, shop or other UI over the strip, wrong panel). The crop already covers about 22 % of a 1080p screen, so it also shows most of what else was on screen in that area.

- Ring: `VecDeque<Arc<ClipFrame>>` of the last 8 scoreboard samples, full resolution, BGRA. Fed on the capture thread from `observe_scoreboard` BEFORE the buffer is zeroed: one allocation + memcpy of 1,810,400 B into an `Arc<[u8]>`, plus per-frame numbers (relative time, `game_clock_s`, `coarse`, `flat`, rows passing, flat-dark rows, per-row mean / SD x10 from `panel_row_stats`, occluded-row mask, edge event, `read_due`). No encode or file work on the capture thread.
- Fed only from `observe_scoreboard`, which runs only when the scoreboard gate holds (Live/Pregame, `in_match`, fresh GSI of the epoch): it never runs outside a match. The ring is cleared when the session epoch changes, and frames older than 5 s are ignored at trigger time (covers the gate suspending).
- Trigger: copy the 8 `Arc`s (no pixel copy), then take the next 2 samples as post-trigger frames (or finish after 1.5 s wall time with fewer, recorded in the sidecar). Hand the clip to one background worker over `sync_channel(1)` with `try_send`; full = skipped and counted (never blocks the capture thread). Only one clip in flight.
- Worker: writes `sb_00.png .. sb_09.png` with the existing `encode_png_bgra`, then `clip.json`, into `<id>.partial/`, then renames the directory to its final name (a partial clip is never counted as saved), then applies the byte cap and logs `lab_debug_clip_saved`.

### 2.3 Phase B (deferred, separate decision): small whole-frame context

Not in Phase A, because it needs a third readback in the grab code that the scoreboard retry agent is editing (`capture_host.rs:3585-3609`) and it costs a full-output staging copy:
- B1, no crate change: on a cycle where neither scoreboard nor top bar is due, request `grab_pair(rect, Some(full output 1920x1080))` at 1 Hz. Cost: the shared secondary staging texture would be recreated at every size switch (`dxgi.rs:785-797`), an 8.3 MB texture up to about 3 times per second. Not recommended.
- B2, crate change in `kohbor-capture-native` (vision-risk): a dedicated full-output staging texture and a `grab_full` at 1 Hz, CPU box-downscale 4x to 480 x 270 (518,400 B BGRA) into a second ring of 5. Decide after the owner has looked at Phase A clips.

### 2.4 Memory and CPU (numbers at the actual capture resolution 1920x1080)

| Item | Size | Rate | Ring / clip | Bytes |
| --- | --- | --- | --- | --- |
| Scoreboard crop full res (Phase A) | 620x730x4 = 1,810,400 B | <= 3.33 Hz, only while the gate holds | 8 ring + 10 per clip in flight (8 shared Arcs + 2 new) | ring 14.5 MB; worst case ring + one in-flight clip = 10 distinct + 8 = 18 frames = 32.6 MB |
| Scoreboard crop 1/2 (not recommended: hides the 1-2 px detail the reader scores on) | 310x365x4 = 452,600 B | | | 3.6 MB ring |
| Whole frame full | 1920x1080x4 = 8,294,400 B | | | not proposed |
| Whole frame 1/2 | 960x540x4 = 2,073,600 B | 1 Hz | 5 | 10.4 MB |
| Whole frame 1/4 (Phase B choice) | 480x270x4 = 518,400 B | 1 Hz | 5 ring + 5 per clip | 2.6 MB ring, 5.2 MB worst |
| Minimap crop (reference) | 280x280x4 = 313,600 B | | | not needed for scoreboard failures |

- Capture-thread cost per scoreboard sample (Phase A): one 1.81 MB allocation + memcpy, plus `panel_row_stats` (10 x 12 x 40 px; already computed by `panel_check`, recomputed only when clips are on). Estimate 0.1-0.5 ms per sample at <= 3.3 Hz, i.e. well under 0.2 % of one core. UNMEASURED: the implementer must measure it (synthetic micro-benchmark) and on the owner machine; label the classes separately.
- Worker cost per clip: 10 PNG encodes of 1.8 MB raw at flate2 default; estimate 20-60 ms each, 0.2-0.6 s per clip on the background thread. UNMEASURED.
- Phase B per 1 Hz sample: Map + copy of 8.3 MB + 4x downscale; estimate 2-6 ms per second on the capture thread. UNMEASURED.
- Resource ceilings: RAM/CPU/GPU ceilings are suspended until feature-complete (owner 2026-11-30, measure only; DEC-RESOURCE-BUDGET provisional). The feature must still report its measured cost and must not push the job object toward its cap (vision-risk card trap: the 10 % job cap also stops audio and alert threads).

### 2.5 Triggers (where each fires)

All hooks are in `capture_host.rs` `observe_scoreboard` (`4064-4246`), each a `#[cfg(feature = "lab")]` one-liner calling a free function of `crate::lab::debug_clips`. No new field on the capture-host state struct, no edit to `scoreboard_reader.rs`.

| Id | Trigger kind | Log event it maps to | Fires at | Rate limit (new, inside the module) |
| --- | --- | --- | --- | --- |
| T1 | `false_open_suspect` | `scoreboard_false_open_suspect` (`suspects_emitted`, `opening`, `game_clock_s`) | after `self.log_false_open_suspect(suspect, game_clock_s);` (`4234-4236`); source condition `accepted == Some(0)` at `4173-4191`, already once per opening | <= 6 per session |
| T2 | `unconfirmed_read` | `scoreboard_slot_scores` with `confirmed = 0` (`emitted` = `scoreboard_scores_log.emitted(false)`, `opening`) | after `self.log_slot_scores(..)` (`4240-4242`) when `confirmed == false`; budget `SLOT_SCORES_UNCONFIRMED_MAX = 60` at `2113` | <= 6 per session |
| T3 | `abstained_rows` | `scoreboard_roster_state` with `abstained_slots_mask != 0` (`emitted`) | after `self.log_roster_state(state, game_clock_s);` (`4237-4239`), read the mask before the move | <= 4 per session |
| T4 | `flat_reject_near` | no per-sample line exists; aggregate counter `panel_flat_rejects` in `scoreboard_diag` (every 5 s) | inside `on_scoreboard_sample`, fed after `let (event, read_due) = self.scoreboard.sample(open, now);` (`4085`): `fresh_epoch && check.rejected_by_flat_clause()` AND flat-dark rows in {5, 6} (= `PANEL_FLAT_MIN_ROWS` - 2 .. - 1, computed from `panel_row_stats` / `flat_dark()`) | <= 4 per session, >= 30 s apart |
| T5 | `manual` | the `lab_debug_clip_saved` line itself | Lab command `lab_debug_clip_save_now` (optional step); a global hotkey only later, through the `show_hotkey.rs` pattern | <= 10 per session |

Global limits: one clip in flight; automatic triggers at least 10 s apart; at most 20 clips per session epoch. A skipped trigger increments a counter; one `lab_debug_clip_skipped` info line per reason per session (`busy`, `session_cap`, `kind_cap`, `spacing`).

### 2.6 Files, ids and log line

- Folder: `<app-data>/lab/lab-debug-clips/` (sibling of `lab/minimap-recordings/`), resolved by `data_dir_path`. Never inside the repository.
- Clip directory: `<UTC yyyymmddThhmmssZ>_<trigger>_<clip_id>/`, written as `<same>.partial/` then renamed. Sortable by name for oldest-first eviction. Stale `.partial` directories of this feature are removed at service start (own temporary output only).
- `clip_id` = `<session_epoch>-<n>` (n = 1-based clip number in the session).
- Contents: `sb_00.png .. sb_09.png` (numbered sequence, existing encoder, no new dependency; a contact sheet or APNG was considered and rejected as extra code for no diagnostic gain) and `clip.json`.
- `clip.json` (schema 1): `schema_version`, `clip_id`, `trigger {kind, log_event, log_emitted, opening, game_clock_s, at_unix_ms}`, `session_epoch`, `app_version`, `commit`, `build: "lab"`, `capture {output {width, height, dpi}, grab_rect {x,y,width,height}, pixel_format: "BGRA8 captured, PNG RGBA8 stored", overlays_visible_to_capture: bool}`, `frames [{file, t_rel_ms (negative = before trigger), game_clock_s, edge_event, read_due, panel {coarse, flat, rows_pass, flat_rows, row_mean[10], row_sd_x10[10]}, occluded_rows_mask}]`, `post_frames_missing`, `privacy: "contains other players' names and avatars and part of the owner's screen; local only"`. No match id, account id, player name or path. Hero ids are not needed and are left out.
- Log line, owner-visible, path-free: `log_info!("lab", "lab_debug_clip_saved", "lab debug clip saved", id, trigger, frames, bytes, game_clock_s, trigger_event, trigger_emitted, opening)` (8 fields, under the 16-field cap; all scalars). A log line maps to a clip by (`trigger_event`, `game_clock_s`, `emitted`/`opening`) and the clip maps back by `clip_id`. A failed write logs `lab_debug_clip_failed` (warn) with `id`, `code` only, and stops clips for the session.

### 2.7 Caps and derivation

| Cap | Value | Derivation |
| --- | --- | --- |
| Pre-trigger frames | 8 | 8 x 300 ms = 2.4 s: covers the 2-sample opening edge (0.6 s), the +1 s refresh read and margin (`scoreboard_reader.rs:29-36`) |
| Post-trigger frames | 2 (or 1.5 s) | shows whether the panel stayed or was a transient |
| Frames per clip | 10 | 8 + 2 |
| Bytes per clip, hard bound | about 18.2 MB | 10 x 1,810,400 B raw; filter-0 PNG cannot grow much beyond raw (zlib stored-block overhead is tiny) + sidecar < 16 KB. Typical estimate 7-13 MB (UNMEASURED) |
| Clips per session epoch | 20 | worst case 364 MB per match |
| Per kind per session | T1 6, T2 6, T3 4, T4 4, manual 10 | keeps one failure mode from filling the budget |
| Total folder bytes | 1,000,000,000 B | about 55 worst-case clips, 3 full sessions; checked after each save with a cached total (rescan every 20 clips) |
| Eviction | oldest clip directory first until under the cap; only directories matching the clip name pattern, never follows links (reuse `safe_directory*`) | NEEDS OWNER APPROVAL: LAB-001 says Lab recordings are never deleted automatically; this would be a stated exception. Fallback if refused: stop at cap like the minimap recorder (`cap_reached`) |

### 2.8 Privacy (state plainly)

- The scoreboard crop contains OTHER PLAYERS' NAMES AND AVATARS (stated in `scoreboard_reader.rs:21-23`) and a part of the owner's screen. DXGI duplicates the monitor, so any window over x 80-700, y 90-820 during a match is in the pixels, Kohbor overlays included (visible to capture by default). Occluded rows are masked for the read, but the grab still contains the covering window's pixels.
- Kept local in `<app-data>/lab/lab-debug-clips/`, never uploaded, no network, never in logs (log lines carry numbers only), never in runtime status beyond counts, never committed (folder outside the repo; clips also contain Valve game imagery: owner-accepted risk applies only to local use).
- Deletable: the owner can delete the whole folder or any clip directory at any time with Explorer; the app keeps no index that breaks. Optional Lab "open folder" command.
- Optional mitigation for the owner to choose: black out the player-name area of each row before buffering. The name column coordinates are NOT measured; a mask must be measured on an owner frame first, and it could hide a cause (a tooltip over the name area). Default proposal: no mask, owner decides.
- Clips are diagnostic material, not acceptance evidence for any class.

Text that must be amended, owner approval only (agents may propose patches, not apply them):
1. New requirement (proposed id LAB-002, "Lab-only scoreboard debug clips") in `contracts/requirements.json` and the generated `docs/requirements/SRS.md` / `RTM.csv`: gate, local-only, triggers, caps, eviction, privacy notice. LAB-001 (`SRS.md:3151-3161`) stays minimap-only; its "exclude player names ... and full-screen frames" applies to LAB-001 and must not be read as covering LAB-002.
2. A decision record (proposed DEC-LAB-DEBUG-CLIPS) in `docs/governance/DECISION-LOG.md` + `contracts/decisions.json`: storing scoreboard pixels with names in Lab builds, automatic oldest-first eviction, name mask yes/no.
3. `docs/security/SECURITY-PRIVACY.md`: a row in the "Data route matrix" (section starting line 20) and a paragraph in "Persistence, erasure and secrets" (line 134).
4. `docs/design/DDD.md`: data definition, persistence and erasure of the clip folder.
5. `docs/design/KOHBOR-LAB.md`: new section 11.5 next to 11.4 (LAB-001).
6. Code comment `scoreboard_reader.rs:21-23` ("never stored"): amend to name the Lab exception, after the retry agent has finished and after approval.
7. `docs/domains/vision-risk/CARD.md` and `state.json` (PM writes, after the code lands).

## 3. Test plan (synthetic only; native and live are separate classes)

Unit tests inside `lab_debug_clips/mod.rs` with a temp dir root and an injected clock, no capture device:
1. Gate: without `KOHBOR_LAB_DEBUG_CLIPS=1` (or without `KOHBOR_LAB=1`) the service is not created, hooks are no-ops, no directory is created.
2. Ring bound: push 12 synthetic 620x730 frames; ring holds the last 8; bytes = 8 x 1,810,400.
3. Epoch change clears the ring; a pending trigger of the old epoch is discarded.
4. Frames older than 5 s are excluded from a clip.
5. Trigger + 2 post samples -> 10 PNGs + `clip.json`; PNGs decode (reuse `decode_test_png`) to the exact synthetic pixels (BGRA -> RGBA).
6. Post timeout: no post samples within 1.5 s -> clip with 8 frames, `post_frames_missing = 2`.
7. Non-blocking: worker busy (channel full) -> trigger skipped, counter +1, capture-side call returns immediately (pattern of `minimap_recorder` test at `mod.rs:378`).
8. Rate limits: per kind, per session (21st skipped), 10 s spacing, T4 30 s spacing.
9. T4 predicate: synthetic `PanelRowStat` arrays with flat-dark rows 4, 5, 6, 7 and coarse true/false -> fires only for 5 and 6 with coarse true.
10. Cap and eviction: pre-created clip directories with known sizes and sortable names -> oldest removed first until under cap; a non-matching file, a non-matching directory and a symlink/junction are never touched.
11. Partial: a failed write leaves no final directory; a stale `.partial` is removed at start; `.partial` bytes do not count as a saved clip.
12. Log: `lab_debug_clip_saved` has exactly the listed fields, all scalars, no value containing `\`, `/` or `:` path text (scoped test logger as in `logging.rs`).
13. Sidecar: contains no name/text field; `trigger.log_event`, `log_emitted`, `game_clock_s` equal the inputs.
14. Release gate (source scan, style of `kohbor-lab/tests/release_gate.rs`): the module declaration in `lab.rs` carries `#[cfg(feature = "lab")]`; every `debug_clips::` call in `capture_host.rs` is directly under `#[cfg(feature = "lab")]`; `cargo check -p kohbor-desktop` without features passes.
15. Cost (synthetic micro-benchmark, reported, not a gate): p50/p99 of the capture-side copy of one 1.81 MB frame; encode time per PNG.

Commands the implementer runs (per `tools/gate.py` workflow): `cargo test -p kohbor-desktop --features lab lab_debug_clips`, `cargo test -p kohbor-desktop` (no features), `cargo clippy -p kohbor-desktop --features lab -- -D warnings`, `cargo test -p kohbor-lab --test release_gate`. Never through a node_modules junction; never seed the cargo lane from another worktree (memory notes).

## 4. Risks

| Risk | Effect | Mitigation |
| --- | --- | --- |
| Privacy: names, avatars, other windows stored | Personal data of others on disk | Lab build + two env vars, off on every normal start, local only, deletable, documented; owner approves the amendment before any live use |
| Automatic eviction deletes Lab data | Contradicts the LAB-001 "never auto-delete" precedent | Owner decision; fallback stop-at-cap |
| Merge conflict with the scoreboard retry agent | Lost work in `capture_host.rs` | Wait for it to finish; 4 cfg-gated one-line hooks, no struct fields, no edit to `scoreboard_reader.rs` |
| Capture-thread latency | Display/analysis jitter | Only a memcpy at <= 3.3 Hz on the capture thread; encode on the worker; measure |
| Disk use | up to 1 GB | hard total cap; per-session and per-kind caps |
| Clip shows what the reader saw, not what the owner saw | Misreading | Sidecar records `overlays_visible_to_capture`, occluded rows, panel numbers |
| Diagnostic clip mistaken for evidence | False PASS | Sidecar and docs label it diagnostic; no acceptance use |
| Phase B texture churn (if B1 chosen) | GPU/CPU spikes | Recommend B2 or skip Phase B |
| No claim of the retry agent in the ledger | Implementer cannot see when it ends | Lead confirms completion before the implementer claims (see 5, step 0) |

## 5. Implementation brief (for an Opus implementer)

Step 0, wait and check. Do not start until the lead confirms the scoreboard retry agent has finished and its work is committed or handed over. On 2026-12-11 the ledger had no open claim naming `scoreboard_reader.rs` or `capture_host.rs` (latest scoreboard claims are done/closed); the worktree has a large uncommitted `capture_host.rs` diff. Run `git status` and `git diff --stat` on the target checkout; if `capture_host.rs` or `scoreboard_reader.rs` is still modified by someone else, stop and ask the lead.

Step 1, claim. One claim in `F:\kohbor-coord\claims\` (`vision-risk__lab-debug-clips.json`), write areas:
- `apps/desktop/src-tauri/src/lab_debug_clips/**` (new)
- `apps/desktop/src-tauri/src/capture_host.rs` (only the hook lines in `observe_scoreboard`)
- `apps/desktop/src-tauri/src/minimap_recorder/mod.rs` (visibility of `encode_png_bgra` and the `safe_directory*` helpers only)
- `apps/desktop/src-tauri/src/lab.rs` (module declaration, init, optional commands)
- optional, only with step 6: `apps/desktop/src-tauri/src/lib.rs` handler list (host-core; check host-core claims) and the demo-only stubs in `lab.rs:1033-1133`.
Not in scope: `scoreboard_reader.rs`, `contracts/**`, `docs/**` requirement/decision/privacy text, any frontend file. No commit, push or PR unless the lead says so.

Step 2, module skeleton (`lab_debug_clips/mod.rs`): `ClipFrame { pixels: Arc<[u8]>, width, height, stride, meta }`, `Trigger` enum (T1-T5 with `log_event`, `emitted`, `opening`, `game_clock_s`), `DebugClipService` behind `static OnceLock<Arc<..>>` with `initialize(data_dir) -> Result`, `service()`, capture-side free functions `on_scoreboard_sample(frame: &ScoreboardFrame, check: PanelCheck, event: EdgeEvent, read_due: bool, fresh_epoch: bool, session_epoch: u64, game_clock_s: Option<i64>, now: Instant)` and `trigger(Trigger, session_epoch, now)`. A `Mutex` held only for ring push/clone (never across I/O); worker thread `kohbor-lab-debug-clips` with `sync_channel(1)`; constants from section 2.7. Read the env var `KOHBOR_LAB_DEBUG_CLIPS` only in this module.

Step 3, encoder reuse: change `fn encode_png_bgra` (`minimap_recorder/mod.rs:1794`) and `safe_directory`, `safe_directory_if_present`, `safe_regular_file_if_present` (`1166-1190`) to `pub(super)`; call them as `super::minimap_recorder::...`. No behaviour change; its tests must still pass.

Step 4, `lab.rs`: after `lab.rs:10` add the gated declaration `#[cfg(feature = "lab")] #[path = "lab_debug_clips/mod.rs"] pub(crate) mod debug_clips;`. In `dev::initialize_saved` after the minimap recorder block (`lab.rs:90-97`), under `#[cfg(feature = "lab")]`, call `super::debug_clips::initialize(data_dir_path(app)?)` when `KOHBOR_LAB_DEBUG_CLIPS=1`; on error `log_warn!("lab", "lab_debug_clips_start_failed", ..)`. Log one `lab_debug_clips_enabled` info line (cap numbers only, no path).

Step 5, `capture_host.rs` hooks (re-locate by anchor text; line numbers will have moved):
- H1 after `let (event, read_due) = self.scoreboard.sample(open, now);` (now 4085): `#[cfg(feature = "lab")] crate::lab::debug_clips::on_scoreboard_sample(&frame, check, event, read_due, fresh_epoch, session_epoch, game_clock_s, now);` (must stay before `self.scoreboard_buffer.fill(0)`, now 4226; T4 is evaluated inside).
- H2 in `if let Some(suspect) = suspect { .. }` (now 4234): copy `suspect.opening` before the call, then after `self.log_false_open_suspect(..)` call `trigger(Trigger::FalseOpenSuspect { emitted: self.scoreboard_suspect.emitted, opening, game_clock_s }, ..)`.
- H3 in `if let Some(state) = roster_log { .. }` (now 4237): read `state.abstained_mask` before the move; after `log_roster_state` trigger T3 when non-zero with `self.scoreboard_roster_log.emitted`.
- H4 in `if let Some((scores, luma, panel, opening, confirmed)) = scores_log { .. }` (now 4240): after `log_slot_scores`, when `!confirmed` trigger T2 with `self.scoreboard_scores_log.emitted(false)` and `opening`.
Check field visibility (`emitted` fields are private to the file but accessed in the same file, fine). Add no fields to the worker struct.

Step 6 (optional, ask the lead first): Lab commands `lab_debug_clips_status` (counts, bytes, caps), `lab_debug_clip_save_now` (T5), `lab_debug_clips_open_folder` (Explorer, as `lab.rs:1007-1027`), control-window-only (`require_control_window`), registered in `lib.rs:1926-1944` and stubbed in the demo-only block. A Lab page button is a separate ui-overlay task.

Step 7, tests from section 3; then the commands listed there. Report actual results, measured copy/encode times as synthetic numbers, and the diff.

Step 8, hand-off: close the claim; in the report list the doc amendments of section 2.8 as proposals for the owner and the PM (card), and state that RTM rows wait for an approved requirement id. Do not enable the feature in a live match before the owner has approved the privacy amendment or said so in writing.

## 6. Open questions for the owner

1. Approve storing scoreboard crops that contain other players' names and avatars in Lab builds, local only (LAB-002 / DEC-LAB-DEBUG-CLIPS)?
2. At the 1 GB cap: evict oldest clips automatically, or stop (like the minimap recorder)?
3. Black out the player-name area (needs a measurement, may hide causes), or keep full pixels?
4. Phase B small whole-frame context: wanted after seeing Phase A clips? It needs a capture-native change.
5. Manual trigger: Lab button only, or also a global hotkey?
