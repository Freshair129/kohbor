---
domain: local-voice
tier: B
card_version: 1
verified_at_commit: a992c131
verified_on: 2026-12-23
verified_by: "Changed document diffs relevant to this card and voice decision hunks reviewed; code diffs sampled at claim-relevant hunks, not line by line; no human or owner approval (docs/domains/local-voice/state.json)"
---

# Local voice: push-to-talk, speech, memory and advice

A map, not evidence. Authority: decisions, PRD/SRS, contracts, code and tests, then this card. The domain was created on the owner's instruction of 2026-12-14 (DEC-LOCAL-VOICE-DOMAIN-20261214).

## 1. Purpose and boundary

- Owns: `crates/kohbor-voice`, `crates/kohbor-memory`, `crates/kohbor-advice`, `apps/desktop/src-tauri/src/ptt_hotkey.rs`, `apps/desktop/src-tauri/src/voice/`, `tools/voice/`, `demo/voice/`, and the two voice reply fixtures (`docs/domains/README.md`, DEC-LOCAL-VOICE-DOMAIN-20261214).
- Boundary gap: `state.json` lists `tools/voice-aliases/` as a write area, but the local-voice registry row omits it; ownership is unresolved (docs/domains/README.md; state.json).
- Purpose: the owner holds a key, speaks, and gets a command result or advice the screen does not show; local first, mic only on a consented press (VOICE-001, VOICE-002, DEC-MON-VOICE-AUDIO-20261211).
- Must not touch without that domain's claim: `host-core` wiring (`lib.rs`, `settings.rs`, `intake.rs`), `events-audio` (`host.rs`, `audio/lanes.rs`, `commands.rs` voice commands, `kohbor-audio-native` mic capture), `ui-overlay` renderer files (`VoiceSettings.tsx`, `VoiceHud.tsx`, `AdviceSettings.tsx`, `voiceModel.ts`) (VOICE-006, QUALITY-007).
- Interfaces: voice speech goes to the Voice lane through `host.voice_output()` at Normal priority; a critical cue preempts advice (DEC-EVENT-AUDIO, `docs/design/SDD.md`).
- Name collision: `announcer-voice` is the synthetic announcer in the Lab (rights are the owner's rights team's); `local-voice` is the conversation. Never merge them (docs/domains/README.md).
- Hard rule: no keyboard hook and no raw input; push-to-talk uses `RegisterHotKey` and polling only (VOICE-002, `ptt_hotkey.rs`).

## 2. Owner decisions

- Decided: DEC-MON-VOICE-AUDIO-20261211, DEC-MON-MEMORY-DATA-USE-20261211, DEC-MON-LOCAL-LLM-20261211, DEC-MON-LIVE-ADVICE-20261211, DEC-MON-OFFLINE-LINE-20261211, DEC-MON-DATA-EGRESS-20261211.
- Decided: DEC-EVENT-AUDIO (audio priority), DEC-NATIVE-EVIDENCE (evidence classes), DEC-M4A-NOT-REQUIRED-20261214, DEC-LOCAL-VOICE-DOMAIN-20261214, DEC-VOICE-INTENTS-20261214 as amended by DEC-VOICE-DATA-RIGHTS-20261215; the later decision pauses the mana-cost table and item/situation templates (DEC-VOICE-DATA-RIGHTS-20261215).
- Decided: DEC-VOICE-INGAME-INTERACTION-20261216, DEC-VOICE-ORB-RING-AND-INTERFACE-SOUND-20261218, DEC-VOICE-ORB-O6-O11-20261218, DEC-VOICE-ORB-APPLY-20261219, DEC-VOICE-ORB-O5-O8-20261220, DEC-VOICE-ORB-O12-O14-20261220, DEC-VOICE-ORB-O16-O18-20261220, DEC-VOICE-006-TURN-CANCEL-20261220, DEC-VOICE-006-C6-DETAILS-20261221, DEC-VOICE-C6-BUILD-RELEASE-20261221 and DEC-VOICE-006-C6-SPOKEN-20261222 (DECISION-LOG.md).
- Open: DEC-MODELS (no model chosen), DEC-VOICE-BUFFER (PCM handoff and zeroization), DEC-VOICE-CLOUD (cloud path of VOICE-005), DEC-SESSION (MEM-004), DEC-RETENTION (MEM-005).
- Text lives in `contracts/decisions.json`. The 2026-12-06 owner answer accepting the OpenThai STT sidecar is recorded only in `docs/governance/DECISION-LOG.md` and has no decision id (Q-LV-1).

## 3. Now / Next / Blocked

- Now: source and synthetic test cases exist for the turn machine, sidecars, local answer provider, PTT, HUD and manual-advice controls; RTM rows remain NOT_RUN, so no native, live or acoustic result is recorded (VOICE-001, VOICE-002, VOICE-004, docs/requirements/RTM.csv). Now: PTT defaults to Ctrl+Alt+V; Ctrl+Space is selectable but native registration is unverified. It uses RegisterHotKey and polling, with no hook or raw input (VOICE-002, apps/desktop/src-tauri/src/ptt_hotkey.rs; apps/desktop/src/VoiceSettings.tsx).
- Now: UI-045 source connects closed voice states to the orb ring, and source plus synthetic tests exist; RTM verification remains NOT_RUN for synthetic, native and acoustic classes. A critical offer cancels an active voice turn in each phase through the worker preempt hook; in-flight STT cannot be interrupted, and its late result is dropped (UI-045, VOICE-006, DEC-VOICE-006-TURN-CANCEL-20261220, apps/desktop/src-tauri/src/voice/ring.rs; apps/desktop/src-tauri/src/voice/host.rs; docs/requirements/RTM.csv).
- Next: owner tries the real feature with push-to-talk on a Thai-only set of about ten basic sentences; a feasibility spike, never acceptance (QUALITY-006, `docs/governance/records/2026-11-20-voice-assistant-owner-decisions.md`). Review method: I checked the current sources for each card claim and sampled changed code hunks relevant to those claims, not every code diff line by line. No live Ollama run is recorded (VOICE-004, docs/requirements/RTM.csv).
- Now: the parser recognizes five Thai intents; timer starts and cancellation are handled deterministically. Item and situation phrases pass to the inner local answer provider, as DEC-VOICE-INTENTS-20261214 permits; the mana phrase also passes through even though the S5 mana-cost table is paused, and that fallback is not explicitly resolved (DEC-VOICE-INTENTS-20261214; DEC-VOICE-DATA-RIGHTS-20261215; crates/kohbor-voice/src/intent.rs; apps/desktop/src-tauri/src/voice/intent_answer.rs; apps/desktop/src-tauri/src/voice/host.rs).
- Now: the team-written alias table has 130 entries, all still unreviewed; the separate spoken `display_name` is used only in replies. The carry table has 15 owner-reviewed carry entries and 115 entries not tagged carry by the role rule; malformed tables degrade to the closed seam (DEC-VOICE-DATA-RIGHTS-20261215, apps/desktop/src-tauri/src/voice/intent_wire.rs; crates/kohbor-voice/data/hero-aliases.b7024.json; crates/kohbor-voice/data/hero-carry-tags.b7024.json).
- Now: timer replies put the hero first, repeat reports say seconds remaining, an ask-back remains valid through 8 s inclusive, and the first three successful starts add an undo hint. The voice bridge has no test against a real app handle. The timer-row mark remains unbuilt; the orb ring source and C6 code/resources exist, but their acceptance evidence remains NOT_RUN (DEC-VOICE-INGAME-INTERACTION-20261216; DEC-VOICE-C6-BUILD-RELEASE-20261221; apps/desktop/src-tauri/src/voice/intent_answer.rs; crates/kohbor-voice/NOTES.md).
- Now: C6 loading and host admission are wired at app startup, with the open tone and three RWANG-cut WAVs in app resources; source/synthetic checks exist and nobody has listened to them. The decision says rights remain unresolved and no cut clip may enter app resources before the rights team answers, so the current resources contradict that gate (DEC-VOICE-C6-BUILD-RELEASE-20261221; DEC-VOICE-006-C6-SPOKEN-20261222; DEC-CRITICAL-MEDIA; apps/desktop/src-tauri/src/lib.rs; apps/desktop/src-tauri/resources/interface-sfx/README.md; apps/desktop/src-tauri/resources/interface-sfx/PROVENANCE.json).
- Blocked: model choice and answer quality by DEC-MODELS; STT buffer rule by DEC-VOICE-BUFFER; cloud advice by DEC-VOICE-CLOUD (QUALITY-006, ADVICE-002). Blocked: `kohbor-memory` and `kohbor-advice` are not wired to the host; RTM `implementation_refs` are empty for VOICE-002, MEM-001, MEM-004, MEM-005, ADVICE-001, ADVICE-003 (MEM-001, ADVICE-003).

## 4. Open questions

- Q-LV-1: record the 2026-12-06 OpenThai STT acceptance as a decision with an id? Owner: governance lead, raised 2026-12-14 (DEC-MODELS).
- Q-LV-2: who owns `show_hotkey.rs` and `hotkeys.rs`? PTT imports the shared key parser and `BindingError` from `show_hotkey.rs`, which is the show-app hotkey; neither file is in any write area. Owner: owner, raised 2026-12-14 (DEC-SHOW-APP-HOTKEY).
- Q-LV-3: MEM-006, MEM-007, MEM-008 route here by the default-module rule, but their code is Overview and replay code in host-core and ui-overlay; ui-overlay lists MEM-006 as an interface. Keep the routing or reassign? Owner: governance lead, raised 2026-12-14 (MEM-006).
- Q-LV-4: `apps/desktop/tests/voice*.test.ts` and `advice.test.ts` are in no write area. Owner: governance lead, raised 2026-12-14 (VOICE-002).
- Q-LV-5 (answered 2026-12-19, kept for traceability): UI-045 and C6 are in the baseline, and implementation source now exists. UI-045 remains NOT_RUN; the slice plan requires a separate owner go-ahead per track, while the reviewed decision log does not record one for the ring. C6 B-2 to B-4 is owner-released, but the bundled RWANG cuts still conflict with the rights gate (UI-045, VOICE-006, DEC-VOICE-ORB-APPLY-20261219; DEC-VOICE-C6-BUILD-RELEASE-20261221; docs/governance/records/2026-12-20-slice-plan-voice-orb-ring-and-interface-sound.md).
- Q-LV-6: `tools/voice-aliases/` appears in `state.json` write areas but not in the registry's local-voice row. Which source should govern its ownership? (docs/domains/README.md; state.json).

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
