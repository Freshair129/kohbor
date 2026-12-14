# Hero alias generator

This directory builds the per-build hero alias table consumed through the S1 `AliasTable` interface in [`intent.rs`](../../crates/kohbor-voice/src/intent.rs). Alias sources and the one-time owner review are governed by [DEC-VOICE-INTENTS-20261214](../../docs/governance/DECISION-LOG.md#dec-voice-intents-20261214).

## Generate the table

Run from the repository root. The generator needs only files that are in the repository:

```text
python tools/voice-aliases/generate_aliases.py --cooldown-table apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json --hero-name-ts apps/desktop/src/deck/heroName.ts --hand tools/voice-aliases/hand_aliases.json --team tools/voice-aliases/thai_aliases.json --build 7024 --out-json crates/kohbor-voice/data/hero-aliases.b7024.json --review-sheet F:/kohbor-coord/reports/2026-12-15-voice-hero-alias-review.md
```

The generator is offline: it makes no network requests, opens no images and reads no game files. It does not read the game's localization text and has no option for it (owner decision of 2026-12-15, rights option 2: the table must not contain strings copied from Valve's localization). The earlier table and review sheet, built from that text, are superseded.

## Outputs and review

The JSON table is written to `crates/kohbor-voice/data/hero-aliases.b7024.json`. The Markdown review sheet is written outside the repository in the coordination folder (`F:\kohbor-coord\reports\2026-12-15-voice-hero-alias-review.md`). The generator refuses to overwrite existing outputs, and two runs on the same inputs give byte-identical files. Unit tests use synthetic fixtures only.

The document has a root `schema` (`kohbor.voice-hero-aliases/2`), `build`, `generated_from` provenance (the cooldown table, `heroName.ts`, the hand list and the team list, all repository paths), and sorted `entries`. Each entry has a `hero_id`, a `display_name` and an `aliases` array. Each alias has exactly `text`, `source`, and `reviewed`. Text normalization mirrors Rust `normalize`: canonical ordering of the Thai subset, with no tone-before-vowel repair; `reviewed: false` everywhere until the owner reviews the table.

## Spoken display name

`display_name` is the text a spoken reply uses for the hero. It is separate from the aliases because aliases are normalized (lower-case, no spaces, Thai marks reordered) for forgiving matching, and a normalized name such as `stormspirit` is read badly by a text-to-speech voice. The generator chooses it in this order: the first Thai spelling in the team list for that hero, as written (only white space is tidied); else the English display name with its spaces from `heroName.ts` (for example `Death Prophet`); else, for the two ids that are not playable (`base`, `target_dummy`), the id without `npc_dota_hero_` with underscores read as spaces. It is never matched: the Rust loader keeps it apart from the aliases, and changing it changes no match. It is unreviewed, like the aliases, and nobody has checked how a voice reads it. The loader requires one clean `display_name` per entry (not empty, no padding, no control characters).

Alias source meanings, in ranking order (when two sources give the same text, the earlier one keeps it):

- `spoken_en`: the English display name derived from `heroName.ts`.
- `hand`: an alias in `hand_aliases.json` (team-written abbreviations such as `pa`, `wk`, `es`).
- `team`: an alias in `thai_aliases.json` (team-written Thai transliterations and common English nicknames).

The team list is keyed by hero id. Each value is a list of spellings the team believes players say: Thai transliterations and Latin nicknames. The authors wrote it from their own knowledge of how players speak, without consulting or copying the game's text. Where a Thai spelling was uncertain it was left out, so some heroes (see the review sheet) have no Thai alias and are reached by their English display name or a nickname. The owner reviews the list. The generator rejects a team list that names a hero outside the cooldown table.

Collisions stay on every matching hero entry on purpose so S1 can ask back when an alias is ambiguous; the review sheet lists them. Display names read from `heroName.ts` are **UNVERIFIED against the current patch**. The owner reviews rights before the table is committed or merged. DEC-VOICE-INTENTS-20261214 (in `docs/governance/DECISION-LOG.md`) originally said aliases come from the game's Thai localization; the owner's later rights decision replaced that source with the team-written list, and the decision record itself is the lead's to amend. This README and the generator make no licence claim; every alias stays `reviewed: false`.

## Hand list

`hand_aliases.json` has 27 keys and 29 alias-hero pairs, all team-written. Without the localization source it now supplies every one of those pairs itself, including the deliberately ambiguous `es` (Earthshaker, Earth Spirit) and `ss` (Shadow Shaman, Storm Spirit).

## Additional review-sheet checks

The “Near pairs across heroes” section lists different-hero spellings with normalized edit distance 1 or equality after mapping Thai ร/ล, for both spellings at least 4 characters long; the owner decides each pair and the data is unchanged. The Latin-run warning section flags team Thai aliases with a leading or trailing Latin/digit run next to Thai. The “Not a playable hero” section records `npc_dota_hero_base` and `npc_dota_hero_target_dummy`, which keep entries with empty alias lists.

## Tests

Run the synthetic tests from the repository root:

```text
python -m unittest discover -s tools/voice-aliases -p "test_*.py"
```

## Documentation routing record

The read-only Doc Router searched these case-insensitive terms in order: `voice hero aliases`; `alias table`; `VOICE-HERO-ALIASES-S3`; `DEC-VOICE-INTENTS-20261214`; `tools/voice-aliases`. Counts below are matching lines, in that order. The exact task and alias-table implementation did not already have a repository document home; the decision log and machine decision record are the existing authority for the accepted source/review policy.

| Source searched | Matching lines for the five terms |
| --- | --- |
| `docs/INDEX.md` | 0, 0, 0, 0, 0 |
| PRD, SRS, RTM | 0, 0, 0, 0, 0 |
| Decision Log and `contracts/decisions.json` | 0, 0, 0, 2, 0 |
| Repository README, tools, and `crates/kohbor-voice` | 0, 0, 0, 0, 0 |
| Coordination reports | 0, 6, 0, 0, 0 |
| Relevant claims and branch registry | 0, 1, 2, 7, 1 |
