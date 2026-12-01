> **Promoted record (2026-12-01).** Copy of `coord:reports/2026-11-20-contract-approvals.md` (sha256 of the original `536a82653d4da7f2e675f236ab86361e9ef4755fe6299194be5f92e386b67d25`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Owner contract approvals (2026-11-20)

Owner, verbatim: "อนุมัติ contract P4 กับ P5 เลย" (approve the P4 and P5 contracts).

| Slice | Contract | Change | Branch / commit |
| --- | --- | --- | --- |
| P4 | `contracts/media-manifest.schema.json` | 1.4.1: optional per-variant `caption` (trimmed, single line, 1-200 Unicode scalar values, no control characters; NFC recommended to authors). Packs 1.3.0 and 1.4.0 stay valid. `media_event_map` 1.1.0 carries the caption. | `feat/p4-variants` 3f61143 |
| P5 | `contracts/audio-outcome.schema.json` | 1.1.0: tier, variant_id, clip_id, selection, game clock (null when unknown), local match id, playback end (finished / cut / failed). | `feat/p5-recap` |

Scope of the approval: these two schema changes as written in those branches. Any later change to them needs a new
owner decision. Not approved here: `contracts/design-tokens.json` (Barber palette), pack description/author/cover
fields, `contracts/requirements.json` registry rows.
