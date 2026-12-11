# UPDATE-004 open questions (tooling slice feat/update-004-compat, 2026-12-03)

Text sources used: contracts/requirements.json UPDATE-004; docs/operations/RUNBOOK.md "Rollback" (retain last approved artifact identity and migration compatibility; unsupported downgrade -> new higher emergency version); docs/diagrams/source/DGM-018; SDD CMP-UPDATER row. Nothing else defines the rules.

Implemented from that text: tools/release/release_compat.json (record, shipped EMPTY, so every target is refused), check_recovery_target() and `promote_check.py --recovery` in tools/release/promote_check.py, tests in tools/tests/test_release_rollback.py (synthetic).

Assumptions I had to make (not defined by text; owner/PM to confirm or replace):
1. Data version is a non-negative integer, and a release declares `data_version` (newest it writes/reads) and `min_compatible_data_version` (oldest it reads). The text only says "schema version" (RUNBOOK L18, DDD L73) with no number format.
2. A target is refused if the data version in use is above the target's declared `data_version` (older app, newer data). Text says "respect compatibility"; the upper bound is my reading.
3. Any lower version is refused as a downgrade (fail-closed, "do not assume a manifest downgrade will be accepted"). Whether a downgrade is ever supported, and how, is undefined.
4. Same-version repair is allowed if the installer SHA-256 equals the recorded one.
5. "Approved" = present in the record with matching installer SHA-256. Who approves a record entry, and where the approval is stored, is undefined.

Undefined, not implemented:
- Which releases/data versions exist and their real values (record is empty; no data-migration versioning exists in the repo beyond the prose).
- Migration file format, migration step ordering, backup/restore of settings and local snapshots (RUNBOOK L30 says "write procedures"; none exist).
- Who may trigger repair/rollback (user, updater, release workflow) and the in-app flow; update.rs is untouched.
- How the current data version is read from a user machine at check time (CLI takes it as an argument).
- Signature check of the target (record has installer hash only; a .sig hash field was not added).
- Whether the record needs a contracts/ schema (no schema written; none edited under contracts/**).
- Native evidence (AC-UPDATE-004 requires synthetic + native; only synthetic exists).
