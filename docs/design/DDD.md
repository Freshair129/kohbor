---
title: "Data Design Description (DDD)"
doc_id: "DDD"
status: draft
version: "0.3.8"
updated: "2026-12-11"
authority: "DEC-BASELINE; see DOCUMENT-CONTROL"
owner_role: "Data engineering owner; people not assigned"
approval_status: "not_approved"
---

# Data Design Description (DDD)


## Model boundary

This Data Design Description defines the logical model and lifecycle constraints used by the SRS, ICD and SDD. Physical table/file layouts, serialization choices, migration scripts and retention defaults are not all frozen. Resolve DEC-SESSION and DEC-RETENTION before claiming persistence acceptance; freeze each chosen schema, migration/rollback path and corrupt-state recovery behavior in the implementation's design record. The entity inventory below does not mandate one database table per entity.

This is the new product's logical model. It is not a prescription to create a database table for every row. Persistent local records, transient runtime state and remote account data have different lifetimes and access rules.

| Entity | Key / relation | Required information | Lifetime / authority |
| --- | --- | --- | --- |
| ProductIdentity | stable app_id | Display name, package IDs, data path, URI/signature namespaces | Version controlled; no secrets |
| UserSettings | local profile + schema_version | Locale, hotkeys, overlay, sensitivity, local cloud/mic preferences; no persisted peer activation, fresh join consent or room credentials | Local; validated atomic write |
| MatchSession | opaque local session_id + epoch | Supported mode, admitted owner/team, start/end and completion evidence | Local; never cloud or peer raw ID |
| Observation | source + generation + sequence | Value, availability, age, owner/session admission | Bounded memory; only permitted facts archived |
| LocalEvent | instance_id; logical order (session_epoch, sequence) | Catalog event type, taxonomy version, monotonic time, source facts, evidence quality | Local JSONL; no raw mic or peer stats |
| AudioOutcome | instance_id + decided time | Audio class, outcome reason, playback ID, package revision | Local JSONL beside events; detection and audio admission stay distinct |
| StaticCatalogRevision | content hash + patch | Hero/item/ability facts, source and coverage provenance | Local immutable version |
| Summary | session_id + snapshot version | At most 3 claims, event refs, timestamp, completion status | Local; no fabricated outcomes |
| PlayerMemory | schema + source fingerprint | Source-supported aggregates and forget cutoff | Local snapshot; bounded |
| MediaInstallation | opaque install_id + revision | Container/payload hashes, installer-bound authority class (only local_import until DEC-PACK-CRYPTO), publisher-claim state, verified registry | Local, installer owned |
| MediaLease | install revision + playback_id | Active immutable assets and completion/cancel fence | Runtime until playback/tail released |
| ClipRecord | local clip_id + media session | Time interval, verified event refs, path, coverage and partial reason | Local only; filename contains no raw player ID |
| PeerMembership | room/member + generation | Native credentials, consent generation, sequence, sample age | Memory only; never persisted |
| AccountSession | opaque account subject + generation | Broker-owned credentials and authenticated authority | Optional private account service |
| FriendRelation | two authorized account subjects | Mutual relation/block/settings; minimal projection | Private optional social storage |
| CapabilityLease | subject + installation + lease_id | Signed capabilities, expiry, key ID, revocation state | Native verifies; no gameplay gate |


## Analytics and replay records (DEC-ANALYTICS)

The existing replay library keeps its local raw match ID and source `.dem` path; neither is part of a cloud projection. The Analytics directory is keyed by the installation-specific match hash used by MEM-006 and holds `notes/*.md`, append-only `chat.json`, per-match user hero override when GSI has no matching history row, and the template-generated read-only `สรุปแมตช์.md` summary. It is separate from the evictable derived bundle directory. Bundle eviction marks the replay removed but preserves notes/chat until the user separately deletes them.

The provider registry is fixed to Anthropic, OpenAI, OpenRouter, Gemini, xAI, DeepSeek, Qwen, Ollama, LiteLLM and custom OpenAI-compatible endpoints. Fixed hosts and Qwen's closed host list are native-owned. User endpoints are revalidated before every request and allow HTTPS or HTTP literal loopback only; WinHTTP has no proxy, cookies are disabled, redirects are refused, and response/timeout limits remain in force. The user starts local model processes; Kohbor never starts them and blocks Analytics questions during draft, pregame and live phases. Each provider has an origin-bound current-user DPAPI key, per-provider consent, model and verification state. The renderer sees only set/unset and the last four characters of a sufficiently long key. Untested providers remain hidden; Developer mode can reveal but never verify them. Keys appear only in that provider's authentication header and never in content, renderer events, logs or ledger. A provider switch requires a visible consent warning because the earlier same-match conversation, including old-provider replies, is converted to the new request format and sent to the new provider. The ledger stores time, provider id, cloud/loopback class, model, sent/received bytes, known usage and status only; it has no prompt, response, URL path, note text, match identifier or key. Anthropic retains three closed model IDs; other providers accept validated fetched or typed IDs. Unknown usage/context stays unknown. If tools are unavailable, note creation requires a user action.

## Relationships

![DGM-006: Local logical entity relationships](../diagrams/rendered/DGM-006-logical-erd.svg)

[DGM-006 — editable source](../diagrams/source/DGM-006-logical-erd.mmd) · [Diagram notes](../diagrams/INDEX.html#DGM-006)

These relationships are local. There is no relationship permitting peer samples to populate PlayerMemory, and no account foreign key authorizing cloud export of local events.

## Availability and units

Every externally displayed observation has explicit availability: fresh, stale, unknown, invalid, unsupported or estimated. `estimated` is permitted only where a contract names the estimation method; own game-state fields have none, so they use the other five values. Unknown numeric values use null in normalized contracts and an em dash or explanatory label in UI. A real zero remains zero. A known-empty inventory slot is not an unknown slot.

Use integer milliseconds for local elapsed durations, integer seconds only where explicitly named respawn_seconds, percent in [0,100] for percentages, normalized coordinates in [0,1] for admitted map positions, integer game counters, decimal bytes for measured memory figures (no memory limit is set; DEC-RESOURCE-BUDGET) and full Working Set for memory accounting. Do not mix monotonic time with wall time or compare remote monotonic timestamps.

UTC timestamps are for evidence records and human correlation. Match progress/game clock is its own source-qualified domain; pause and unsupported modes cannot be approximated from a browser wall clock.

## Session identity

Keep raw game match ID and local platform identity in native local admission state. A positive string ID is not proof of ownership. A selected unit is not proof of the local hero. An opaque app session ID is not a replacement for these validation checks.

The [Game-State Intake Specification](GSI-INTAKE-SPEC.md) defines the M1 ownership check (token authenticity plus platform-identity cross-check), session-start evidence (match-key change, or a local session for a game without a match id) and restart continuity. Raw match and platform identifiers are never persisted; persisted session continuity uses keyed hashes and a strictly increasing `session_epoch`.

Invalidate admitted values on owner/team/session/source-generation changes. Stable UI entity key = session epoch + team/player slot; an identity revision prevents slot reuse from reusing a previous inspector response.

## Persistence and deletion

Use schema versions and migrations with backup/recovery paths. Memory clear first durably advances a nondecreasing logical/epoch forget cutoff comparable with archive source timestamps, then discards derived snapshots. This is not a process-monotonic clock value persisted across restarts; conservatively exclude sources with the same timestamp granularity. It must survive restart without re-learning earlier archives. A corrupt cutoff fails closed. Clearing memory and deleting history are separate user actions.

Define local-log and clip retention quotas before shipping. Until DEC-RETENTION closes, do not implement destructive automatic eviction or claim unlimited storage. On disk pressure, stop new recording or bounded writes with clear status; preserve usable files and core alerts.

Lab debug clips (LAB-002, DEC-LAB-DEBUG-CLIPS) exist only in builds with the Lab feature and only when `KOHBOR_LAB=1` and `KOHBOR_LAB_DEBUG_CLIPS=1` are set at launch. Data: per clip a folder `<app-data>/lab/lab-debug-clips/clip_NNNN/` (four or more digits, numbered after the highest existing clip) holding `sb_00.png` .. `sb_09.png` (unredacted 620 x 730 scoreboard crops, BGRA captured and stored as lossless RGBA8 PNG; up to 8 before and 2 after the trigger) and `clip.json` (schema 1: `clip_id` = `<session_epoch>-<n>`, `folder`, `trigger` {`kind`, `log_event`, `log_emitted`, `opening`, `game_clock_s`, `at_unix_ms`}, session epoch, app version, commit, capture geometry, per-frame panel-check numbers, `post_frames_missing`; -1 = unknown). No player name, account id, match id, OCR text or path is written by the app, although the pixels show names and avatars. Persistence: a clip is written into `clip_NNNN.partial/` and renamed when complete, so a partial clip is never counted as saved; the app removes only its own stale `.partial` folders at start and never follows links. At a total of 1,000,000,000 bytes saving stops for the session; nothing is evicted automatically. Erasure: the owner deletes the whole folder or any clip folder; the app keeps no index.

Media installation uses staging + integrity verification + atomic registry commit. Registry revisions and lease references prevent deleting or mutating assets currently in use. A local installation does not grant publisher authenticity or store entitlement.

## Provenance for static facts

Store game patch, source locator, retrieved date, curator/generator identity, input hashes, schema version and coverage status with every static catalog. No field defaults to latest. Untested hero classes and unverified damage interactions remain unsupported. Different source patches cannot be silently merged into an apparently current build recommendation.

## Related engineering diagrams

- [DGM-004 — Local data flow and lifetime separation](../diagrams/INDEX.html#DGM-004)
- [DGM-006 — Local logical entity relationships](../diagrams/INDEX.html#DGM-006)
- [DGM-015 — Durable forgetting without history deletion](../diagrams/INDEX.html#DGM-015)
- [DGM-019 — Own-source admission and freshness](../diagrams/INDEX.html#DGM-019)

Read each figure with its catalog notes and linked SRS requirements. Short labels do not replace failure, consent or cancellation guards. The [diagram index](../diagrams/README.md) provides editable sources and maintenance rules.
