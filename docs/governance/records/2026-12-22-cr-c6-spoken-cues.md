# CR draft: C6 interface sounds may be a short spoken word (VOICE-006, EVENT-AUDIO-SPEC section 4), 2026-12-22

Status: **DRAFT for the owner to read.** Nothing in this record was applied and nothing was approved. Drafted by an agent (governance-change route, tier T3 of `docs/delivery/AGENT-WORKFLOW.md` section 10) in a side session of the lead, on branch `claude/c6-voice-cues-c8483c`. It edits no requirement, no acceptance criterion, no threshold and no design document: `contracts/requirements.json`, `docs/design/EVENT-AUDIO-SPEC.md`, `docs/requirements/SRS.md`, `contracts/decisions.json` and `docs/governance/DECISION-LOG.md` are unchanged. Every quoted block marked "proposed" is **proposed text for the owner to read**, not a requirement. Evidence class of every statement about code or documents: **source reading** of branch `claude/c6-voice-cues-c8483c` (base `0c167f4e`); the synthetic checks of the sound files are listed in section 6; nothing was heard.

Origin: DEC-VOICE-C6-BUILD-RELEASE-20261221 (`docs/governance/DECISION-LOG.md`), which decided that the C6 sounds are to be words cut from the RWANG synthetic Thai voice and left open that "EVENT-AUDIO-SPEC section 4 and VOICE-006 define C6 as non-verbal sounds that carry no content", so the wording or the sounds had to change, with the owner deciding and a change request. Earlier record of the class: `2026-12-18-cr-voice-orb-ring-and-interface-sound.md` (applied 2026-12-19).

## 1. Is a change request needed? Yes

- The two texts say what a C6 sound is. VOICE-006 (`contracts/requirements.json`, statement) says "A voice turn sound (an interface sound, class C6 of EVENT-AUDIO-SPEC section 4) is a short non-verbal sound that carries no event and no content". The class table of EVENT-AUDIO-SPEC section 4 says "Short non-verbal sounds that carry no event and no content". Three of the four bundled cues are now spoken words, so the texts and the files disagree until the wording changes.
- DOCUMENT-CONTROL section 4 and AGENT-WORKFLOW section 10 tier T3 (behaviour and wording of a requirement: the owner decides first, then a decision record, then the change). This record is the step before the apply step.

## 2. What the owner said, and what is a reading

Owner words, 2026-12-22, in chat to the lead session, **as relayed by the lead** (not verbatim here; the lead keeps the original):

| Question | Owner choice (relayed) |
| --- | --- |
| Which words | open: "พร้อมแล้ว" (clip c011, 0.67 s); got-it: "เรียบร้อยแล้ว" (c020, 0.86 s); no: "ไม่ได้ครับ" (c035, 0.64 s); blocked: "เดี๋ยวก่อน" (c033, 0.70 s) |
| How to word the spec | the MIXED option: C6 may be a short spoken word, but the OPEN cue must stay a short non-spoken sound of at most 0.25 s (it plays while the microphone opens and the microphone could record it into the player's question); got-it, no and blocked are the RWANG words |

The lead's reading (not the owner's words): because of the MIXED option the open cue stays the generated tone (`interface-open.wav`, 120 ms) and the word "พร้อมแล้ว" (c011) is not used. The three spoken files are built by `tools/audio/cut_interface_voice.py` (section 6).

## 3. Proposed wording (before and after, exact)

### 3.1 VOICE-006 statement, one sentence of `contracts/requirements.json`

Before (current text, verbatim):

> A voice turn sound (an interface sound, class C6 of EVENT-AUDIO-SPEC section 4) is a short non-verbal sound that carries no event and no content; it has the lowest priority, is never queued, is dropped with an outcome reason when any other audio class is active, and never delays, preempts or fades another class.

After (proposed):

> A voice turn sound (an interface sound, class C6 of EVENT-AUDIO-SPEC section 4) is a short sound that carries no event and no game content: a tone, or a short fixed spoken word of the announcer voice. The open cue is a non-spoken sound of at most 0.25 s, so that it cannot be recorded into the player's question; the other cues are at most 1 s. It has the lowest priority, is never queued, is dropped with an outcome reason when any other audio class is active, and never delays, preempts or fades another class.

The rest of the VOICE-006 statement, its failure behaviour and AC-VOICE-006 stay as they are.

### 3.2 EVENT-AUDIO-SPEC section 4, class table row (line 192)

Before (verbatim):

> | C6 interface sound | Short non-verbal sounds that carry no event and no content (the voice turn sounds: open, got-it, no, blocked) | VOICE-006: lowest priority; never queued |

After (proposed):

> | C6 interface sound | Short sounds that carry no event and no game content: a tone or a short fixed spoken word of the announcer voice (the voice turn sounds: open, got-it, no, blocked; the open cue is non-spoken, at most 0.25 s) | VOICE-006: lowest priority; never queued |

### 3.3 EVENT-AUDIO-SPEC section 4, C6 paragraph (line 209)

Two sentences change; everything else in the paragraph stays.

Before (verbatim): "A C6 sound carries no event, no variant, no media package and no content, and never enters the match recap."

After (proposed): "A C6 sound carries no event, no variant, no media package and no game content, and never enters the match recap. It is a tone or a short fixed spoken word of the announcer voice: the open cue is a non-spoken sound of at most 0.25 s, because it plays while the microphone opens and must not be recorded into the player's question; the got-it, no and blocked cues are at most 1 s."

Before (verbatim, last sentence): "The sounds themselves are the product owner's choice and are not specified here."

After (proposed): unchanged. (The words are the owner's choice, recorded in section 2; the spec does not list them.)

## 4. Affected requirement ids and acceptance

- **VOICE-006** only (statement sentence 3.1). `basis` / `decision_basis` would add this record's decision id at apply.
- **AC-VOICE-006** is unchanged: its scenario concerns a critical alert cutting or dropping a C6 sound, which holds for a tone and for a word alike. `verification.required_evidence` (synthetic, native, live) is unchanged; `new_build_status` stays NOT_RUN.
- Mirrors that carry the same sentence and change at apply: `docs/requirements/SRS.md` (generated: `python tools/render_requirements.py`, then `--check`), `docs/requirements/RTM.csv` and `acceptance/scenarios.feature` only if the renderer touches them, `python tools/update_manifest.py --apply`.
- Code comments that say "non-verbal" (`crates/kohbor-audio/src/owner.rs`, `apps/desktop/src-tauri/src/audio/interface.rs`, `apps/desktop/src-tauri/src/voice/earcons.rs`, `apps/desktop/src-tauri/src/lib.rs`) would be reworded in a later code change; no behaviour depends on them.

## 5. What stays unchanged

- The priority matrix (class table order, row and column of C6): lowest priority, never queued, dropped as `channel_busy` or `critical_active`, cut at once and `preempted` when C1 to C5 is admitted, no C4 fade.
- Never queued, no time to live, no replacement; plays on the Kohbor channel of the orb mixer; the global mute silences it.
- No audio outcome record for C6 (DEC-VOICE-ORB-O5-O8-20261220): closed reason names in a log line only. `contracts/audio-outcome.schema.json`, `contracts/event-catalog.json` and every other schema: no change.
- No visual state, no cut by a package-revision change, session change follows C5 (DEC-VOICE-006-C6-DETAILS-20261221).
- Trigger points (open at the microphone opening, got-it after capture with usable input, no on failure or cancel, blocked on a refused press, at most once per 10 s) and the loader's rules (accepted PCM profile, at most 2 s) are unchanged.

## 6. What was built under the owner's choice (not a requirement)

Source and synthetic checks only; nobody has listened to the files.

| File | Content | Length | SHA-256 |
| --- | --- | --- | --- |
| `interface-open.wav` | generated tone, unchanged, not spoken | 120.0 ms | `a23a881ebf26efb2badf1a7d1bd5c3e9f4e4efcec0b8b8ad149b8d0f60141527` |
| `interface-got-it.wav` | "เรียบร้อยแล้ว", RWANG c020 | 861.7 ms | `6fe6b4a9f1e2f522c2c9a5b91774bbee1531a6ec640e3462b6c3ebffa4412cb4` |
| `interface-no.wav` | "ไม่ได้ครับ", RWANG c035 | 636.7 ms | `ad324631d40a3279c9b1f8fe57f32405e1bb0d8bea89e2ed68b7fa06bc252ee1` |
| `interface-blocked.wav` | "เดี๋ยวก่อน", RWANG c033 | 702.8 ms | `1a03bc4feb1b46fc7d9f39429c769323de584608ebf9356dc3a8585d33ca4ce3` |

Provenance (source clip id, text, source sha256, tool, parameters, output sha256, duration) is in `apps/desktop/src-tauri/resources/interface-sfx/PROVENANCE.json`; how to regenerate is in the README beside it. All lengths are within the proposed limits (open at most 0.25 s, the others at most 1 s). The loader today refuses only a file over 2 s; it does not enforce 0.25 s for the open cue (open point O-C4).

## 7. Open points

| # | Open point | Who decides |
| --- | --- | --- |
| O-C1 | Loudness and level of the speech cues on the Kohbor channel: the files are normalised to -18 dBFS peak like the tones, but a spoken word at the same peak is usually perceived louder than a two-note chirp; nobody has judged it over game audio | **Decided 2026-12-22 (owner: "ตัดสินตามที่แนะนำเลย"; the lead's recommendation was taken).** Keep the files at -18 dBFS peak, no level change now. The owner listened to the four files on the PC speakers and said "ผ่าน" (file playback only, not acoustic evidence). Level over game audio is judged again at B-5 (O-C3) |
| O-C2 | Whether the microphone should pause or discard the first 0.3 s of capture after a spoken cue (the got-it cue plays after capture closed, so only a turn that opens again soon after a cue could record its tail; the open cue is the non-spoken one by design) | **Decided 2026-12-22 (owner: "ตัดสินตามที่แนะนำเลย"; the lead's recommendation was taken).** No pause or discard of the first 0.3 s of capture now and no code change: the got-it cue plays after capture closed and the open cue is non-spoken by design. Revisit only if B-5 shows the microphone recording a cue tail |
| O-C3 | B-5 acoustic try-out of the four cues with the real microphone and game audio (evidence class acoustic, NOT_RUN) | owner |
| O-C4 | Whether the loader or a test should enforce "at most 0.25 s" for the open cue and "at most 1 s" for the others (today a test in `tools/audio` and a Rust test check the bundled files; the loader limit stays 2 s) | owner / integration owner |
| O-C5 | Whether word "พร้อมแล้ว" (c011) is dropped for good or kept for another use (the lead's reading: not used) | owner |
| O-C6 | Label of VOICE-006 after the edit (`decision_basis` gains the decision id of this record) | governance |

## 8. Not in this record, and not verified

- No requirement, spec, decision or schema text was changed; this is not an approval, an agent review or a delegated approval.
- Native, live and acoustic evidence of the cues (playing in the app, mixer level, the microphone not recording the open cue, the sounds over game audio): **NOT_RUN**.
- The synthetic checks: the sound files pass the loader rules in `tools/audio/test_cut_interface_voice.py` and in the Rust test `bundled_interface_sfx_all_load` of `voice/earcons.rs`; results are in the run report `F:/kohbor-coord/runs/c6-interface-sound-20261221/C6-voice-cues.report.md`.
