---
domain: local-voice
tier: B
card_version: 1
verified_at_commit: 5e6efe4d
verified_on: 2026-12-14
verified_by: "Claude Sonnet 5.5 lead session from a read-only fact-gathering subagent on origin/main; paths and ids were checked by the validators, code claims were not re-read file by file; not human or owner approval"
---

# Local voice: push-to-talk, speech, memory and advice

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card. The domain was created on the owner's instruction of 2026-12-14 (DEC-LOCAL-VOICE-DOMAIN-20261214).

## 1. Purpose and boundary

- Owns: `crates/kohbor-voice`, `crates/kohbor-memory`, `crates/kohbor-advice`, `apps/desktop/src-tauri/src/ptt_hotkey.rs`, `apps/desktop/src-tauri/src/voice/`, `tools/voice/`, `tools/voice-aliases/`, `demo/voice/`, `fixtures/voice-live-reply.json`, `fixtures/voice-status-reply.json` (state.json).
- Purpose: the owner holds a key, speaks, and gets a command result or advice the screen does not show; local first, mic only on a consented press (VOICE-001, VOICE-002, DEC-MON-VOICE-AUDIO-20261211).
- Must not touch without that domain's claim: `host-core` wiring (`lib.rs`, `settings.rs`, `intake.rs`), `events-audio` (`host.rs`, `audio/lanes.rs`, `commands.rs` voice commands, `kohbor-audio-native` mic capture), `ui-overlay` renderer files (`VoiceSettings.tsx`, `VoiceHud.tsx`, `AdviceSettings.tsx`, `voiceModel.ts`) (VOICE-006, QUALITY-007).
- Interfaces: voice speech goes to the Voice lane through `host.voice_output()` at Normal priority; a critical cue preempts advice (DEC-EVENT-AUDIO, `docs/design/SDD.md`).
- Name collision: `announcer-voice` is the synthetic announcer in the Lab (rights are the owner's rights team's); `local-voice` is the conversation. Never merge them (docs/domains/README.md).
- Hard rule: no keyboard hook and no raw input; push-to-talk uses `RegisterHotKey` and polling only (VOICE-002, `ptt_hotkey.rs`).

## 2. Owner decisions

- Decided: DEC-MON-VOICE-AUDIO-20261211, DEC-MON-MEMORY-DATA-USE-20261211, DEC-MON-LOCAL-LLM-20261211, DEC-MON-LIVE-ADVICE-20261211, DEC-MON-OFFLINE-LINE-20261211, DEC-MON-DATA-EGRESS-20261211.
- Decided: DEC-EVENT-AUDIO (audio priority), DEC-NATIVE-EVIDENCE (evidence classes), DEC-M4A-NOT-REQUIRED-20261214 (the demo is not a gate), DEC-LOCAL-VOICE-DOMAIN-20261214, DEC-VOICE-INTENTS-20261214 (five Thai intents, resolution rules).
- Open: DEC-MODELS (no model chosen), DEC-VOICE-BUFFER (PCM handoff and zeroization), DEC-VOICE-CLOUD (cloud path of VOICE-005), DEC-SESSION (MEM-004), DEC-RETENTION (MEM-005).
- Text lives in `contracts/decisions.json`. The 2026-12-06 owner answer accepting the OpenThai STT sidecar is recorded only in `docs/governance/DECISION-LOG.md` and has no decision id (Q-LV-1).

## 3. Now / Next / Blocked

- Now: the voice stack is on main with synthetic tests only: turn machine, sidecars, Ollama answer, PTT (Ctrl+Alt+V default, Ctrl+Space selectable, PR 214), HUD, manual advice (`crates/kohbor-voice/tests`, `apps/desktop/tests/voice-settings.test.ts`).
- Now: no native, real-microphone or acoustic evidence exists; native registration of Ctrl+Space is unverified (VOICE-002, DEC-NATIVE-EVIDENCE); `voice/ring.rs` turns closed voice events into the orb ring signal `orb://voice` (source and synthetic tests only; UI-045). A critical offer on the critical lane cancels an active turn in every phase through the worker's `PreemptHandle` (`EngineTx::offer_tick` hook, `VoiceHost::critical_preempt_hook`); synthetic tests only, native and acoustic NOT_RUN; a running speech-to-text call is not interrupted, its result is dropped (VOICE-006, DEC-VOICE-006-TURN-CANCEL-20261220).
- Next: owner tries the real feature with push-to-talk on a Thai-only set of about ten basic sentences; a feasibility spike, never acceptance (QUALITY-006, `docs/governance/records/2026-11-20-voice-assistant-owner-decisions.md`).
- Now: the five intents of DEC-VOICE-INTENTS-20261214 (BKB used, ultimate used, what to buy, analyse, mana for combo) run before the local model in the voice host (slices S1 to S4b), and the embedded hero alias table (unreviewed, team-written, no game text; each hero also has a separate spoken `display_name`, used only in replies) and carry tag table (15 carry heroes) are loaded by `apps/desktop/src-tauri/src/voice/intent_wire.rs`; a malformed table degrades to the closed seam. Synthetic tests only: native, live and real-speech evidence is NOT_RUN (VOICE-003, ADVICE-001).
- Now: timer replies put the hero first (`{hero} BKB ประมาณ {n} วิ`), a repeated report says the seconds left, an ask-back keeps the command for 8 s so a bare hero name completes it, and the first three started timers add an undo hint (`apps/desktop/src-tauri/src/voice/intent_answer.rs`, `crates/kohbor-voice/NOTES.md` items 73 to 78). Synthetic tests only; the `voice_bridge` closure in `enemy_timers.rs` has no test against a real app handle; earcons, the orb ring and the timer-row mark of the same design are not built (DEC-VOICE-INTENTS-20261214).
- Blocked: model choice and answer quality by DEC-MODELS; STT buffer rule by DEC-VOICE-BUFFER; cloud advice by DEC-VOICE-CLOUD (QUALITY-006, ADVICE-002).
- Blocked: `kohbor-memory` and `kohbor-advice` are not wired to the host; RTM `implementation_refs` are empty for VOICE-002, MEM-001, MEM-004, MEM-005, ADVICE-001, ADVICE-003 (MEM-001, ADVICE-003).
- Not verified: 20 files in `crates/kohbor-voice`, the `voice/` host files and `tools/voice` were mapped, not re-read; the live Ollama test (`crates/kohbor-voice/tests/ollama_live.rs`) has no recorded run (VOICE-004).

## 4. Open questions

- Q-LV-1: record the 2026-12-06 OpenThai STT acceptance as a decision with an id? Owner: governance lead, raised 2026-12-14 (DEC-MODELS).
- Q-LV-2: who owns `show_hotkey.rs` and `hotkeys.rs`? PTT imports the shared key parser and `BindingError` from `show_hotkey.rs`, which is the show-app hotkey; neither file is in any write area. Owner: owner, raised 2026-12-14 (DEC-SHOW-APP-HOTKEY).
- Q-LV-3: MEM-006, MEM-007, MEM-008 route here by the default-module rule, but their code is Overview and replay code in host-core and ui-overlay; ui-overlay lists MEM-006 as an interface. Keep the routing or reassign? Owner: governance lead, raised 2026-12-14 (MEM-006).
- Q-LV-4: `apps/desktop/tests/voice*.test.ts` and `advice.test.ts` are in no write area. Owner: governance lead, raised 2026-12-14 (VOICE-002).
- Q-LV-5 (answered 2026-12-19, kept for traceability): the in-match interaction answers of 2026-12-16 are recorded as DEC-VOICE-INGAME-INTERACTION-20261216; the orb ring is requirement UI-045 and the interface-sound rules are in VOICE-006 and EVENT-AUDIO-SPEC section 4 (DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218, DEC-VOICE-ORB-O6-O11-20261218, DEC-VOICE-ORB-APPLY-20261219). Text only: the ring, the earcons and the C6 class are not built, and no evidence exists.

## 5. Artefacts

Machine list: [state.json](state.json). Governing: [SDD](../../design/SDD.md) voice behaviour and audio priority, [EVENT-AUDIO-SPEC](../../design/EVENT-AUDIO-SPEC.md), [SECURITY-PRIVACY](../../security/SECURITY-PRIVACY.md), [TEST-PLAN](../../quality/TEST-PLAN.md) TP-06, TP-07, TP-08, TP-13 (VOICE-001). Owner record: [voice assistant owner decisions](../../governance/records/2026-11-20-voice-assistant-owner-decisions.md) (VOICE-005). Licence limits: [THIRD-PARTY-DATA](../../governance/THIRD-PARTY-DATA.md) (DEC-MODELS). Crate notes: `crates/kohbor-voice/NOTES.md`, `crates/kohbor-memory/NOTES.md`, `crates/kohbor-advice/NOTES.md`. Diagrams DGM-009 and DGM-015 in `docs/diagrams/source/`.

## 6. Traps and lessons

- A hotkey hook looks like input capture beside an online game; use `RegisterHotKey` only, and release may read as up under an elevated window (`ptt_hotkey.rs` header, VOICE-002).
- The sidecar protocol is closed: header `KSTT1 16000 1 i16le <bytes>`, at most 480000 bytes, one JSON reply line (`crates/kohbor-voice/NOTES.md`, VOICE-003).
- `voice-sidecars.json` needs absolute program paths, loopback Ollama, every timeout, and refuses unknown keys; absent means NotConfigured (`apps/desktop/src-tauri/src/voice/config.rs`, VOICE-004).
- OpenThai weights are not in git; free commercial use is limited by a revenue cap and there was no legal review (`docs/governance/THIRD-PARTY-DATA.md`, DEC-MODELS).
- The rwang announcer kit in `demo/voice/` is marked synthetic, internal demo only, with unresolved rights; agents record statements and never decide (`demo/voice/README.md`, DEC-CRITICAL-MEDIA).
- AC-QUALITY-006 needs at least 100 held-out utterances per language; a ten-sentence spike must never be reported as acceptance (QUALITY-006).
- The mic opens only after consent and a press; revoking consent stops it (`apps/desktop/src-tauri/src/commands.rs`, VOICE-001).
- Voice claims used to be opened under `host-core` because the registry said design-only; that policy is removed (DEC-LOCAL-VOICE-DOMAIN-20261214).

## 7. Who may write, how to claim, how to ask

Claim domain `local-voice` before writing its areas; task types follow the default routes in [AGENT-REGISTRY](../../governance/AGENT-REGISTRY.json). `governance` still owns the card and registry text. Rights to any voice, the OpenThai licence review and model choice are owner-only (DEC-MODELS). Real-microphone and acoustic results need the owner's ears (QUALITY-006).
