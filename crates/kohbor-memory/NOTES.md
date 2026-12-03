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
