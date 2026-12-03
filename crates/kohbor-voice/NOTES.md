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
