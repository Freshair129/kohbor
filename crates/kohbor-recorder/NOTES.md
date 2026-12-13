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

## Slice S8-2 (OBS-001, OBS-004)

Scope: pure, injectable OBS WebSocket v5 handshake logic, a literal-loopback
endpoint guard, an explicit user-intent control surface, and recorder failure
isolation with a bounded pending-save queue. No socket, thread, timer, internal
clock, alert or telemetry dependency is present. Evidence class: source + synthetic
only.

### Taken from requirement text

- OBS control uses authenticated loopback WebSocket v5 and starts only on user
  action; recording never enables an implicit microphone (OBS-001).
- Credentials remain local; there is no cloud or stream upload (OBS-001 failure).
- Recorder failure, authentication loss, disk pressure or OBS restart degrades
  recording independently, and status reports recorder unavailability while
  local alerts continue (OBS-004).
- Pending saves are bounded; OBS-004 also requires trim work not to block the
  critical path (not implemented or demonstrated in S8-2).

### Implementation choices (taken by the coordinating session on the owner's standing instruction of 2026-12-13 to take the recommendation; not requirement text; the owner may overrule)

- MAX_MESSAGE_BYTES = 65,536; stored peer strings are limited to 1,024 bytes;
  outgoing request IDs are 1–64 ASCII bytes from [A-Za-z0-9_-].
- MAX_PENDING_SAVES = 4 and SAVE_TIMEOUT_MS = 30,000; expiry occurs at
  age >= SAVE_TIMEOUT_MS.
- eventSubscriptions = 0; no OBS events are requested.
- Allowed host spellings are exactly 127.0.0.1, ::1, [::1], and localhost
  (ASCII case-insensitive). The connector receives a literal IP:
  localhost maps to 127.0.0.1, avoiding DNS rebinding.
- Recorder reasons are NotRunning, AuthLost, DiskPressure, Restarted, and
  ProtocolError (ProtocolError is an implementation choice for hostile or invalid
  peers).
- An OBS whose Hello carries no authentication challenge is accepted on loopback
  without a password (OBS decides whether authentication is enabled); this crate
  sends credentials only when OBS asks for them.
- Recovery never reconnects automatically; only an explicit user start leaves
  Unavailable for Connecting. An explicit stop from Unavailable is a no-op that
  preserves its reason and returns no drained saves. A stop from Connecting or
  Ready returns the session to Idle and drains pending saves as Failed.
- Overlapping clips stay unmerged; S8-2 does not change the S8-1 planner.
- The save margin remains exactly event time + 15 seconds.
- Session request IDs use `k-<n>` and map to at most `MAX_PENDING_SAVES + 2`
  outstanding requests; unknown and already-resolved response IDs are ignored.
- A successful OBS save response resolves as `Saved { measured: None }`; the
  planner reports `NotSaved(Unmeasured)` because this slice subscribes to no events
  and has no measured saved interval.
- Caller-supplied event IDs are limited to 1..=128 ASCII bytes from
  `[A-Za-z0-9._:-]`.
- `UserAction::Stop` stops a Connecting or Ready local session and drains pending
  saves; from Unavailable it preserves that status and returns an empty list. It
  does not add an OBS stop request.
- Public session operations include `connect`, `start_replay_buffer`, `start_record`,
  `request_save` with a caller timestamp, typed `poll`, `stop`, caller-reported
  disk/restart observations, `expire`, status, and pending-save count. The public
  session queue-enqueue bypass was removed.

### Known limits

- An OBS `ok` response means that the save request was accepted; it does not prove
  that a clip exists. There is no `ReplayBufferSaved` subscription, so coverage
  remains Unmeasured until a later slice supplies a measured interval.
- Responses are matched by request id only; `requestType` is not checked.
- Trim code and non-blocking critical-path behavior are not demonstrated here;
  this slice contains no trim implementation.
- `UserIntent::explicit` is public. “Only from a user gesture” is a caller
  convention enforced by review, not by the type system.
- `localhost` maps only to `127.0.0.1`; OBS bound only to `::1` is reachable only
  with the `::1` spelling.
- Secret values are redacted in Debug and error output, but they are not zeroized.
- Disk-pressure and OBS-restart observations are supplied by the caller; how the
  caller detects them is outside this crate.
- Event IDs must contain 1..=128 bytes, all from `[A-Za-z0-9._:-]`.
- Enqueue rejects a timestamp later than the caller's `now_ms`. If the clock moves
  backwards after enqueue, expiry treats the save age as zero and retains it; the
  caller owns the monotonic-clock contract, and the queue remains bounded.

### Protocol assumptions

The opcode and close-code mappings follow the published OBS WebSocket v5
protocol as known to the author. They were not verified against a running OBS.
Native OBS run: not done.

### Auth vector provenance

The test vector was computed independently with Python hashlib from the
documented formula. It is not an OBS-published vector.

### Open questions carried forward from S8-1

1. Duplicate/overlap merging: S8-2 touched this only to reaffirm that overlapping
   clips stay unmerged; planner behavior is unchanged.
2. Save margin after event + 15 seconds: S8-2 touched this only to confirm the
   margin stays exactly event + 15 seconds.
3. Plan reason codes replay_expired and trim_skipped: untouched by S8-2.
4. Pending-save queue bound and timeout: addressed as implementation choices,
   with a queue limit of 4 and a timeout of 30,000 ms; OBS-004 gives no numeric
   values for either choice.
5. Mapping actual saved interval from OBS timestamps and file duration:
   untouched by S8-2.
6. Mapping owner and session-bound event identity to kohbor-events types:
   untouched by S8-2; these types remain local without a kohbor-events dependency.

### Evidence

This worker did not run native OBS acceptance; no live PASS is claimed. Cargo
test/clippy/fmt are run by the coordinating session, and results are recorded in
the commit report, not here.
