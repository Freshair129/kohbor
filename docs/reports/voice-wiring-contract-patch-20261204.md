# Voice host wiring: contract patch text for the integration owner (2026-12-04)

Nothing under contracts/** was edited. Branch feat/voice-host-wiring adds two Tauri commands and one
status reply; their shapes are below so the integration owner can add them. Source of truth for the shapes:
apps/desktop/src-tauri/src/voice/host.rs (`VoiceStatusReply`) and commands.rs (`voice_status`, `voice_set_mic_consent`).

## 1. Command replies (new schema, suggested file contracts/voice-status.schema.json)

`voice_status` returns (all keys always present, closed enums, no text, no generation):
- `state`: "stopped" | "unavailable" | "idle" | "preparing" | "listening" | "transcribing" | "answering" | "speaking"
- `providers`: "unavailable" | "configured" (the default build always reports "unavailable")
- `mic_consent`: boolean (persisted `voice_mic_consent`, re-read on each status request)
- `ptt_registered`: boolean
- `last_outcome`: null | "mic_consent_off" | "completed" | "cancelled" | "failed"
- `failure_stage`: null | "capture" | "stt" | "answer" | "tts"
- `failure_kind`: null | "preparing" | "missing_model" | "device_missing" | "permission_denied" | "timeout" | "unavailable"

`voice_set_mic_consent(enabled: bool, consent_accepted: bool)` returns boolean (the stored value) or the error string
`CONSENT_REQUIRED` (already in contracts/error-catalog.json), plus the existing settings write errors.

## 2. error-catalog.json (codes the host already emits; none exist yet)

PTT_HOTKEY_* (emitted by ptt_hotkey.rs): `PTT_HOTKEY_TURN_ACTIVE`, `PTT_HOTKEY_PREFS_WRITE_FAILED`,
`PTT_HOTKEY_THREAD_START_FAILED`, `PTT_HOTKEY_REGISTER_FAILED:<win32 code>`, and the parse codes derived from the
SHOW_HOTKEY_* family with the PTT_HOTKEY_ prefix. Suggested entry shape: copy the existing SHOW_HOTKEY_* rows.
VOICE-007 failure kinds above need catalog rows when the renderer shows them (NOTES.md already flags the EndReason gap).

## 3. runtime-status.schema.json

No change made. The renderer pulls `voice_status`; a `voice` block in runtime status is optional and would reuse section 1.

## 4. Capabilities

apps/desktop/src-tauri/capabilities/default.json grants only `core:default` to the control window; app commands are not
listed per command in this repo (no build.rs AppManifest), so no capability edit was needed. Both commands also call
`require_control(&webview)` so only the control window can invoke them.
