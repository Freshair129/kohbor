---
title: "Change request proposal: orb microphone ring against UI-009, and a class for interface sounds"
doc_id: "PROPOSAL-CR-VOICE-INGAME-ORB-SOUNDS"
version: "0.1.0"
status: "draft"
updated: "2026-12-17"
owner: "Product owner"
approval_status: "not_approved"
authority: "Agent proposal for the owner to accept or reject. It follows DEC-VOICE-INGAME-INTERACTION-20261216, which records the owner's 2026-12-16 answer \"รับทั้งหมด\" to the in-match voice interaction spec. It edits no requirement, no acceptance criterion, no threshold and no design document: UI-009, contracts/requirements.json and docs/design/EVENT-AUDIO-SPEC.md are unchanged."
---

# Change request proposal: orb microphone ring against UI-009, and a class for interface sounds

Status: **PROPOSAL, not approved, nothing applied.** Written by an agent (governance route, tier T3 of `docs/delivery/AGENT-WORKFLOW.md` section 10: new behaviour needs the owner's decision recorded first). An agent recommendation is not an owner approval. Evidence class of every statement about code or documents here: **source reading** on `main` at `93ad0805`; nothing was run.

## 1. Why this exists

The owner answered the five questions of the in-match voice spec with "รับทั้งหมด" (decision record `DEC-VOICE-INGAME-INTERACTION-20261216`; the spec is `coord:design/voice-ingame-interaction-20261216/SPEC.md`). Two of the five accepted items touch text the owner has already approved, so they cannot be built until the owner chooses how that text changes:

| Accepted item | Approved text it meets | Why it is a conflict |
| --- | --- | --- |
| 2. Edge orb shows microphone and working state in a match ("yes, in principle") | UI-009 | UI-009 says the orb "shall reveal only after the pointer rests in its hot zone for the reveal dwell" and "shall never ... appear outside a match, without Dota foreground, or in exclusive fullscreen". A ring that shows because the talk key is held is a second reveal cause. A critical alert also locks the orb (UI-009 failure behaviour). |
| 1. Four earcons, "never queued, dropped when the lane is held" | `docs/design/EVENT-AUDIO-SPEC.md` section 4 (approved with DEC-EVENT-AUDIO on 2026-11-30 as a "five-class" matrix) | The matrix has no class for a sound that carries no event. The earcon lane, its priority below the announcer and its drop rule have no place in it. The five classes also exist in code (`crates/kohbor-audio/src/owner.rs`). |

The owner's taste question (what the earcons sound like) is separate and is not asked here.

## 2. Point A: the orb ring and UI-009

What the ring is, in the spec (SPEC section 1): a solid ring while the key is held and the microphone is open, a rotating arc while working, a single flash on failure, a thin dim arc when the models are cold; shape and motion, no colour alone, static arc under reduced motion; no transcript or answer text. It is non-interactive: it takes no click and no focus.

| Option | What changes | What it costs | Risk or limit |
| --- | --- | --- | --- |
| **A1. Amend UI-009** | Add a second reveal cause to UI-009 itself: while a voice turn is active the orb shows the ring without pointer dwell. | Edits an approved extension requirement and its acceptance AC-UI-009 (30 logged interactions, native and acoustic evidence, all NOT_RUN). The dwell sentence "reveal only after the pointer rests" must be reworded, so every reader of UI-009 meets two rules in one text. | Mixes an interactive control with a passive indicator; the 8 px click-through and activation checks then have to be reasoned about for both. |
| **A2. New requirement for the voice indicator, one-line pointer from UI-009 (recommended)** | A new requirement (id and need mapping assigned by governance) states the ring; UI-009 gains only an exception pointer such as "except the passive voice indicator of <new id>". The dwell rule of UI-009 stays as it is for everything interactive. | A new requirement id, a PN mapping, RTM and SRS regeneration, new acceptance text, new NOT_RUN evidence rows. A small edit to UI-009. | Must restate the limits that UI-009 already has so they are not lost (see "limits that follow" below). |
| **A3. No new reveal cause: draw the ring only on what the tucked orb already shows** | No requirement change. | Smallest. | It helps only if the tucked orb is visible during a fight; **what the tucked orb shows today was not read** (the spec calls this an open design point for `ui-overlay`). If it is hidden, the ring is invisible when it is needed and item 2 is not delivered. |
| **A4. Decline the ring in a match** | Item 2 of the accepted answers is withdrawn; feedback stays sound (earcons) plus the timer strip. | None in requirements. | A player who muted Kohbor (Alt+M) or hears output on another device has no microphone indicator in a match; this reverses the owner's "yes, in principle". |

**Limits that follow under any of A1 to A3** (recorded by the lead in `OWNER-DECISIONS.md`; they are the lead's reading of UI-009, not the owner's words):

- The ring cannot be the microphone indicator in exclusive fullscreen or when Dota is not the foreground window, because UI-009 forbids the orb there; the open earcon and the control window remain the only indicators in those cases.
- It must not cover `PROTECTED_REGIONS`.
- A qualified critical alert locks it, as UI-009 locks the orb.
- It adds nothing to logs or status beyond closed state names (VOICE-005).

**Recommendation: A2.** It keeps the dwell rule that protects the interactive orb exactly as approved, gives the passive indicator its own testable text, and carries over every limit above. A3 is the fallback if the owner wants no requirement change and accepts that the ring may not be visible when the orb is tucked (this needs a read of the orb code first). The choice is the owner's.

## 3. Point B: a class for interface sounds

What is needed (SPEC 3.1 and 2.2): four short original sounds (open, got-it, no, blocked), quieter than the announcer, on the Kohbor channel so the orb mixer controls them, never queued, dropped when the audio lane is held by the announcer or critical audio.

| Option | What changes | What it costs | Risk or limit |
| --- | --- | --- | --- |
| **B1. Add a sixth class "interface sound" to EVENT-AUDIO-SPEC section 4 (recommended)** | A new row and column in the incoming-versus-active matrix: lowest priority, no queue, drop with an outcome reason when any other class is active; a statement of what global mute does to it; its membership of the Kohbor mixer channel (UI-011, MEDIA-009). | Edits an owner-approved matrix (DEC-EVENT-AUDIO, decided 2026-11-30), so it needs the owner's choice and a dated amendment. Touches the class enum in `crates/kohbor-audio/src/owner.rs`, the outcome reasons of section 5 and their tests. It also needs a requirement home (a new one or an extension of MEDIA-005 / VOICE-006) so a test can fail; none is proposed here. | The text and the code must change together; evidence stays NOT_RUN. |
| **B2. Treat earcons as members of C5 voice** | Smaller text change. | Fails the spec: C5 means "wait" behind other audio, so the open earcon would play after the microphone opened and the player has begun speaking, and a "no" earcon could trail a reply. | Contradicts "never queued, dropped when the lane is held". Not recommended. |
| **B3. Play earcons outside the native audio engine** | No change to the matrix. | A second output path that bypasses the single-path preemption, the mute, the mixer and the critical deadline (QUALITY-007, MEDIA-005). | Safety audio guarantees no longer cover every sound Kohbor makes. Not recommended. |
| **B4. Decline earcons** | Item 1 of the accepted answers is withdrawn. | None in documents. | The only live feedback in a match becomes the spoken reply and the orb ring (if A is chosen). |

**Recommendation: B1**, sequenced after the owner has chosen the sounds, as the build order in `OWNER-DECISIONS.md` already has it. The choice is the owner's.

## 4. What the owner is asked

1. Point A: A1, A2, A3 or A4?
2. Point B: B1, B2, B3 or B4?
3. If A2 or B1: may an agent draft the requirement and design text as a normal change request (a record under `docs/governance/records/`, then regeneration of the SRS, RTM and scenarios)? That draft would come back to the owner for reading before any code.

## 5. What this proposal does not do

- It edits no requirement text, acceptance criterion, threshold or design document, and `contracts/requirements.json` is untouched.
- It chooses no earcon sound and says nothing about who makes them (the owner's taste).
- It does not reopen the three paused advice intents or decide when any part is built; the owner's instruction of 2026-12-15 (no voice try-out until the other pending features are done) is recorded by the lead as still standing.
- It grants no claim, build, commit, push, pull request or merge.

## 6. Not verified

- What the tucked orb shows today (decides whether A3 delivers item 2).
- Whether global mute silences the Voice lane today, and whether the Kohbor mixer channel can carry a sound that has no event (needed for B1).
- Requirement ids and PN mapping for a new requirement: governance assigns them if the owner accepts A2 or B1.
- Every behaviour of the spec in a real match: all native, live and acoustic evidence is NOT_RUN.
