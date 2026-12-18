# Phase 1 slice: enemy-timer cooldown tables (publish gate, diff, index, procedure)

Status: agent draft, 2026-12-10, worker `gamedata-gate-worker` (claim `ui-overlay__gamedata-publish-gate`), delegated by
claude-lead. Not reviewed by a person. Not a requirement, not a decision. Inputs: DESIGN.md 5.2/5.6/5.7/8/9, the owner's
D1-D5 note (`reports/2026-12-10-owner-decision-game-data-pipeline-d1-d5.md`), the data-source comparison report.

Nothing here publishes, signs or ships anything. Q1 (may Kohbor redistribute numbers compiled from Valve files) is OPEN.

## 1. What is true today (verified in worktree friendly-hopper-09bd3c, base ec55e01d, uncommitted)

- Four bundled tables `apps/desktop/src/assets/game-data/7.42/cooldowns-b{7014,7016,7021,7022}.numbers.json`
  (schema `kohbor.enemy-timer-cooldowns/1`, profile `numbers`) are compiled into the binary with `include_str!` in
  `enemy_timers.rs`. `CooldownTable::resolve(installed)` takes the exact build, else the newest table strictly below it
  (labelled estimate, "≈"); an install older than every table gets nothing.
- The installed game is read for one thing only: `steam.inf` `ClientVersion` via `game_data::installed_game_build()`
  (a `OnceLock`: a Steam update while Kohbor runs is not seen until restart). The app never reads cooldown numbers from
  the install at run time.
- So D1 "dataset primary" is true for these tables. D1 "install as fallback for newer builds" is NOT how it works: the
  fallback for a newer install is the nearest older table, marked estimate. DESIGN 5.7's other rows also differ: no
  readable install -> strip hidden (`BUILD_UNAVAILABLE`), and an install older than every table -> nothing
  (`COOLDOWNS_UNAVAILABLE_FOR_BUILD`), where 5.7 says "dataset, with a note".
- A new table needs a code change (const, `for_build` arm, `KNOWN_TABLE_BUILDS`, test) and an app build to reach users.
  "Minutes" applies to producing a reviewed table, not to delivering it.
- Each table is ~0.95 MB, about 96 % of it the `source` list repeated on every hero row (130 x 130 paths). Without it a
  table is ~40 KB. Relevant to Phase 3 download size; not changed here (enemy_timers.rs and curate.py are not mine).

## 2. Tools added (tools/gamedata, standard library, `python -I -B`, no network)

| Tool | What it does |
|---|---|
| `check_cooldown_tables.py check [DIR|FILE ...]` | Publish gate. ERROR (exit 1): unreadable JSON, schema/profile, build vs file name, hero_id pattern and uniqueness, missing fields, status not known/unknown, unknown without reason or carrying numbers, known value not a number / not finite / negative / zero, ultimate not 3 levels or rising with level. WARNING: value outside its plausibility band (ult 2-300 s, BKB 50-150 s, TP 40-150 s; reasons in the constants), value not whole (the app reads it as unknown), ability id the app would not show, non-draftable row, CRLF bytes, unknown count rising from the previous build. Prints known counts per table. `--fail-on-warning`, `--json`. |
| `check_cooldown_tables.py diff OLD NEW [--out P]` | Diff report (markdown + JSON): added/removed heroes, per-hero ult/BKB/TP old -> new, counts. Stdout by default; `--out P` writes `P.md` and `P.json`. |
| `make_index.py [--tables DIR] [--out FILE]` | Writes `gamedata-index.json` (default `F:\kohbor-coord\datasets\index\`; refuses any path inside the repository). Refuses if any table has a gate ERROR. Deterministic (no clock). `signature: null`, `signing: "pending-D5-separate-key"`. |

Tests: `tools/tests/test_gamedata_publish_gate.py` (16 synthetic tests), run by `python tools/tests/run_tests.py`.

## 3. Index entry and revision rules

Entry: `bundle_id` (`cooldowns-b{build}-r{rev}`), `build`, `patch`, `file` (relative to `assets/game-data`), `sha256`,
`bytes`, `line_endings`, `dataset_rev`, `schema`, `profile`, `hero_count`, `known_counts`, `gate_warnings`,
`min_app_version` (null; status "unknown" until a release records it), `supersedes`.

- `dataset_rev` starts at 1. Same build + same sha256 as the previous index -> same rev. Same build + different sha256
  -> rev + 1 and `supersedes` = previous `bundle_id`. A rev never goes down; a build that vanished is reported, its rev
  is never reused.
- Hash the bytes that ship. `.gitattributes` is `* text=auto eol=lf`; the gate warns on CRLF. The authoritative index
  is generated from a clean checkout of the commit that ships (today's index at `datasets\index` is a review draft built
  from the working tree; all four files are LF and match the run hashes recorded in the 7020/7022 report).

## 4. Client verification algorithm (for later; Phase 2/3; nothing implemented in the app)

Inputs: the index bytes, its detached signature, a bundle's bytes, the app's embedded DATA public key (D5: separate from
the updater key), the app's supported schema range, and the held state {build -> (dataset_rev, sha256)}.

1. **Gate on match state.** If the host is in draft, pregame or a live match (as UPDATE-002), do nothing; retry after.
2. **Index signature.** Verify the minisign signature of the exact index bytes with the DATA key. Failure -> reject the
   index whole, keep everything held, reason `INDEX_SIGNATURE_INVALID`. Never fall back to the updater key.
3. **Index shape.** `schema` known; every entry has the fields in section 3. Failure -> `INDEX_INVALID`.
4. **Pick.** For the installed build: the entry with that build, else (estimate) the newest build below it. Only if
   `entry.schema` is in the supported range (`SCHEMA_UNSUPPORTED`) and `min_app_version` is null-or-satisfied.
5. **Revision rule.** If the held state has this build with rev > entry rev -> reject `REV_LOWER`. Equal rev with a
   different sha256 -> reject `REV_HASH_CONFLICT`. Equal rev and hash -> nothing to do.
6. **Size then hash.** Read at most `entry.bytes` (+0) bytes; `len != bytes` -> `SIZE_MISMATCH`; SHA-256 != `sha256`
   -> `HASH_MISMATCH`. Only then parse.
7. **Parse and re-gate.** The same rules as `check` ERRORs (schema, build == entry.build, types, no zero-as-unknown).
   Failure -> `BUNDLE_INVALID`.
8. **Swap whole.** Write to a temp file, fsync, atomic rename; update held state; the previous good bundle is kept
   until the new one is in use. Any failure keeps the last good bundle (then the bundled baseline). Never mix rows.
9. **Log** outcome codes only (no hashes of user data, no identifiers).

## 5. Procedure: new Valve build -> reviewed table (agent part takes minutes)

Paths: the owner's install is `G:\steam\steamapps\common\dota 2 beta`. Never use `F:\Steam`. Run from the feature
worktree root. No network is used by any step.

| # | Step | Who |
|---|---|---|
| 1 | Make sure **Dota 2 is closed** (`tasklist /FI "IMAGENAME eq dota2.exe"` shows nothing). Never stop it yourself; ask. `extract.py` also refuses while it runs. | agent checks, owner closes |
| 2 | Read the new build: `G:\steam\steamapps\common\dota 2 beta\game\dota\steam.inf` -> `ClientVersion=NNNN`. | agent |
| 3 | Open a claim for the table, `enemy_timers.rs` and the dataset run folder (`python tools/claim.py open ...`). | agent |
| 4 | Extract and publish the table only: `python tools/gamedata/build.py run --game "G:/steam/steamapps/common/dota 2 beta" --publish-cooldowns-only` -> run under `F:\kohbor-coord\datasets\NNNN\<run>` and `apps/desktop/src/assets/game-data/7.42/cooldowns-bNNNN.numbers.json`. | agent |
| 5 | Gate: `python -I -B tools/gamedata/check_cooldown_tables.py check` -> must be 0 errors; every warning new since the last table is explained in the report. | agent |
| 6 | Diff: `python -I -B tools/gamedata/check_cooldown_tables.py diff <prev table> <new table> --out F:/kohbor-coord/reports/<date>-cooldowns-diff-bPREV-bNNNN` | agent |
| 7 | Wire the app: const + `for_build` arm + `KNOWN_TABLE_BUILDS` + test in `enemy_timers.rs`; `cargo test --lib enemy_timers` with `CARGO_TARGET_DIR=F:/cargo-lanes/<lane>`. | agent |
| 8 | Index draft: `python -I -B tools/gamedata/make_index.py` (writes `F:\kohbor-coord\datasets\index\gamedata-index.json`). | agent |
| 9 | Review the diff against the patch notes (DESIGN 5.6). Accept or send back. | owner today; delegable only after D7 and a confirmed charter |
| 10 | Commit, merge, app release containing the table. | owner (AGENTS.md) |
| 11 | Regenerate the index from the clean release checkout; sign it with the DATA key; publish. | owner only; blocked (data key, D3 phase 3, Q1) |

Agent may do 1 (check only), 2-8. Owner only: closing Dota, accepting the diff (until D7 + charter), commit/merge/
release, creating or using any signing key, signing, publishing, anything about rights.

## 6. Open items and blockers

- **Q1 (rights):** nothing in this slice may be published or shipped to users on the strength of D1-D5.
- **Data key (D5):** no key exists; creating it, its storage and its public-key embedding are owner steps. `signature`
  stays null.
- **D6** where an unattended detect-and-draft job runs; **D7** who accepts a diff; **D8** first profile (this slice
  assumes `numbers`); **D9** lane spikes (not this slice); **D10** stats packs.
- Requirement text (DATA-006 label, UI-025, the UPDATE-006 draft, a DATA-007 id collision): see
  `PHASE1-REQUIREMENT-NOTES.md`. Not applied.
- Gate wiring: the new test file runs inside `tools/gate.py`'s existing "Governance tool tests" step (it discovers
  `tools/tests/test_*.py`). The table check itself is NOT in `gate.py`; adding it would change what the owner's gate
  runs. If wanted: one `run_check(name="Cooldown table publish gate", args=[sys.executable, "-I", "-B",
  "tools/gamedata/check_cooldown_tables.py", "check"])` after "Governance tool tests"; errors would fail the gate,
  warnings would not.
- Gate findings to review (all four tables, unchanged since 7014): rows `npc_dota_hero_base` and
  `npc_dota_hero_target_dummy` are not heroes; Techies 0.25 s, Ember Spirit 0.5 s, Leshrac 1 s, Largo 1.5 s and
  Tinker 5.5/5/4.5 s are known values the app reads as unknown (non-whole) or are not meaningful timers (below 2 s).
  Bristleback, Drow, PA, Riki and other passive ultimates are `unknown NOT_IN_SOURCE`, which is honest but the reason
  could say "passive".
- Unverified: no native read compared table numbers to the game, no patch-note cross-check, nothing about signing or
  delivery runs anywhere.
