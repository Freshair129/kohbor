---
domain: events-audio
tier: A
card_version: 4
verified_at_commit: 25120d82
verified_on: 2026-12-01
verified_by: "PM subagent (OpenBot), source read only; not human or owner approval"
---

# events-audio: event detection, arbitration, native audio, critical warning path

A map, not evidence. Decisions, requirements, contracts, code and tests outrank this card. If a line here disagrees with them, report the gap.

## 1. Purpose and boundary

- **Owns (write areas):** `crates/kohbor-events` (detector, arbiter, `kohbor-replay` tool), `crates/kohbor-audio` (pure audio owner, readiness, WAV decode), `crates/kohbor-audio-native` (WASAPI sink, Windows only), `crates/kohbor-lab` (dev-only event profile and replay sandbox), `crates/kohbor-recorder` (local OBS clip planner and protocol), and the host critical path in `apps/desktop/src-tauri/src/audio/`, `media/`, `host.rs`, `commands.rs`, `clock.rs` (OBS-001..005; `crates/kohbor-recorder`).
- **Must not touch:** `crates/kohbor-pack*` internals (`packs`); `intake.rs` admission, `status.rs`, `settings.rs` (`host-core`); `apps/desktop/src/**` (`ui-overlay`); shared contracts and generated files such as `contracts/event-catalog.json`, `docs/requirements/RTM.csv`, `package-manifest.json` (integration owner, AGENTS.md "Work policy").
- **Interfaces:**
  - `packs`: the host prewarm table is filled from `Store::resolve` (exact tier); the tier fallback rule lives in the host table.
  - `host-core`: detection runs inside the intake accept path; the engine hook takes a message and never waits.
  - `ui-overlay`: playback event, mute command, audio history, probe commands, runtime-status `media` and `events` domains.
  - `banner-lab`: consumes the event catalog; no banner file is shipped or committed.

## 2. Owner decisions (ids only; text in contracts/decisions.json)

- **Decided:** DEC-EVENT-AUDIO (decided 2026-11-30), DEC-HEALTH-DANGER, DEC-CRITICAL-MEDIA, DEC-PACK-AUDIO-OPTIONAL-VISUAL, DEC-BANNER-LAB-STYLE (consumer side only), DEC-EVENT-RUNE-SPAWN, DEC-MULTI-PACK, DEC-HERO-PACK-SNIPER-ULT, DEC-LAB-GATE (`crates/kohbor-lab`), DEC-RISK-DETAIL (host side: `apps/desktop/src-tauri/src/host.rs` plays the test cue), DEC-LAB-UI-EVIDENCE, DEC-LAB-MATCH-RECORDER (decided 2026-12-23).
- **Decided:** DEC-NATIVE-EVIDENCE (decided 2026-12-13; defines separate evidence classes and hash-bound native/live receipts, without claiming results) (`contracts/decisions.json`).
- **Open:** DEC-INTERFACES, DEC-PACK-CRYPTO, DEC-LAB-LOGIC (Lab tier-2 conditions).
- **Deferred:** DEC-PACK-BANNER-ADDON.
- Agent decisions in the S3-5 design (P1..P8) have no DEC id: see section 4.

## 3. Now / Next / Blocked

- Event intake, arbitration, host wiring and the `kohbor-lab` profile/replay sandbox map to `apps/desktop/src-tauri/src/intake.rs`, `apps/desktop/src-tauri/src/host.rs`, `crates/kohbor-events`, `crates/kohbor-lab` and [EVENT-AUDIO-SPEC](../../design/EVENT-AUDIO-SPEC.md).
- Objective timing implementation and its patch-versioned table map to `crates/kohbor-events/src/objectives.rs`, `crates/kohbor-events/data/objective-timings.json` and `apps/desktop/src-tauri/src/objectives/` (ALERT-008).
- Own-hero ultimate event detection maps to `crates/kohbor-events/src/ultimate.rs` (DEC-HERO-PACK-SNIPER-ULT).
- Lab full-match recording takes admitted payloads from the existing intake; it is Lab-only, diagnostic, and native evidence is NOT_RUN (LAB-004; DEC-LAB-MATCH-RECORDER).
- Critical-media readiness and its authorized-media gate map to DEC-HEALTH-DANGER, DEC-CRITICAL-MEDIA and ALERT-007.
- `first_blood` is an unresolved catalog/code conflict, see Q-EA-2 (DEC-EVENT-AUDIO; `contracts/event-catalog.json`; `apps/desktop/src-tauri/src/intake.rs`).
- Catalog entries marked `proposed_unavailable` remain unavailable pending detector captures; catalog status alone is not live evidence (DEC-MULTI-PACK; `contracts/event-catalog.json`).
- Device, acoustic and current-build owner/native acceptance remain pending in [SPRINT-ROADMAP](../../delivery/SPRINT-ROADMAP.md) (DEC-NATIVE-EVIDENCE; QUALITY-001).
- Command names and contract ownership remain open under DEC-INTERFACES.
- Unverified: this refresh sampled selected diffs after `25120d82`; changed-artifact diffs and all code/test claims were not read completely, so this card remains stale (docs/domains/events-audio/state.json).

## 4. Open questions (no DEC id)

- Q-EA-2 (owner: product owner, raised 2026-12-01): `contracts/event-catalog.json` lists `first_blood` as active, `apps/desktop/src-tauri/src/intake.rs` keeps it unavailable, and the DEC-EVENT-AUDIO safe interim says unavailable. Unresolved; not decided here (DEC-EVENT-AUDIO).
- Q-EA-1: Do the S3-5 section 12 items P1..P8 (mute not persisted, probe failure blocks readiness but not audio, all clips prewarmed, same-tick ordinary event plays when the critical clip is unmapped, probe tolerance, extra `media-src` CSP entry and others) need an owner acknowledgement or a DEC id? Owner: product owner. Raised: 2026-11-12 (S3-5 design date; docs/design/S3-5-HOST-CRITICAL-PATH.md section 12).

## 5. Artefacts (machine list: state.json)

- Spec: `docs/design/EVENT-AUDIO-SPEC.md` (catalog, tiers, arbitration, priority matrix, outcome reasons, formats); `docs/design/S3-5-HOST-CRITICAL-PATH.md` (threads, lanes, prewarm, probe, readiness, tasks 5a..5l, 6a, 6b, S3-7).
- Dev-only event-logic Lab: `docs/design/KOHBOR-LAB.md`, `crates/kohbor-lab`.
- Spike: `docs/delivery/spikes/S3-1-AUDIO-SPIKE.md` (WASAPI choice; silence-only observations). Standalone workspace `spikes/audio/`.
- Local event recap and playback outcome contract: [EVENT-AUDIO-SPEC](../../design/EVENT-AUDIO-SPEC.md#local-match-recap); separate from own-match history (MEM-006).
- Backlog: S1-* and S3-* rows in `docs/delivery/SPRINT-ROADMAP.md`.
- Contracts and fixtures: `contracts/event-catalog.json`, `contracts/audio-outcome.schema.json`, `fixtures/health-danger-golden.json` (replayed by `tools/validate_spec.py`).
- Evidence: `docs/delivery/evidence/objective-timers-live/README.md` (owner-observed live run of the map-objective card on integ 9c96013; receipt PASS for its named scenario only).
- Code: `crates/kohbor-events`, `crates/kohbor-audio`, `crates/kohbor-audio-native`, `apps/desktop/src-tauri/src/{audio,media}`.
- Related Lab scoreboard clip code maps to `apps/desktop/src-tauri/src/lab_debug_clips/` and `apps/desktop/src-tauri/src/lab.rs` (`docs/design/KOHBOR-LAB.md`).
- OBS-001..004 clip planning and OBS WebSocket protocol/guard/health logic map to `crates/kohbor-recorder`; OBS-005 has no implementation reference yet (contracts/requirements.json).
- Lab full-match recorder implementation maps to `apps/desktop/src-tauri/src/lab_match_recorder/`, with intake and Lab wiring in `apps/desktop/src-tauri/src/intake.rs` and `lab.rs` (LAB-004; DEC-LAB-MATCH-RECORDER).
- A Lab recording is `gsi.jsonl.gz` (header `schema_version` 2), flushed per payload; limits count bytes on disk; `tools/lab_timeline.py` also reads version 1 `gsi.jsonl` (LAB-004; `docs/design/KOHBOR-LAB.md`).
- A recording leaves out `previously`, `added` and every minimap mark that is neither a hero nor a lane creep, and its header says so under `omitted` (DEC-LAB-RECORDING-NO-REPEATS; `apps/desktop/src-tauri/src/lab_match_recorder/slim.rs`).
- Lab UI evidence sets (pure core W2, topology probe W3, viewer renderer W9 and whole-monitor screen copy W4 and view capture W5 through WebView2 with a monitor-crop fallback, and the W6a service core (worker thread, saved switch, set writing, Windows monitor and Dota adapter); wired into the Lab host by W6b: six Lab commands, host adapters, phase and draft-screen hooks; W7 adds the strict renderer-report command and the renderer reporter, Lab panel and header chip under `apps/desktop/src/lab/`; W6c adds the host-observed window, topology, state-disagreement and renderer-silence triggers (`watchers.rs`, `observer.rs`); W10 adds the release-gate source scan (`apps/desktop/src-tauri/tests/lab_ui_evidence_release_gate.rs`); the hotkey is not built, Kohbor-side images are taken while no other player's name can be shown, guarded by that test (KOHBOR-LAB.md 11.6), and none of it has run natively) map to `apps/desktop/src-tauri/src/lab_ui_evidence/`, one declaration in `apps/desktop/src-tauri/src/lab.rs` and `apps/desktop/src/lab/` (LAB-003, DEC-LAB-UI-EVIDENCE).
- Lab full match recorder (LAB-004): one folder per played game with the redacted GSI payloads, the run id and the Kohbor and Dota builds; off by default; fed by a tap in the intake accept path; native evidence NOT_RUN (`apps/desktop/src-tauri/src/lab_match_recorder/`, `docs/design/KOHBOR-LAB.md` section 11.7).
- LAB-004 timeline tool: `tools/lab_timeline.py` (build, query, report) with its schema and signal table; reports signals only, never a pass or fail; `/kohbor-test` runs it; synthetic evidence only (`docs/design/KOHBOR-LAB.md` section 11.7; TP-21).
- Related mixer apply logging maps to `apps/desktop/src-tauri/src/mixer/`; this module is outside this card's listed write areas (`apps/desktop/src-tauri/src/mixer/mod.rs`).

## 6. Traps and lessons

- Admission code (clock, lanes, resolve, outcome, engine, slot sink) must hold no file, network, lock, blocking call or panic source. Three lexical source guards enforce it (`host.rs`, `audio/lanes.rs`, `audio/tests_engine.rs`); they match text, so a primitive behind another name is not caught. S3-5 section 10.
- Never start the application or open the real data directory in a test: use a fake boxed sink and a temporary store root. The single-instance guard runs before `run()`. S3-5 section 1 "Instance guard".
- Evidence classes stay apart. T3' is the buffer accepted into the sink hand-off, not sound; `latency_probe` and harness numbers never count toward QUALITY-001; native-silence runs prove no acoustics. S3-5 section 10; EVENT-AUDIO-SPEC section 3; S3-1 spike "Not measured".
- `hero.alive` is not a death signal: it went false without a death in recorded sessions. Deaths come from `player.deaths`, streak from `player.kill_streak`. EVENT-AUDIO-SPEC section 2 (E-3, E-5 replay).
- An unconfirmed detector must not silence a confirmed event: unavailable events are removed before ordinary arbitration. A chosen clip that is invalid is `invalid_media`, never replaced by a weaker tier or another event's clip. S3-5 section 2; EVENT-AUDIO-SPEC sections 2 and 7.1.
- Tier lookup is split: the store resolves one exact tier; the host table applies "highest bound tier not above, else tier-less". Do not move the fallback into the store. EVENT-AUDIO-SPEC 7.1; S3-5 section 2.
- The WASAPI sink never reopens after device loss, keeps the old endpoint after a default-device change, blocks in `start()` and joins in `Drop`; open and drop it only on the device supervisor thread. `kohbor-audio-native` compiles on Windows only. S3-5 F5 and section 8.
- Review by reading found a blocker the step-boundary tests could not see (a device may outlive the deadline), which produced the single-slot Sink contract: keep a read-only review before the lead's diff read on every R2 slice. docs/governance/records/2026-12-26-agent-workflow-sprint-observations.md section 7.4; SPRINT-ROADMAP backlog S3-2..S3-3.
- After any dependency edit read `git diff Cargo.lock`: an offline edit once downgraded 11 unrelated packages. One writer per crate: two workers in one crate break each other's build. docs/governance/records/2026-12-26-agent-workflow-sprint-observations.md section 7.4.
- Mute silences C1 to C6 (C6 is the interface sound class added 2026-12-19, VOICE-006) and reports AUDIO_MUTED; a separate keep-safety-audible option would be a new feature and is not proposed. Acoustic acceptance runs unmuted. EVENT-AUDIO-SPEC section 4.

## 7. Who may write, how to claim, how to ask

- **Write:** one session holds the claim for a write area; one writer per crate; workers never edit this card, they report what it needs (docs/domains/README.md section 4; AGENTS.md "Work policy"). No charter exists for this domain, so no delegated approval.
- **Claim:** open a claim in the coordination ledger before the first write and close it at task end (docs/domains/README.md section 4).
- **Ask:** card, then a read-only consultant, then the active claim holder, then the owner (docs/domains/README.md section 3).
- **Owner only:** authorization and rights of any critical clip (DEC-CRITICAL-MEDIA), hardware sessions for device loss and acoustic latency, mute semantics, ranks, any new event, and each objective timing row (`confirmed_by_owner` in the timing table) (DEC-EVENT-RUNE-SPAWN).
