# Per-build carry role tags

## Implementation status

The Python generator and Rust parser are implemented and covered by synthetic tests. The committed `hero-carry-tags.b7024.json` holds all 130 build-7024 heroes with 15 `carry: true`, generated from the owner's extracted dataset. On 2026-12-15 the owner confirmed rule A and passed the 15-hero carry list; that review is recorded as data in `owner-review.b7024.json` and applied by the generator, so every entry is `reviewed: true`. The rights review of Valve-derived data is the owner's and is still open.

## Rule and data boundary

A hero is tagged `carry` when its exact `Role` list contains `Carry` and the corresponding `Rolelevels` value is at least `--min-level` (default `3`). Role names are case-sensitive. If a script has no `Role` line, the entry is `carry: false` with source `no_role_field`; all other untagged entries use source `valve_role`. The data stores only the carry boolean and the review flag, never Valve's role levels.

The runtime rule for resolving a spoken `carry` request is owned by [DEC-VOICE-INTENTS-20261214](../../contracts/decisions.json); this tool only generates the static role-tag table.

The generator reads the cooldown table's build and hero IDs, then opens only `<heroes-dir>/<hero_id>.txt` for those IDs. It extracts only the `Role` and `Rolelevels` lines and records each selected script's SHA-256 with its filename. It does not store source directory paths, glob the hero directory or copy other Valve text. The hero scripts are expected to come from the owner's extracted dataset outside the repository.

The JSON document uses schema `kohbor.voice-carry-tags/1`, build `7024`, sorted entries, sorted source-file hashes, the selected `min_level`, and `rule_counts` for level 3, level 2 or higher, and any Carry level. Those three counts do not change when `min_level` changes. Its rule sentence is `carry = the hero's Role list contains Carry at Rolelevels >= N (Valve's own levels, not tuned)`. Provenance stores filenames and byte hashes without source directory paths. Without `--owner-review` every generated entry is `reviewed: false`. The rights review of Valve-derived data stays with the owner either way.

## Owner review input

`owner-review.b7024.json` (schema `kohbor.voice-carry-owner-review/1`) records the owner's tag review: build, `reviewed_on`, rule `A`/`B`/`C` with its `min_level`, and the sorted list `carry_hero_ids`. It holds hero ids only. Pass it with `--owner-review`; the generator validates it and then applies these rules:

- A `carry: true` entry is `reviewed: true` only if its hero id is in the list.
- A `carry: false` entry follows rule A: it is `reviewed: true` only when the whole generated `carry: true` set equals the owner's list exactly. This is a deliberate choice, because the owner reviewed the carry list and judged every other hero by the rule, not one by one.
- If the sets differ in any way (a hero added or dropped, a different `min_level`), the differing entries and every `carry: false` entry stay `reviewed: false`, the header note says the review does not match, and the tool prints a `warning:` line on stderr. It still exits `0`.
- A review for a different build applies to nothing and warns.
- An exact match makes the header note say the tags were reviewed by the owner on that date while keeping the rights review open; without a review the note keeps the word UNREVIEWED.

Because `StaticCarryTags` resolves only `carry && reviewed`, a changed table can never silently widen the set the owner passed.

## Intended command

```text
python tools/voice-role-tags/generate_carry_tags.py \
  --cooldown-table <path> \
  --heroes-dir <path> \
  --build 7024 \
  --min-level 3 \
  --owner-review tools/voice-role-tags/owner-review.b7024.json \
  --out-json <new-path> \
  --review-sheet <new-path>
```

The generator refuses to overwrite either output. It exits `0` on success and `2` on a short error that does not disclose directory paths. `parse_hero_script`, `build_document`, `render_json`, `render_review_sheet`, and `main(argv)` form the Python API pinned by the synthetic tests.

## Review sheet

The Markdown review sheet has these sections:

- `# Carry tag review (build N)`
- `## Rule`
- `## Carry (N)` and `## Not carry (N)`
- `## Borderline: Carry at a lower level than the rule`
- `## Borderline: tagged carry that also has Support in Valve roles`
- `## Position evidence in the repository`
- `## No Role data`

Each section reports `Count: N`. Role names are shown with their Valve level so the owner can review borderline assignments. The only committed position evidence is `apps/desktop/src-tauri/src/hero_stats/position-overrides.json`, which adds position 1 for Alchemist and Wraith King and removes it for seven others; the generator does not invent position data.

## Tests

Run the synthetic tests with:

```text
python -m unittest discover -s tools/voice-role-tags
```

The fixtures contain synthetic KeyValues snippets only. The source-boundary test rejects network, subprocess, and image-processing imports. The Rust tests check the bundled table: all entries reviewed, exactly the owner's 15 carry heroes, and a header that keeps the rights review open. A table with the review flags cleared never resolves a carry and asks back.
