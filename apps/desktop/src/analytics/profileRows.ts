import type { ReplayLibraryEntry } from "../replay/replayLibraryClient";
import { replayEntryHero, replayEntryResult, replayEntryTimeMs } from "../replay/replayLibraryModel";
import type { ProfileRow } from "./profileViewsModel.mjs";

/**
 * One library entry as the Profile views read it (UI-041 to UI-044). Time, hero and result come from the same helpers as the Matches list,
 * so a row says the same thing in both places. An own hero the owner chose by hand (`own_hero`) is used when the list has none. Unknown stays null.
 */
export function profileRowFromEntry(entry: ReplayLibraryEntry): ProfileRow {
  return {
    matchId: entry.match_id,
    dateMs: replayEntryTimeMs(entry),
    ownHero: replayEntryHero(entry) ?? (entry.own_hero ? entry.own_hero : null),
    result: replayEntryResult(entry),
    durationS: typeof entry.duration_s === "number" && Number.isFinite(entry.duration_s) ? entry.duration_s : null,
    patch: entry.patch ? entry.patch : null,
    state: entry.status.state,
  };
}

export const profileRows = (entries: readonly ReplayLibraryEntry[] | null | undefined): ProfileRow[] => (entries ?? []).map(profileRowFromEntry);
