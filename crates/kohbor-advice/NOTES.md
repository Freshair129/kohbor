# kohbor-advice notes

Scope: ADVICE-003 (closed cloud projection). Pure logic; evidence class is source plus synthetic only. No network, no client, no clock, no runtime dependency (`serde_json` is a dev-dependency used only to read the schema in the drift test). Contract: contracts/cloud-context.schema.json (not edited). Routes: docs/security/SECURITY-PRIVACY.md (data route matrix, separate consent states).

Why a crate and not a module: the projection must have no path to settings, files, network or the desktop host, and a crate with an empty `[dependencies]` enforces that at build level; `apps/desktop/src-tauri` can depend on it later. Cost: one workspace members line.

Guards: consent is an input boolean and is checked before the input is read. Each allowed path is read one by one into the output type; the local state is never serialized. `CloudContext::to_raw` destructures without `..`, so adding an output field fails to compile until handled, and `tests/schema_drift.rs` fails when the output, the allow-lists and the schema property sets differ.

## Open questions (not in requirement text; choices made here are provisional)
1. "Fixed non-player instructions" (ADVICE-003 statement) has no field in the schema, so the projection carries none. Where the fixed persona/instruction text lives and how it is attached to a request is undefined.
2. Field semantics are not defined: unit of `net_worth`, `gold` (unreliable vs total), which GSI path feeds each field, what "coarse phase" thresholds are (pregame/early/mid/late/postgame boundaries). The projection takes an already-coarse `phase` string from the caller and maps anything outside the enum to `unknown`; it does not derive phase from a clock.
3. Invalid values (wrong type, out of the schema range, fractional integer, bad hero id pattern) become unknown (`null`), not an error and not clamped. The requirement says only "unknown stays unknown"; rejecting the whole build is the alternative.
4. Integer fields accept only integers (a float 2.0 is unknown); percent fields accept integers or finite floats. Unspecified.
5. Extra fields in the local state are ignored (never read), not an error: AC-ADVICE-003 says "extra fields are rejected", which is implemented as `validate_wire` rejecting any extra or missing key in the output. Whether `build` must also fail when the input holds forbidden keys is open.
6. No size cap, rate limit, request frequency or retry rules exist in the requirement text; none implemented. Output is bounded by construction (fixed keys, hero id at most 114 bytes).
7. Consent generation (ADVICE-004) is not modelled: `build` takes a boolean. The caller must read `cloud_advice_consent` (apps/desktop/src-tauri/src/settings.rs) and bind the result to the consent generation; see advice-002-open-questions in the coordination ledger, question 3.
8. Schema version `1.0.0` is a constant; the drift test fails if the schema's const changes. Minor-version handling is open.
9. The input type `Raw` is a neutral tree, not the GSI type; the adapter from GSI/local state to `Raw` is not written and not specified.
