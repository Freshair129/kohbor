# kohbor-memory notes

Scope: MEM-002 (atomic versioned snapshot) and MEM-003 (durable forget cutoff), pure local logic. Every rule below is
from the requirement text or DDD.md / SECURITY-PRIVACY.md; the choices marked "design choice" are not in the text.
Evidence class: source + synthetic tests only.

Design choices (not stated in the text; reviewable)
- Cutoff is a `u64` logical/epoch value; a source is admitted only if its timestamp is strictly greater (text: "at or before cutoff cannot be re-learned", "exclude same-granularity timestamps").
- `forget(requested)` stores `max(existing, requested)`; the caller supplies the value (no clock read in the crate).
- Files: `forget-cutoff.json` and `memory-snapshot.json` in a caller-given directory; names and JSON layout are mine.
- Snapshot records `cutoff_at_build`; a snapshot older than the current cutoff is refused (covers a crash between "cutoff written" and "snapshot deleted").
- Atomic write is a local copy of apps/desktop/src-tauri/src/atomic.rs behavior (that file is in the app crate, not a dependency).

Open questions (not in the text)
1. Missing cutoff file is treated as "never forgotten". If the file is deleted after a forget, forgotten data can be re-learned. Should the missing state be distinguished (e.g. a marker written at first run)?
2. A corrupt cutoff blocks `forget` and snapshot writes and is never overwritten. What is the recovery path (user reset, rebuild from archive max timestamp)? Not specified.
3. Cutoff unit and the archive timestamp unit/granularity (seconds? ms?) are not fixed here; the text says only "logical/epoch" and "same granularity".
4. Snapshot payload schema, schema migration/backup (DDD.md "backup/recovery paths") and the fingerprint algorithm (what is hashed) are out of scope; the fingerprint is an opaque string. MEM-002 failure_behavior says storage-engine changes need migration and budget evidence; none is claimed.
5. Snapshot size/time budget: none given, none enforced.
6. Whether a snapshot with an older (lower) schema_version should be migrated or only refused: refused today.
7. Directory-fsync after rename is not done (same as the host helper); durability across power loss is not claimed.

## MEM-001 / MEM-004 / MEM-005 (aggregates, summary, clear)
Evidence class: source + synthetic tests only (`tests/aggregates.rs`). No PASS claim for native/UAT evidence. No player names, account or Steam ids in any type or fixture; evidence is an opaque `source_id` string.

Design choices (not in the text; reviewable)
- D1. `Aggregate::new` is the only constructor; fields private. Refuses: no evidence, empty/blank source id, duplicate (kind, source_id), any evidence at or before the cutoff (`CutoffState::admits`), corrupt cutoff. The count is the evidence count; there is no free-form value.
- D2. `EvidenceKind` is closed (`JournalEvent`, `HistoryRecord`); there is deliberately no peer or model kind (MEM-001 failure behavior). `Metric` is closed (`SessionsObserved`, `EventsObserved`); `Metric::parse` refuses winrate, death cause, rating, style.
- D3. Summary: `MAX_POINTS = 3`; incomplete session gives empty. Select by count desc, then timestamp asc, metric order, first source id; emit chronologically with that tie-break. Point timestamp = latest evidence timestamp. The cutoff is re-checked at build time.
- D4. Clear: `clear_memory` = `forget` (durable cutoff, snapshot deleted) + clear the caller's aggregate list; it takes no history store. `delete_history` needs `DeleteHistoryConfirmation`, obtainable only via `explicit_user_request()`. The type only separates call paths; it is not a security boundary against in-process misuse.
- D5. `HistoryStore` is a minimal trait (`delete_all`); the real raw-history store is not wired here.

Open questions (not in the text)
8. Which metrics are "supported local aggregates"? Only two placeholders exist; the real list is undecided.
9. What is a summary "point" (content, wording, language)? Here it is a metric plus count plus evidence, no prose. DEC-SESSION is open for MEM-004.
10. Definition of "completed session" and "insufficient evidence" (minimum evidence per point is 1 here). DEC-SESSION.
11. Summary ranking criterion (count desc) is a placeholder; the text gives no ranking.
12. Retention: whether raw history is ever archived or deleted automatically needs an explicit rule (DEC-RETENTION); nothing automatic exists here. Partial-history-delete scope (per match, per range) is not specified; only delete-all.
13. Should the clear-memory interface text explain the history distinction (SECURITY-PRIVACY.md)? `ClearOutcome.history_untouched` carries the fact; the UI wording is out of scope.
14. Evidence timestamp unit follows open question 3.
