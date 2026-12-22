# Slice plan draft: passive voice indicator (UI-045) and interface sound (C6 of VOICE-006), 2026-12-20

Status: **DRAFT for the owner to read. Nothing in this record is approved, dispatched or built.** It is a planning record written by the lead agent (governance-change route) after the owner answered "ร่างแผน slice". It changes no requirement, acceptance criterion, threshold, SDP or SPRINT-ROADMAP text, and it makes no worker brief. Evidence class of every statement about code: **source reading** of `main` at `c0f5eb26` (file names, enum and function names, a few lines); nothing was built or run, and every evidence class of UI-045 and the C6 rules of VOICE-006 stays **NOT_RUN**. The agent that wrote this is not the owner; this is not an approval, an agent review or a delegated approval.

What is being planned: the requirements already in the baseline, applied 2026-12-19 and 2026-12-20 (DEC-VOICE-ORB-APPLY-20261219, DEC-VOICE-ORB-O5-O8-20261220, DEC-VOICE-ORB-O12-O14-20261220, DEC-VOICE-ORB-O16-O18-20261220): UI-045 (ring on the edge orb), the UI-009 exception sentence, the C6 sentences of VOICE-006, and class C6 in `docs/design/EVENT-AUDIO-SPEC.md` (0.3.12). Records: `2026-12-18-cr-voice-orb-ring-and-interface-sound.md`; the owner's build order is in `coord:design/voice-ingame-interaction-20261216/OWNER-DECISIONS.md`.

## 1. Gates that apply to every slice

- **Owner go-ahead per track.** The owner's 2026-12-17 "เริ่มได้" released build-order item 1 only. Each track below needs its own go-ahead in chat before a claim is opened for code. The 2026-12-15 instruction (no voice try-out until the other pending features are done) is unchanged: every slice here is code and synthetic tests; no slice runs the microphone or a real voice turn.
- **Sounds first for C6.** The owner answered O-18 "yes": the C6 build waits until the owner has chosen the sounds (open, got-it, no, blocked). The character of the sounds is the owner's taste; they are original (rights are the owner's rights team's). The ring does not wait for sounds.
- **One writer per file area, claims per domain** (`ui-overlay`, `events-audio`, `local-voice`; `host.rs`, `audio/lanes.rs` and `commands.rs` need the `events-audio` claim per the local-voice card). Contract, schema and generated-file edits stay with the integration owner. Tests first (Terra), then code (Luna), then a read-only review; the lead reads every R2 hunk. Model and effort follow `AGENT-WORKFLOW.md` and the token-economy rule (cheapest model that fits).
- **Evidence classes stay apart.** Source and synthetic tests never close a native, live or acoustic row. RTM `implementation_refs` are refreshed per slice; `evidence_refs` get a receipt only when a run exists.

## 2. Track A: the ring (UI-045), `ui-overlay`

| Slice | Work | Model, pattern, risk (proposed) | Evidence | Depends on |
| --- | --- | --- | --- | --- |
| A-1 | Failing tests in `apps/desktop/tests/orb-model.test.ts` for a pure ring function in `orbModel.ts`: closed voice state (listening, working, speaking, failed, cold, unknown) plus the gates (in a match, Dota foreground, not exclusive fullscreen, orb enabled, critical-alert lock, turn started by the player, reduced motion) give a ring shape; unknown gives no ring; the ring width is one constant for every state; the cold arc exists only in a player-started turn; after an alert lock the ring returns only with the next turn | Terra, T-L-R 1, R1 | synthetic | go-ahead |
| A-2 | The closed-name feed: an in-app event from the voice live host to the orb window carrying closed state names only (DEC-VOICE-ORB-O12-O14-20261220; no `runtime-status` field, no schema change); the alert lock is taken in the same admission as the critical cue and never delays it. Files to confirm: `src-tauri/src/voice/live.rs`, `src-tauri/src/orb/mod.rs`, `orb/host.rs`; the alert admission side belongs to `events-audio` | Luna, T-L-R 2, **R2** (alert path) | synthetic | A-1 |
| A-3 | The render: `OrbStage.tsx` and `orb.css` draw the five states with shape and motion (solid ring, rotating arc, still arc, one warning flash, thin dim arc), a static arc under reduced motion, no hit region, outermost 8 px click-through, no text. Render test in the style of `voice-hud-render.test.ts` | Luna, T-L-R 2, R1 | synthetic | A-1 (A-2 for the live feed) |
| A-4 | Read-only review of A-2 and A-3, then the lead reads the A-2 hunks that touch the alert lock | Terra review (T-L-R 3), Lead | source | A-2, A-3 |
| A-5 | Native and acoustic runs: borderless and exclusive fullscreen, Dota foreground, click-through of the outer 8 px, PROTECTED_REGIONS clearance on the owner's display, critical cue deadline while a turn is active; real-turn behaviour | **Owner**; harness by Terra if wanted | native, acoustic | A-4; **blocked by the 2026-12-15 no-try-out instruction** |

A-1 and A-3 touch disjoint files and can overlap once A-1 has merged its interface. A-2 touches voice files and is serialized with Track B slice B-4.

## 3. Track B: interface sound (C6), `events-audio` then `local-voice`

| Slice | Work | Model, pattern, risk (proposed) | Evidence | Depends on |
| --- | --- | --- | --- | --- |
| B-0 | The owner chooses and supplies the four sounds (open, got-it, no, blocked), original, with a rights statement; where the files live (bundled in the app or in a pack) is an owner question, see section 5 | **Owner** | n/a | none; blocks B-1 to B-4 per O-18 |
| B-1 | Failing tests from the EVENT-AUDIO-SPEC C6 table: C6 on idle plays; drops `critical_active` against C1 and C2; drops `channel_busy` against C3 to C6; every other class preempts a playing C6 without a fade; never queued; mute drops it with `muted`; reason names are closed; no audio outcome record exists for C6 and `contracts/audio-outcome.schema.json` is unchanged. In `crates/kohbor-audio/tests/owner_matrix.rs`, `owner_state.rs`, `contract.rs` | Terra, T-L-R 1, R2 | synthetic | B-0 |
| B-2 | `AudioClass` gets the sixth class (`crates/kohbor-audio/src/owner.rs`: variant, `as_str`, matrix, doc comment, mute branch); the engine gets its own admission path for an event-less sound that plays under the process master gain and global mute (`apps/desktop/src-tauri/src/audio/engine.rs`, `lanes.rs`; reading of 2026-12-20: the voice-clause path queues by generation and cannot carry C6); the recap leaves C6 out (`recap.rs`); the reason is written as a log line only (`outcome.rs` untouched except to prove no record is made) | Luna, T-L-R 2, **R2** (shared audio owner, critical path) | synthetic | B-1 |
| B-3 | Review of B-1 and B-2, then the lead reads the hunks that cut C6 and the critical admission: the cut must not delay, fade or follow the critical cue | Terra review (T-L-R 3), Lead | source | B-2 |
| B-4 | The trigger points on the voice side (`apps/desktop/src-tauri/src/voice/`): open when the microphone opens, got-it, no, blocked; each is a request that is dropped, never queued, when any class is active (including a spoken answer, default of O-10); wiring of the owner's four sounds | Luna, T-L-R 2, R2 | synthetic | B-3, B-0 |
| B-5 | The VOICE-006 acceptance run: native (digital silence and device) and acoustic (urgent cue deadline while C6 plays or is requested) | **Owner**; harness by Terra | native, acoustic, live | B-4; **blocked by the no-try-out instruction** |

## 4. Order, and what is left out

- **Recommended order: Track A first.** The owner's list puts earcons before the ring, but C6 is blocked by B-0 and the ring is not. A-1, A-3, A-2, A-4 can run while B-0 waits. Track B starts when B-0 is done; B-4 and A-2 never run at the same time (both write under `voice/`).
- **Not in this plan:** build-order item 2 (draining "new" mark, "try it" in voice settings), item 5 (match-start warm-up), the counter "reason spoken once per match" (waits for B-4), and the three paused advice intents.
- **Documents each slice touches when it merges** (the integrator serializes them): RTM `implementation_refs` of UI-045, UI-009 and VOICE-006; `docs/quality/TEST-PLAN.md` and `UAT-PLAN.md` only if a procedure wording must change; the domain cards and `state.json` of `ui-overlay`, `events-audio`, `local-voice`; `package-manifest.json` by `tools/update_manifest.py`.
- **SDP and SPRINT-ROADMAP are not edited here.** If the owner approves this plan, entering the slices into the roadmap is a separate edit by the integration owner.

## 5. Questions for the owner

| # | Question | Lead's recommendation (a reading, not a decision) |
| --- | --- | --- |
| Q-1 | Go-ahead for Track A (A-1 to A-4, code and synthetic tests only, no voice try-out)? | Yes; it does not wait for sounds |
| Q-2 | Where do the four sounds live: bundled in the app, or in an announcer pack with its own rights record? | Bundled and original, because C6 carries no event and a pack carries event clips |
| Q-3 | Who makes the sounds and by when? | The owner's call; the plan only waits for B-0 |
| Q-4 | May Terra write the B-1 tests before B-0, since the matrix does not depend on the sound character? | No, keep the owner's O-18 order unless the owner releases it |

## 6. Not in this record, and not verified

- No worker brief, claim for code, branch or worktree exists for any slice; no slice was dispatched.
- Risk tiers, patterns and models are proposals under `AGENT-WORKFLOW.md`; the lead did not re-read that document's tier table for this draft.
- File names come from a read of the tree and the 2026-12-20 source reading (DEC-VOICE-ORB-O12-O14-20261220); the implementer must confirm them by reading the code. Nothing was run.
- All native, live and acoustic evidence of UI-045 and VOICE-006 remains NOT_RUN.
