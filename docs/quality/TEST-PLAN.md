---
title: "Software Verification Test Plan"
doc_id: "TEST-PLAN"
status: "draft"
version: "0.3.6"
updated: "2026-12-08"
owner_role: "Verification lead — unassigned"
approval_status: "not_approved"
authority: "DEC-BASELINE; defines the verification strategy, procedures, evidence classes and gates for the SRS requirements. It verifies the baseline and cannot change it."
---

# Software Verification Test Plan

## 1. Scope and present evidence

Verify the [SRS](../requirements/SRS.md), its 87 registered requirements, and [PRD needs](../product/PRD.md). The [NFR](NFR.md) owns measurement definitions and unchanged thresholds; [UAT](UAT-PLAN.md) records player acceptance. Link procedures and results through the [RTM](../requirements/RTM.csv).

Highest risks are false reassurance, incorrect event audio, unconsented disclosure, stale asynchronous work, game interference, and corrupted installation/persistence. Cover full MVP separately from peer/social extensions and deferred premium capabilities. A limited demonstration does not certify full MVP.

Included [fixtures](../../fixtures/index.json) test selected structural/semantic contracts and arithmetic. The supplied [Gherkin scenarios](../../acceptance/scenarios.feature) are test designs requiring application bindings. Neither proves application integration, native behavior or live performance. All new application results start **NOT_RUN**.

## 2. Responsibilities and environments

| Unassigned role | Responsibility |
| --- | --- |
| Verification lead | Coverage, environment manifest, evidence and defect triage |
| Engineering owner | Reproducible candidate, instrumentation, automated bindings and fixes |
| Privacy/security reviewer | Outbound projections, authority and failure-path review |
| Native/UAT operator | Controlled Windows/device/live tasks and raw observations |
| Product/release owner | Scope decisions and explicit acceptance; no approval recorded here |

Use unit/state-machine tests; schema/golden tests; real socket/provider integration; browser interaction tests; installed Windows tests; and live game/acoustic/resource tests. Record exact source/artifact/dependency/model hashes, OS/build, hardware, audio device, patch and configuration. Initial certification targets Windows x64 builds 19045/26100, live All Pick Ranked/Unranked, 1920×1080 primary display, 100% DPI, borderless fullscreen/default minimap. Native injected-input evidence is distinct from live-match evidence. Use isolated test profiles, authorized synthetic media and test accounts; preserve user files.

## 3. Entry and exit

Before a procedure: identify requirements, candidate, expected trace, test-data reset, instrumentation and evidence destination. Close its blocking [decisions](../governance/DECISION-LOG.md), including interfaces, motion admission, media trust, models, session eligibility or retention where applicable. Missing prerequisites block that procedure; independent work continues.

A slice exits when its required methods pass, contradictory results are resolved, and limitations are recorded. Release additionally requires all mandatory selected-scope NFR/native/live/privacy/update evidence and explicit acceptance. An unavailable state can pass a failure-behavior test without satisfying the missing capability's success gate.

## 4. Verification procedures

**TP-01 — Startup and platform.** CORE-001–005. Launch installed never-signed-in and signed-in-offline profiles (there is no guest profile once the `required-signin` gate is on); exercise account switch, resource-containment setup failure, occupied ports and unsupported configurations. Confirm failure occurs before UI when containment fails, valid local functions remain available, and setup preserves unrelated configuration. Retain startup/process receipts and file comparisons.

**TP-01 gate cases (CORE-001, ACCOUNT-005, ACCOUNT-006; DEC-REQUIRED-SIGNIN-GATE-20261216).** Each case is a separate result with its own evidence class; SYNTHETIC cases use an injected clock and fake provider, and no synthetic or replayed case stands in for a NATIVE or LIVE one. (a) Never-signed-in profile with network: the sign-in screen shows and every player-facing output is stopped. (b) Never-signed-in profile without network: the sign-in-needs-the-network screen shows and nothing is started. (c) Signed-in offline within 30 days of the last successful online refresh, just inside the limit and just past it: opens without a prompt, then shows the verification-needed screen. (d) Session rejected by the server on refresh: the revoked screen shows, account data is erased, local history is kept. (e) Clock set back: treated as expired validity. (f) Validity runs out or the session is revoked while a match is active: nothing locks, no browser opens, sign-out is refused, and the lock follows the end of PostGame; the live case needs a fresh owner go-ahead and cannot be claimed from a replay. (g) While gated, overlay, orb, HUD, draft strip, timers, announcer, voice and alerts are stopped and resume without a restart when the gate opens, and intake, tray, Quit and the updater keep working. (h) A slow or hung account call never blocks intake, overlay or alert paths. Procedures, results and artifact hashes are NOT_RUN.

**TP-02 — Data and vision admission.** DATA-001–006, VISION-001–003. Replay admitted, malformed, wrong-owner/team and unsupported inputs; test age 2,000/2,001 ms, regressed clock, genuine new session and late responses. Interrupt vision independently. Assert invalid input never refreshes freshness, unknown differs from zero, stale generations are discarded, and valid telemetry survives vision loss. Retain source/read-model traces.

**TP-03 — Audible-alert lifecycle.** ALERT-001–007. Compare golden arithmetic, then drive complete admitted motion traces. Test high score without coordination, continuing absence beyond cooldown, confirmed reappearance, time-decay-only score reduction and coverage loss. Verify 30-second global/60-second contributor fences and separate >5-second missing notification with ≥10-second audio cooldown. Require mapped critical media for the positive path. Missing media must report not-ready. Confirm no substituted audio, all-clear from decay, or replay after cancellation.

**TP-04 — Media and installation.** MEDIA-001–008. Validate catalog duplicates/ranks; install valid, oversized, traversal, duplicate-record, bad-hash and corrupt-media packages. Test highest-event mapping absent, detected respawn, hostile publisher claim, repeated install request and activation during a match/lease. Assert silence without lower-rank fallback, unchanged healthy selection on rejection, independent installed/deferred status, and synchronized audio/visual cancellation. Compare registry and payload digests before/after failures. Catalog, priority-matrix, outcome-code and decode-probe cases follow [EVENT-AUDIO-SPEC](../design/EVENT-AUDIO-SPEC.md); `latency_probe` measurements are engineering evidence only and never satisfy QUALITY-001 acceptance.

**TP-05 — UI and focus.** UI-001–007. Exercise neutral startup, unknown cards, explicit selection, changing hero/session, keyboard/Escape, overlay positioning and multiple control viewports. Verify map topology, visible focus, truthful fields and discarded late inspector responses. For the UI-002 Idle Board (CR 2026-12-16), cover each headline state and its precedence (host lost, Steam missing, GSI not installed, Dota closed, launching, GSI restart, stale or problem, loading, ready), that GSI waiting while Dota is closed is not a problem, that no hero card or 'ไม่ทราบฮีโร่' appears in none/menu, loading, unknown or host-lost, the last-match card source order and its summary collapse and reopen, no scroll at the listed sizes, and a live cold-start to post-game to menu pass; each in its own evidence class (NOT_RUN until built). Confirm actual Windows click-through, DPI and focus independently of browser screenshots. For UI-007, verify only the dedicated timer strip receives clicks, does not activate Dota, stays below the top bar and clears game banners/tooltips, and excludes its own pixels from capture.

When scheduled, verify UI-009 and UI-010 separately under TP-05. For UI-009, demonstrate empty-window focus feasibility before panel work. Then record Dota foreground throughout 200 orb or panel clicks in a live or bot match. Exercise guarded hover, outer 8 px pass-through, protected region clearance, Settings off, keyboard twins, unsupported phase and exclusive fullscreen. Induce activation and verify logging and fail-closed behavior. Test same-admission panel closure and locking with TP-03, and measure cue deadline with TP-13. For UI-010, verify display-only behavior and phase transitions on Windows, clearance against both owner screenshots, repick/swap invalidation, the v2 5b gate and absence of player names.

**TP-06 — Voice.** VOICE-001–007, QUALITY-006–007. Test microphone default-off, hotkey collision/remap, 249/250 ms hold, 15-second cap, device/open timeout, missing model and new-turn supersession. Interrupt every active voice stage. Verify bounded transient buffers, release and no stale resumption. Run NFR language/latency measurements; fixture scoring is not recognition evidence.

**TP-07 — Memory.** MEM-001–005. Hand-calculate complete/partial-session aggregates; interrupt snapshot replacement; forget, restart and corrupt the cutoff. Assert no recovered pre-cutoff memory, at most three supported summary points, and byte-identical retained journals. Run NFR query/storage measurements after eligibility and byte-unit decisions close.

**TP-08 — Advice and privacy.** ADVICE-001–004; COUNSEL-001–003 and AGENT-001–004 only when scheduled (reflex offline versus counsel unavailable, memory off/on, forget not relearned, vendor-terms gate, no identifiers in prompts); cross-check VOICE-005, MEM-001 and PEER-009. Capture requests at controlled API/CLI/relay boundaries with separate consents off/on. Inject forbidden voice, memory, enemy and identifier fields; withdraw consent during pending responses/retries. Assert closed projections, no forbidden egress and no late display/cache use. Retain sanitized field evidence including errors/cancellation; exclude secrets and microphone content.

When scheduled, verify STATS-001–003 under TP-08 with a controlled provider. Check default-off, unrelated sign-in/consents, actual closed request fields, extra-field rejection before transport, revocation with an in-flight response, cache deletion across restart and unaffected local core. Test cache age at 24 h and 7 d, every availability state, source/window/fetch time/sample labels, and samples immediately below and at the preset minima. Confirm the previous hero's values, silent fallback and win-chance percentages never appear.

**TP-09 — Peer extension.** PEER-001–010 (PEER-010: abilities scope off sends nothing; withdrawal clears; zero cooldown never shown as ready). On two controlled devices, test unchecked consent, mismatched scope, sequence replay, frozen UI, timeout/null-probe recovery, leave-during-join, owner expiry and invitation rotation versus kick. Inspect persistence. Assert immediate withdrawal, bounded workers, conservative freshness, no token exposure and no saved peer stats.

**TP-10 — Social extension.** SOCIAL-001–003. With reviewed service contracts/test accounts, exercise mutual friendship, presence, invitation redemption/replay/expiry and account revocation. Inspect transaction receipts. Require separate fresh sharing consent; reject unauthorized joins without a fallback route or unintended peer disclosure. Also, when scheduled: CORE-001 first launch offline versus a signed-in offline start, ONLINE-001–005 (consent declined, revoked with uploads in flight, forbidden upload kinds, no pre-ticked switches) and the sign-out upload fence of ACCOUNT-005.

**TP-11 — Recording.** OBS-001–005, VISION-004. Explicitly start authenticated loopback OBS; request clips with sufficient and insufficient history; interrupt auth, process and disk availability. Check actual save/trim timestamps against 30-second pre-roll/15-second post-roll, partial labels and real files. Report app, OBS and combined resources separately; recording retains acoustic/FPS gates. A combined-profile pass awaits the recorded budget decision.

**TP-12 — Update and capability authority.** UPDATE-001–004; PREMIUM-001–005, SUB-001, WALLET-001–002 and UI-007 only when scheduled. Reject invalid signatures, defer unsafe installation, simulate interruption and verify approved recovery with migration compatibility. Compare candidate/stable bytes and signatures. For paid capabilities, test a forged entitlement, an empty balance mid-match, a subscription lapse mid-match, offline pack use versus offline analytics, double spend of one reservation, expiry/revocation and late detail responses; the protected set and map persist without fabricated authority. Use test keys/services; this plan does not authorize publication.

**TP-13 — Quality budgets and certification.** CORE-002, QUALITY-001–008. Verify actual child-process containment. Measure T3−T0 from acquisition due/input arrival to loopback first audio: ≥300 samples/scenario/profile, p50≤250 ms, every sample≤300 ms; all 100 overlap trials must pass. Warm up two minutes; measure each NFR phase ten minutes × three runs at one-second sampling. Enforce CPU≤10%, report full Working Set and, when the GPU is used, dedicated GPU memory per process with raw receipts (no RAM or VRAM limit until the owner sets one from the first baseline; the VRAM method is stated before measurement), and ≤3% FPS loss per three matched ≥60-second pairs. Apply per-class vision, warning, language and ≥10-live-session-per-cell protocols without changing denominators.

**TP-14 — In-game top-bar reader.** VISION-005. Exercise the synthetic slot, freshness, session-epoch, team, unknown and setting cases, including the dead-mark callback and minimap-failure isolation. Inspect source behavior for a single acquired frame feeding the paired minimap and top-bar crops; confirm no observation is persisted. Use UAT-13 for Windows native/live behavior and report measured accuracy and cost without adding thresholds.

**TP-15 — Last-seen minimap.** UI-027. Replay the recorded GSI payloads and synthetic fixtures for visibility changes, repeated hero identities, dead and unknown life states, stale/backward clocks, settings and persistence boundaries. For AC-5, record a live match with the Lab minimap recorder, run `tools/last_seen_ac5_from_recording.py` on that recording, inspect its contact sheet, then pass its sample JSONL to `tools/last_seen_transform_error.py --gate-median-px 4`. The existing minimum of 20 samples and median gate of 4 px are unchanged; report the maximum and bind the crop profile and map build. The current `map_build=null` record does not yet qualify the per-map-build rule. Keep `--self-test` results labeled synthetic. Use UAT-14 for full native/live acceptance; apply only the existing UI-027 criteria.

**TP-16 — Lab minimap recorder.** LAB-001. Use the isolated synthetic recorder inputs to check consent, fresh confirmed-crop admission, bounded queue behavior, manifest contents, capacity behavior and selected-match deletion. After restart, open the Lab page to invoke the lazily initialized service; automatic resume is not a LAB-001 acceptance condition. Keep fixture results labeled synthetic.

**TP-17 — Replay library recovery and retention.** MEM-007. With isolated replay-library fixtures, open a library with a complete canonical match folder missing from `index.json`, a suppressed folder and an unreadable/incomplete folder; then exercise a watched-match `storage_conflict` alongside other eligible matches. Verify orphan adoption, suppression, per-match isolation, automatic queueing, interruption recovery and the existing retention rules. Use UAT-16 for Windows native verification; do not modify the user's Dota files.

**TP-18 — Lab debug clips.** LAB-002. With synthetic scoreboard crops, a temporary folder and an injected clock, check that nothing starts unless both launch switches are `1`, the 8-frame ring bound and session clearing, frame age, a 10-frame clip with exact PNG pixels and `clip.json`, the post-frame timeout, non-blocking hand-off to a full queue, per-kind, per-session and spacing limits, the flat-reject predicate, stop at the total cap without deletion, stale `.partial` cleanup that never follows links, a failed write leaving no clip folder, and a path-free `lab_debug_clip_saved` line whose trigger fields equal `clip.json`. A source scan checks every hook is behind the `lab` feature, and a build without it is checked. Clips are diagnostic only; a synthetic pass is not native or live evidence.

## 5. Results, defects and reruns

Record NOT_RUN, PASS, FAIL, SKIP or INDETERMINATE with expected/actual results and local raw-evidence references. SKIP, missing hardware and empty samples cannot satisfy mandatory gates. Retain timeouts and failures; never average away a failed maximum or pair.

Defects record reproduction, requirement/procedure IDs, exact build, impact, evidence and owner role. Privacy/authority violations, false-safe behavior, destructive corruption and required-gate failures block the affected acceptance claim. Reproduce the failure, fix it, rerun the impacted procedure and justified regressions; preserve prior receipts. Only a recorded scope/requirement decision may change acceptance. No signatures or approvals are supplied by this draft.
