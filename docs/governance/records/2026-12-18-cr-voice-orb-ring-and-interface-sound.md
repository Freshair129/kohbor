# CR draft: passive voice indicator (orb ring) and interface-sound audio class, 2026-12-18

Status: **APPLIED 2026-12-19** on the owner's instruction "แก้ requirement จริงตามร่างได้เลย" (DEC-VOICE-ORB-APPLY-20261219): UI-045 (the draft's UI-041 was taken), the UI-009 sentence, the VOICE-006 extension and EVENT-AUDIO-SPEC C6 are in the baseline; O-5 and O-8 were left out at first and then answered on 2026-12-20 (DEC-VOICE-ORB-O5-O8-20261220: fixed ring width; C6 is a log line only); open points took the defaults named in that decision. The text below is kept as drafted and is history. **Original status line:** DRAFT for the owner to read. Nothing in this record was applied and nothing was approved. Drafted by an agent (governance-change route, tier T3 of `docs/delivery/AGENT-WORKFLOW.md` section 10) in a side session of the lead, on branch `claude/intelligent-jones-6faa72`. It edits no requirement, no acceptance criterion, no threshold and no design document: `contracts/requirements.json`, UI-009 itself, `docs/design/EVENT-AUDIO-SPEC.md`, the SRS, the RTM, `acceptance/scenarios.feature`, `contracts/audio-outcome.schema.json` and all code are unchanged. Every quoted block below is **proposed text for the owner to read**, not a requirement. Evidence class of every statement about code or documents: **source reading** of `main` at `78a4bb9b`; nothing was run.

Origin: `docs/governance/proposals/CR-VOICE-INGAME-ORB-AND-INTERFACE-SOUNDS-PROPOSAL.md` (sections 2 to 4) and `DEC-VOICE-INGAME-INTERACTION-20261216`. The spec of the ring is section 1 of `coord:design/voice-ingame-interaction-20261216/SPEC.md`.

## 1. Is a change request needed? Yes

- UI-009 says the orb "shall reveal only after the pointer rests in its hot zone for the reveal dwell" and "shall never ... appear outside a match, without Dota foreground, or in exclusive fullscreen". A ring shown because the talk key is held is a second reveal cause, so it changes UI-009's behaviour or needs a requirement of its own.
- `EVENT-AUDIO-SPEC` section 4 (approved with DEC-EVENT-AUDIO, 2026-11-30) has five classes and no class for a sound that carries no event. The same five classes are in code (`AudioClass` in `crates/kohbor-audio/src/owner.rs`).
- DOCUMENT-CONTROL section 4 (change control) and AGENT-WORKFLOW section 10 tier T3 (new behaviour: the owner decides first, then a decision record, then the change). The procedure of DOCUMENT-CONTROL for a behavioural change is: record the decision, update PRD/SRS and the structured counterparts together, regenerate the views. That is the **apply** step. This record is the step before it (the draft the owner reads), the same form as `2026-12-16-cr-header-chips-dota-closed.md`, so nothing in the procedure forbids it. No conflict was found that would require stopping.

## 2. What the owner said, and what is a reading

Owner words, 2026-12-18, in chat to the lead session, in reply to the three questions of section 4 of the proposal: **"ตามที่แนะนำ"**. Recorded as `DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218` (`contracts/decisions.json`, `docs/governance/DECISION-LOG.md`).

The lead's reading (not the owner's words), used as the brief for this draft:

| Question | Reading |
| --- | --- |
| 1. Point A, orb ring against UI-009 | A2: a new requirement for the passive voice indicator, plus a one-line exception pointer in UI-009 |
| 2. Point B, interface sounds | B1: a sixth class "interface sound" in EVENT-AUDIO-SPEC section 4 |
| 3. May an agent draft the text | Yes; the draft comes back to the owner for reading before any code |

Unchanged: the owner's instruction of 2026-12-15 (no voice try-out until the other pending features are done). The earcon sounds themselves are the owner's taste and are not chosen here.

## 3. Part (a): new requirement for the passive voice indicator (draft)

Proposed id: **UI-041** (provisional). **OPEN O-1:** UI-041 is the next unused UI number on `main` today, but another change request that is in flight on a different branch (`governance__analytics-profile-views-cr-20261218`) may take UI numbers first; the id is assigned by governance at apply time. The family could also be VOICE (next free: VOICE-008); the choice is governance's.

Draft row, in the shape of `contracts/requirements.json` (fields not listed follow UI-009):

| Field | Draft value |
| --- | --- |
| `title` | Passive voice indicator on the edge orb |
| `module` / `scope` / `priority` | ui / extension / extension (same as UI-009; the orb is optional). **OPEN O-2:** voice itself is MVP P0; whether the indicator inherits UI-009's scope or VOICE's is the owner's call |
| `target_milestone` | M5 (the voice milestone; UI-009 is M3). **OPEN O-2** |
| `basis` / `decision_basis` | owner_decision / DEC-VOICE-INGAME-INTERACTION-20261216; DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218; DEC-EDGE-ORB |
| `product_need_ids` | PN-013 (orb status) and PN-006 (voice turn state). **OPEN O-3:** PN mapping is governance's; if accepted, `requirement_ids` of PN-013 and PN-006 in `contracts/product-needs.json` and the PRD need table change with it |
| `design_component_ids` | CMP-READMODEL (primary), CMP-ALERT, CMP-VOICE |
| `diagram_ids` | DGM-002, DGM-009, DGM-017 (to be checked against their guard notes at apply) |
| `open_decisions` | DEC-INTERFACES, DEC-NATIVE-EVIDENCE (as UI-009) |

**Statement (proposed text):**

> While a voice turn is active, the optional edge orb window shall show a passive voice indicator, a ring around the orb disc, without the pointer dwell that reveals the orb. The indicator uses shape and motion, never colour alone: a solid ring while the push-to-talk key is held and the microphone is open; a rotating arc after release while the turn is decoding or answering; a still arc while the answer is spoken; one flash in the warning style when the turn fails; and a thin dim arc while the local voice models are cold or loading. With reduced motion the arc is static. [OPEN O-5: the ring width follows the microphone level.] The indicator takes no click and no keyboard focus, adds no hit region, and leaves the outermost 8 px click-through in every state. It shall never show transcript, answer text or any other content. It shall not appear outside a match, without Dota foreground, in exclusive fullscreen, or when the orb is disabled in Settings; it shall never cover PROTECTED_REGIONS. A qualified critical alert locks the indicator in the same admission without delaying the critical cue. The indicator adds nothing to logs, status or events beyond the closed voice state names (VOICE-005). The indicator does not replace the microphone state shown in the control window and the open sound.

**Failure behaviour (proposed text):**

> Unknown or unavailable voice state shows no ring; it is never shown as ready or listening. If the orb window cannot guarantee click-through or safe placement, the indicator is hidden. If the host cannot tell that Dota is in the foreground, the indicator is hidden. The indicator never opens, closes or reports the microphone by itself (VOICE-001 is unchanged).

**Acceptance (proposed text), id `AC-UI-041`:**

- Given: a supported Windows borderless live or bot match with Dota foreground, the orb enabled, local voice opted in, and a fake voice host that can produce each closed voice state;
- When: the tester holds, releases, fails and cancels turns, resizes and moves the game window, switches to exclusive fullscreen and away from Dota, disables the orb in Settings, turns reduced motion on, and admits a qualified critical alert during a turn;
- Then: the ring shows listening, working, speaking, failed and cold states with the shape and motion defined above; no ring pixel intersects PROTECTED_REGIONS; the ring takes no click or focus and the outer 8 px pass clicks through; nothing is shown outside a match, without Dota foreground, in exclusive fullscreen or with the orb disabled; the critical cue meets its acoustic deadline while the indicator locks in the same admission; reduced motion shows a static arc; logs and status carry closed state names only and no speech, text or audio content; unknown voice state shows no ring.

**Evidence rows (all NOT_RUN):**

| Evidence class | Status | Note |
| --- | --- | --- |
| synthetic (model and state-machine tests with a fake voice host) | NOT_RUN | no test exists |
| native (borderless and exclusive-fullscreen behaviour, click-through, PROTECTED_REGIONS clearance on the owner's display) | NOT_RUN | |
| live or acoustic (critical-alert lock with the cue deadline) | NOT_RUN | **OPEN O-4:** whether the required classes are synthetic, native, live or synthetic, native, acoustic (UI-009 uses acoustic for the cue deadline) |

`implementation_refs` and `evidence_refs` stay empty until code exists. Procedure ids proposed: TP-05, TP-06, UAT-05, UAT-06 (**OPEN O-4**).

**Limits that follow, kept from the proposal (the lead's reading of UI-009, not the owner's words):** not in exclusive fullscreen or without Dota in the foreground (so it cannot be the only microphone indicator: the open sound and the control window remain); never over `PROTECTED_REGIONS`; locked by a qualified critical alert; closed state names only in logs (VOICE-005). All four are in the statement above. **OPEN O-6:** whether "ตามที่แนะนำ" confirmed these four limits as written, or only the options A2 and B1.

## 4. Part (b): UI-009 exception pointer (draft, one line)

Append one sentence to the `statement` of UI-009 (after "...and shall accept clicks only once revealed."):

> The one exception is the passive voice indicator of UI-041, which takes no input and keeps every other limit of this requirement.

Everything else of UI-009 stays: the dwell rule for everything interactive, the 8 px click-through, no keyboard focus, no PROTECTED_REGIONS, the foreground and exclusive-fullscreen limits, the critical-alert lock and the Settings off switch. The acceptance text AC-UI-009 is **not** changed in this draft. **OPEN O-7:** whether AC-UI-009 should also carry a cross-reference to AC-UI-041 (the proposal says only "a one-line exception pointer"). `docs/design/UX-SPEC.md` "Edge orb (UI-009, UI-011)" would need one matching sentence at apply (not drafted).

## 5. Part (c): sixth class "interface sound" in EVENT-AUDIO-SPEC (draft)

Where: `docs/design/EVENT-AUDIO-SPEC.md` section 4 and section 5. The text below replaces nothing outside these two sections. The version, `updated` and change history of the document would be bumped at apply.

**Section 4, first paragraph and class table (proposed text):**

> Native audio owns one output path with six classes, highest first:
>
> | Class | Members | Source of ordering |
> | --- | --- | --- |
> | C1 critical | `risk_alert`, `health_danger` | MP-02, ALERT-001 |
> | C2 correction | `risk_revision` | Critical policy (FEATURE-CATALOG) |
> | C3 notice | `enemy_missing` | ALERT-006: dropped while critical audio is active |
> | C4 ordinary | Voiced ordinary events (§2) | MP-02 |
> | C5 voice | Voice answers and advice speech (Normal) | VOICE-006: preemptible by the announcer and by critical audio |
> | C6 interface sound | Short non-verbal sounds that carry no event and no content (the voice turn sounds: open, got-it, no, blocked) | Lowest priority; never queued |

**Matrix (proposed text).** Existing cells are unchanged; the new column C6 (active) and the new row C6 (incoming) are shown in bold.

| Incoming \ active | idle | C1 | C2 | C3 | C4 | C5 | **C6** |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C1 | play | preempt if a different episode; otherwise drop `cooldown` | preempt | preempt | preempt | preempt | **preempt** |
| C2 | play | queue (latest only, TTL 3,000 ms) then play; drop `critical_active` on expiry | preempt (newer revision) | preempt | preempt | preempt | **preempt** |
| C3 | play | drop `critical_active` | drop `critical_active` | drop `channel_busy` | preempt | preempt | **preempt** |
| C4 | play | queue (one slot, higher rank wins, TTL 3,000 ms) then play; drop `critical_active` on expiry or replacement | queue (one slot, higher rank wins, TTL 3,000 ms) then play; drop `critical_active` on expiry or replacement | drop `channel_busy` | strictly higher rank: preempt with fade†; equal or lower rank: drop `channel_busy` | preempt | **preempt** |
| C5 | play | wait* | wait* | wait* | wait* | supersede (VOICE-003) | **preempt** (OPEN O-9) |
| **C6** | **play** | **drop `critical_active`** | **drop `critical_active`** | **drop `channel_busy`** | **drop `channel_busy`** | **drop `channel_busy`** | **drop `channel_busy`** |

Rules added under the matrix (proposed text):

> **C6 interface sound.** It has the lowest priority. It is never queued: a C6 request that finds any other class active, including another C6, is dropped at once with the outcome reason shown in its row. A C6 request has no time to live and no replacement. A C6 sound never delays, preempts or fades another class; when C1 to C5 is admitted while a C6 sound plays, the C6 sound is cut at once without the C4 fade and ends `preempted`. A C6 sound carries no event, no variant, no media package and no content, and never enters the match recap.
>
> **Mute.** The global mute silences C1 through C6; each silenced C6 request records `muted`. (Today's text: "silences C1 through C5".) Mute behaviour for C1 to C5, the `AUDIO_MUTED` readiness reason and the unmuted acoustic acceptance are unchanged.
>
> **Mixer channel.** A C6 sound plays on the Kohbor channel of the orb mixer (UI-011, MEDIA-009), so that channel's level and mute apply to it and Focus mode never lowers it.

**Section 5, outcome reasons (proposed text):** no new outcome reason. A C6 request records `admitted`, `preempted`, `channel_busy`, `critical_active` or `muted`, with the meanings above, and the table gains one sentence: "`channel_busy`: Dropped per the priority matrix, including a C6 interface sound that finds any class of C3 to C6 active; `critical_active`: also a C6 interface sound that finds C1 or C2 active." An outcome of an interface sound has `event_type` null (the schema already allows null) and an `audio_class` of `interface`. **OPEN O-8:** `audio_class` in `contracts/audio-outcome.schema.json` has no such value today, so recording C6 outcomes is an additive change to that contract (compatible addition, minor version, DOCUMENT-CONTROL section 4); alternatively C6 may log without an outcome record, as the Blink booster does. The owner or the integration owner chooses.

**Open points of this part:**

- **OPEN O-9:** whether a voice answer (C5) that starts while a C6 sound plays preempts it (drafted) or waits for the sound's end (at most 120 ms by the spec's target).
- **OPEN O-10:** a C6 request while the previous turn's spoken answer is still playing (C5 active): drafted as dropped `channel_busy`. A new key press supersedes the old turn (VOICE-003); the order in which the old answer is cancelled and the new open sound is requested decides whether the sound plays. The SPEC does not settle it.
- **O-11 (answered 2026-12-18, DEC-VOICE-ORB-O6-O11-20261218):** requirement home. The owner chose to extend VOICE-006 (Priority preemption), not a new requirement and not MEDIA-005. The extension text is drafted in section 5.1 (agent draft, 2026-12-18); the owner reads it before any edit of `contracts/requirements.json`.
- **O-12 (source reading 2026-12-20, DEC-VOICE-ORB-O12-O14-20261220):** whether the Kohbor mixer channel can carry a sound that has no event (not verified; proposal section 6).
- **O-13 (source reading 2026-12-20, DEC-VOICE-ORB-O12-O14-20261220):** whether global mute silences the voice lane today (not verified; the SPEC says so for C6 only by this draft).

### 5.1 Part (c2): VOICE-006 extension for the C6 rules (draft, added 2026-12-18)

Owner choice (O-11, DEC-VOICE-ORB-O6-O11-20261218): the rules of the sixth class live in VOICE-006 (Priority preemption). The text below is **agent draft**. `contracts/requirements.json` is not edited. Today's row, for comparison: statement "Voice answers shall use Normal priority, preemptible by announcer and critical audio; critical preemption shall not wait on Voice locks."; failure behaviour "No stale answer or visual tail may resume later. Ordinary announcer preemption also fences the superseded voice answer."; acceptance AC-VOICE-006 (given a Voice turn is listening/decoding/answering/speaking; when a qualified critical alert is admitted; then the turn is cancelled and the urgent cue meets its acoustic deadline).

**Statement (proposed text; the new sentence is appended, the existing sentence is unchanged):**

> Voice answers shall use Normal priority, preemptible by announcer and critical audio; critical preemption shall not wait on Voice locks. A voice turn sound (an interface sound, class C6 of EVENT-AUDIO-SPEC section 4) is a short non-verbal sound that carries no event and no content; it has the lowest priority, is never queued, is dropped with an outcome reason when any other audio class is active, and never delays, preempts or fades another class.

The sentence makes **no earcon mandatory**: it limits any interface sound that Kohbor plays. Whether and when the four sounds are built stays with the owner (O-2, O-18).

**Failure behaviour (proposed text; the new sentence is appended):**

> No stale answer or visual tail may resume later. Ordinary announcer preemption also fences the superseded voice answer. An interface sound that cannot be admitted is dropped and is never played late.

**Acceptance (proposed text).** The requirement carries one acceptance object. Draft choice, **OPEN O-19**: (a) append a second sentence to `then` of AC-VOICE-006, or (b) allow a second scenario AC-VOICE-006b if `tools/render_requirements.py` and the registry schema accept two scenarios for one requirement (not checked here). The draft shows (a):

> then the turn is cancelled and the urgent cue meets its acoustic deadline; and an interface sound that is playing or requested at that moment is cut or dropped at once, so that it never delays the urgent cue, never plays after it and records its outcome reason.

Further checks that the apply step would add to TP-06 and UAT-06 wording (none is run; all stay NOT_RUN): a C6 request while any of C1 to C5 is active is dropped with `channel_busy` or `critical_active`; a C6 sound in progress ends `preempted` when C1 to C5 is admitted; with the global mute a C6 request records `muted`; the C6 sound stays on the Kohbor mixer channel.

**Row fields at apply (proposed):**

| Field | Draft |
| --- | --- |
| `basis` / `decision_basis` | `inherited_target` / `DEC-BASELINE` become `owner_decision` / `DEC-BASELINE; DEC-VOICE-INGAME-INTERACTION-20261216; DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218; DEC-VOICE-ORB-O6-O11-20261218` (governance decides how an inherited row that gains owner text is labelled; **OPEN O-20**) |
| `scope` / `priority` / `target_milestone` | unchanged: mvp / P0 / M5 (the rule only constrains a sound that exists) |
| `product_need_ids` | unchanged: PN-006 |
| `design_component_ids` | unchanged: CMP-VOICE, CMP-MEDIA, CMP-ALERT (CMP-MEDIA already holds the audio owner) |
| `contract_refs` | unchanged; `contracts/audio-outcome.schema.json` changes only if O-8 chooses outcome records for C6 |
| `spec_refs` | unchanged; `docs/design/EVENT-AUDIO-SPEC.md` is already listed |
| `verification.required_evidence` | **OPEN O-21:** keep synthetic, native, live, or add acoustic for the interface-sound drop and cut rules (this ties to O-4); none is claimed |
| `verification.new_build_status`, `evidence_refs` | NOT_RUN, empty (a requirement text edit does not make any evidence pass) |

Regeneration after the owner approves this text: `python tools/render_requirements.py` (SRS atomic section VOICE-006, `docs/requirements/RTM.csv`, `acceptance/scenarios.feature`), then `--check`, `python tools/update_manifest.py --apply`, `python tools/validate_spec.py`, `python tools/gate.py --quick`. TP-06 and UAT-06 wording in `docs/quality/TEST-PLAN.md` and `UAT-PLAN.md` changes by hand.

## 6. Part (d): generated files to regenerate, and code that a later task will touch

**Nothing below is done by this record.** It is the list for the apply step and for the later build, so the owner sees the size of the change.

If A2 is applied (edit by the integration owner, then regenerate):

- `contracts/requirements.json` (new row, UI-009 sentence), then `python tools/render_requirements.py`, which regenerates the SRS atomic section, `docs/requirements/RTM.csv` and `acceptance/scenarios.feature`; `python tools/render_requirements.py --check` verifies.
- Hand-maintained mirrors: `contracts/product-needs.json` (PN-013 and PN-006 `requirement_ids`), the PRD need table (`docs/product/PRD.md`, PN-013 row), the SDD primary allocation list and component text (`docs/design/SDD.md`), `docs/design/UX-SPEC.md` (edge orb paragraph), `docs/quality/TEST-PLAN.md` and `UAT-PLAN.md` (TP-05, TP-06, UAT-05, UAT-06 wording), the diagram catalog entries of DGM-002, DGM-009, DGM-017 if the guard notes call for it.
- A dated amendment on `DEC-VOICE-INGAME-INTERACTION-20261216` is not made in this task; the lead decides whether it is needed.
- Domain write-back at task end: `docs/domains/local-voice/CARD.md` (Q-LV-5 is now answered by the two decision ids), `docs/domains/ui-overlay/CARD.md` and `state.json`, `docs/domains/events-audio/CARD.md` and `state.json`.
- `python tools/update_manifest.py --apply`, `python tools/validate_spec.py`, `python tools/validate_domains.py`, `python tools/gate.py --quick`.

If B1 is applied:

- `docs/design/EVENT-AUDIO-SPEC.md` (sections 4 and 5, front matter version and `updated`, change history).
- `contracts/audio-outcome.schema.json` only if O-8 chooses outcome records (enum value, schema version 1.2.0, fixtures and the contract test).
- The requirement home of O-11: the VOICE-006 row (statement, failure behaviour, acceptance), see section 5.1, with the same regeneration as above.

Code and tests that a later task will touch (a read of file names only; the implementer confirms by reading them; none is a claim about current behaviour):

- `crates/kohbor-audio/src/owner.rs`: `AudioClass` (new variant), `AudioClass::as_str`, the priority matrix in the request method and its doc comment, the mute branch; tests `crates/kohbor-audio/tests/owner_matrix.rs`, `owner_state.rs`, and `contract.rs` if the outcome schema changes.
- `apps/desktop/src-tauri/src/audio/outcome.rs`, `recap.rs` (exclude C6 from the recap), `engine.rs`, and their tests (`tests_outcome.rs`).
- The earcon trigger points and the drop rule on the voice side (`apps/desktop/src-tauri/src/voice/`); anything in `host.rs`, `audio/lanes.rs` or `commands.rs` needs the `events-audio` claim (local-voice card section 1).
- The ring: `apps/desktop/src/orb/OrbStage.tsx`, `apps/desktop/src/orb/orbModel.ts`, `apps/desktop/src-tauri/src/orb/mod.rs`, `orb/host.rs`, `apps/desktop/tests/orb-model.test.ts`; the closed voice state comes from the existing `voice_live` (`apps/desktop/src-tauri/src/voice/live.rs`, `apps/desktop/src/voiceHudModel.ts`) and `contracts/runtime-status.schema.json` may need a closed field (O-14 answered 2026-12-20, DEC-VOICE-ORB-O12-O14-20261220: an in-app event to the orb, no runtime-status field).

Build order and claims stay as in `coord:design/voice-ingame-interaction-20261216/OWNER-DECISIONS.md`: earcons after the EVENT-AUDIO-SPEC text and the owner's choice of sounds; the ring after the UI-009 record. The owner's 2026-12-15 instruction (no voice try-out until the other pending features are done) is unchanged.

## 7. Open points, in one list

| # | Open point | Who decides |
| --- | --- | --- |
| O-1 | Final id of the new requirement (UI-041 provisional; UI or VOICE family) | governance |
| O-2 | Scope, priority and milestone of the indicator (extension M3-like, or MVP M5) | owner |
| O-3 | PN mapping (PN-013, PN-006) | governance |
| O-4 | Required evidence classes and procedure ids | owner / integration owner |
| O-5 | Ring width follows the microphone level: allowed under VOICE-005 "state and timing only"? | **answered 2026-12-20: no, fixed width** (DEC-VOICE-ORB-O5-O8-20261220) |
| O-6 | Whether "ตามที่แนะนำ" confirmed the four listed limits as written | **answered 2026-12-18: yes, as written** (DEC-VOICE-ORB-O6-O11-20261218) |
| O-7 | Cross-reference in AC-UI-009 | owner |
| O-8 | Outcome records for C6 (audio-outcome minor version) or log only | **answered 2026-12-20: log only** (DEC-VOICE-ORB-O5-O8-20261220) |
| O-9 | C5 against an active C6 sound: preempt or wait | owner |
| O-10 | C6 request while the previous answer is still spoken | owner |
| O-11 | Requirement home for the C6 rules (none drafted) | **answered 2026-12-18: extend VOICE-006; text drafted in section 5.1, not approved** (DEC-VOICE-ORB-O6-O11-20261218) |
| O-12 | Can the Kohbor mixer channel carry a sound with no event | **source reading 2026-12-20:** an event-less sound can reach the output under the Kohbor level and mute; C6 needs its own engine admission path; not run (DEC-VOICE-ORB-O12-O14-20261220) |
| O-13 | Does global mute silence the voice lane today | **source reading 2026-12-20:** yes, the global mute silences the voice lane; not run (DEC-VOICE-ORB-O12-O14-20261220) |
| O-14 | Is a closed field needed in runtime-status for the voice state | **answered 2026-12-20: in-app event to the orb, no runtime-status field** (DEC-VOICE-ORB-O12-O14-20261220) |
| O-15 | Whether the ring requires the orb to be enabled in Settings, or has its own switch (drafted: the orb off switch hides it) | owner |
| O-16 | How long a critical-alert lock keeps the indicator hidden (UI-009 does not state it for the orb either) | **answered 2026-12-20: until the alert presentation ends; the ring returns with the next turn** (DEC-VOICE-ORB-O16-O18-20261220) |
| O-17 | The trigger of the "thin dim arc" (every time models are cold, or only after a refused press); the SPEC table and its edge cases read differently | **answered 2026-12-20: only in a turn the player started** (DEC-VOICE-ORB-O16-O18-20261220) |
| O-18 | Whether B1 is sequenced after the owner has chosen the sounds, as the proposal recommends | **answered 2026-12-20: yes, B1 after the owner has chosen the sounds** (DEC-VOICE-ORB-O16-O18-20261220) |
| O-19 | VOICE-006 acceptance: second sentence in AC-VOICE-006, or a second scenario (renderer and schema not checked) | owner / integration owner |
| O-20 | Label of VOICE-006 after the edit: `inherited_target` / `DEC-BASELINE` or `owner_decision` with the decision ids | governance |
| O-21 | Required evidence classes of VOICE-006 after the edit (acoustic for the drop and cut rules, ties to O-4) | owner / integration owner |

## 8. Not in this record, and not verified

- No sound is chosen and no sound is made; the earcon character is the owner's taste.
- The three paused advice intents (DEC-VOICE-DATA-RIGHTS-20261215) are untouched.
- Nothing about the app was run. What the tucked orb shows today (decides the value of option A3, not drafted) was not read.
- Every behaviour of the draft in a real match: all native, live and acoustic evidence is NOT_RUN.
- The agent that wrote this draft is not the owner; this is not an approval, an agent review or a delegated approval.
