> **Promoted record (2026-12-01).** Copy of `coord:design/packs-page-redesign-20261120/DECISIONS.md` (sha256 of the original `7c7e459a132247adad1cc55821f04548f51b3958b9b2d6966595dd5b38c9c963`), kept in the repository because a requirement, decision record or specification depends on its owner words. The copy is not edited; the coordination file is not the authority for the text, and the repository decision record governs where they differ. Absolute `F:\` paths inside the text are historical.

# Owner decisions on the Packs redesign (2026-11-20)

Asked one by one in the lead session; every answer below is the owner's choice (all matched Fable's recommendation
except where noted).

| # | Decision | Owner answer |
| --- | --- | --- |
| D1 | Keep last-match recap on disk | Yes: last 5 matches, local file only, with a clear-history button |
| D2 | Optional caption (voice text) per variant in the pack descriptor | Yes (contract change to media-manifest; display text only, unverified) |
| D3 | Wording for `admitted` | "เล่นแล้ว", with one page-level footnote that it does not prove it was heard |
| D4 | Host/renderer row-set mismatch | Unknown per row ("—"), host owns the row set; never reject the whole page |
| D5 | Tier names | Game's English names as row titles, "ระดับ N" in details |
| D6 | Pack management this round | Pack display name: yes. Cancel a pending activation: yes. Uninstall: not this round |
| D7 | Raw decision table | Developer Logs tab only |
| D8 | Two mute controls | Header mute is the global one; the audio bar mirrors it |
| D9 | Banner preview | Play on the real overlay first, with per-variant visual state; in-page preview later |
| D10 | Audition a non-active pack | Not now (would change MP-04) |
| D11 | Per-event on/off or volume | Not now |
| D12 | Sub-tabs inside Packs | Yes: Event sounds / Installed packs / Last match |
| D13 | Tauri dialog plugin for the file picker | Yes, add the dependency when this is built |
| D14 | Left-rail destinations | As in the mockup: Account to the right-rail avatar, Status and Logs as a bottom group, Replay under Insights (UX-SPEC §2 to be updated) |
| D15 | Social items before the service exists | Hidden in production; only the avatar shows |
| D16 | Rail items | Icon + word label |
| D17 | Old header GSI/phase/capture chips | A thin status line under the content header on every page, linking to Status |

Contract/spec follow-ups these imply: media-manifest caption field (D2), recap persistence and record fields (D1,
host), cabinet/row ownership (D4), UX-SPEC §2 destinations (D14), MP-04 unchanged (D10).
