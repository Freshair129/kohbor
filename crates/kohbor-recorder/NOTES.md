# kohbor-recorder notes (slice S8-1, pure logic)

Scope: clip window, measured coverage, event eligibility (OBS-002, OBS-003). No OBS, no I/O, no clock. Evidence class: source + synthetic only.

## Taken from requirement text
- 30 s pre-roll, 15 s post-roll, using actual timestamps (OBS-003).
- Partial coverage and a partial reason are reported; full coverage is never fabricated (AC-OBS-003).
- Whole-buffer save is not proof of exact trimming (OBS-003 failure text): `Full.exact_trim` is true only when saved == requested.
- Admitted, session-bound events only; wrong-owner, stale and out-of-session cannot qualify (OBS-002). `CandidateEvent` has no voiced/suppressed field.
- A save timeout is not a successful clip (SDD state flow): `NotSaved(SaveTimedOut)`.

## Implementation choices (not requirement text)
- Reason codes `BufferShortPre`, `BufferShortPost`, and not-saved codes are derived from measured numbers only.
- A future epoch is rejected (`FutureEpoch`); an unknown owner is rejected (`UnknownOwner`).
- Window start before timeline zero clamps to zero (so pre-roll is then short by construction; the coverage math still decides what is reported).

## Open questions (requirement text is silent; nothing invented)
1. Duplicate/overlap merging: no requirement defines it (the plan's "coalesce" rule awaits S8-0). The planner does no merging; each eligible event gets its own window.
2. Save margin after event+15 s: not stated; `earliest_save_at_ms` is exactly event+15 s.
3. Plan reason codes `replay_expired` and `trim_skipped`: not in requirement text; need S8-0 to define them (they belong to later slices with real save/trim receipts).
4. Bound on the pending-save queue and save timeout value: OBS-004 says bound, gives no number (S8-4).
5. Time base: how a measured saved interval is derived from OBS timestamps and file duration (S8-3/S8-5); this crate takes it as given.
6. How "owner" and "session-bound" map to kohbor-events types (Tick.session_epoch exists; owner field does not). Types here are local, no dependency on kohbor-events.
