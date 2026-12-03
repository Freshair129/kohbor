# kohbor-voice notes

Scope: VOICE-003 (turn state machine) and VOICE-004 (bounded PCM buffer behind `CaptureDevice`). Pure logic; evidence class is source plus synthetic only. Lifecycle source: docs/diagrams/source/DGM-009-voice-lifecycle.mmd.

Numbers taken from requirement text only: 250 ms minimum hold, 15 s maximum (VOICE-003); 480000 bytes mono 16 kHz i16, 2 s open timeout (VOICE-004).

## Open questions (not in requirement text; choices made here are provisional)
1. Hold is measured from press time, not from entering Listening. Preparing time therefore counts toward the 250 ms and 15 s. Unspecified.
2. Boundaries are inclusive: hold of exactly 250 ms is accepted; 15 s and 2 s trigger the cap and timeout. Unspecified.
3. Release while still Preparing: under 250 ms gives ShortInput; at or over 250 ms gives `ReleasedWhilePreparing`. The diagram has no such edge and the SDD reason list has no such reason.
4. The 2 s open timeout is enforced in `PcmCapture`, not in `TurnMachine`; the caller maps `CaptureError` to `EndReason` via `fail`. Whether Preparing as a whole has a bound (QUALITY-006 says cold preparation <= 10 s) is not modelled.
5. Terminal state is collapsed: `Ended` returns the reason and the machine is Idle at once. The diagram's Terminal state with "cleanup complete" and a cleanup-then-new-generation order is left to the caller.
6. Press with no opt-in during an active turn is rejected and the turn is kept. Unspecified.
7. EndReason has `RejectedInput`, `ModelMissing`, `MicOff` without a producer in this crate; the reason list in SDD section 7 is the only source and the contracts/error-catalog.json mapping was not checked.
8. PCM handoff and zeroization deadline is DEC-VOICE-BUFFER (open). `PcmHandoff` zeroes on drop and `cancel` zeroes immediately, but no time deadline is enforced. The buffer grows lazily up to the bound (no preallocation).
9. Mic opt-in, PTT registration (VOICE-002), priority preemption plumbing (VOICE-006) and model readiness (VOICE-007) are out of scope.

## STT provider port (`src/stt.rs`; VOICE-004/005/007; evidence class source plus synthetic only)
`SttProvider` port, typed `SttState` (preparing, missing model, device error, permission denied, timeout, unavailable), default `UnavailableStt`, and `SttDriver` (fencing by `Generation`, counters, zero-after-call). No engine, no cloud fallback (VOICE-005 text). Open questions, none in requirement text:
10. The STT timeout value is not specified (VOICE-007 names a timeout state only). `SttConfig.timeout_ms` has no default; the caller must supply it. QUALITY-006 (cold preparation <= 10 s) was not applied.
11. Timeout is judged after the fact from injected time: a result arriving at or over the limit becomes `Timeout` and the text is discarded. A real runner needs a way to be cancelled mid-decode; the port is synchronous and that is not modelled.
12. Audio lifetime: the driver zeroes the handoff as soon as the provider call returns. A runner that decodes asynchronously would need the PCM beyond that call; that is exactly DEC-VOICE-BUFFER (open: single owner, bounded decode lifetime, zeroization deadline). Not decided here.
13. `Preparing` is returned as a failed turn and counted as one; whether it should instead keep the turn open and retry within a bound is unspecified.
14. Superseded turns are counted in `turns` and `cancelled`, with latency, not as failures. Whether cancelled turns belong in completion statistics is unspecified.
15. `SttState::end_reason` maps only MissingModel, DeviceMissing and PermissionDenied. Timeout, Preparing and Unavailable have no matching `EndReason` (OpenTimeout is the capture open timeout); contracts/error-catalog.json was not checked.
16. The owner has indicated a possible change of the local-only rule; it is not a recorded decision, so no cloud code or fallback exists.
17. `Transcript` bytes are zeroed on drop, but the caller of `text()` can copy them; ownership after admission is outside this crate.

## Local STT sidecar (`src/sidecar.rs`, `tools/voice/faster_whisper_sidecar.py`; VOICE-004/005/007; evidence class source plus synthetic only)
`SidecarStt` implements `SttProvider` over a persistent local child (command injected via `SidecarConfig`, no default path, no shell, std only). Protocol v1: header line `KSTT1 16000 1 i16le <bytes>` then raw PCM (<= 480000 bytes), one JSON reply line with state `ready|preparing|missing_model|device_error|timeout|unavailable` and `text` for ready. Tests: `tests/sidecar.rs` (custom harness, the test binary re-executes itself as a synthetic fake sidecar) and `tools/voice/test_faster_whisper_sidecar.py` (spike venv, synthetic TTS wavs, small model on CUDA). Not run: the Rust host against the real Python sidecar end to end; real speech; the GPU under match load; large-v3-turbo through the sidecar. Open questions, none in requirement text:
18. Choice not decided: local sidecar (this) versus cloud as the default. No cloud code exists (see 16).
19. Packaging Python, faster-whisper, ctranslate2 and the NVIDIA cuBLAS/cuDNN wheels into the shipped app is not decided. Licences of faster-whisper, ctranslate2, the NVIDIA wheels and the model weights are UNVERIFIED (trial report lists them from memory); redistribution terms were not read.
20. The sidecar runs persistently (model stays loaded, about 0.6 s per 3 s clip in the trial) and is killed on timeout, cancel and any protocol error, so the next turn pays a model load (2-6 s, answered `preparing`). Whether a persistent resident process is acceptable for memory and VRAM (small needs about +530 MiB beside qwen3.5:9b) is not decided.
21. Mapping choices: a cancelled call returns `Unavailable` because the port has no cancelled state (the driver drops it as superseded); a malformed reply, early exit, spawn failure or oversize request is `Unavailable`; `device_error` maps to `Device(Missing)` (the protocol cannot say permission denied); a `timeout` reply is accepted but the reference sidecar never sends one. `preparing` keeps the child, every other state ends it.
22. Zeroization: the PCM handoff and the request bytes are zeroed on every path, but the child process, the OS pipe buffers and Python's own copies (numpy arrays, text strings) are outside this crate's control. Same open item as 12 (DEC-VOICE-BUFFER).
23. `SidecarStt` cancel is cooperative through `CancelToken` and the injected clock is read about every 5 ms of real time. The timeout value has no default (see 10); the model choice (small versus large-v3-turbo) and `--language` default (auto-detect) are not decided.
24. No download or network call in the script (`HF_HUB_OFFLINE`, local directory only), but it was not checked with the network disabled.
