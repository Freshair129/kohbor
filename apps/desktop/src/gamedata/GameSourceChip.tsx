import type { GAME_DATA_COPY, Locale } from "../copy";
import type { MergedGameData } from "./gameDataModel.mjs";

type Text = typeof GAME_DATA_COPY[Locale];

/** Where the values come from: the Kohbor game dataset, plus the installed game only when it is newer. No install warning. */
export function GameSourceChip({ text, settled, data }: { text: Text; settled: boolean; data: MergedGameData }) {
  if (!settled) return <span className="gamedata-chip gamedata-source-chip" role="status">{text.loading}</span>;
  if (data.datasetBuild === null) {
    return <span className="gamedata-chip gamedata-source-chip" role="status">
      {data.gameBuild !== null ? text.sourceGame(data.gameBuild) : text.sourceNoDataset}
    </span>;
  }
  const label = data.installedNewer && data.gameBuild !== null
    ? text.sourceDatasetInstalled(data.datasetBuild, data.gameBuild) : text.sourceDataset(data.datasetBuild);
  return <span className="gamedata-chip gamedata-source-chip" role="status" title={data.textAvailable ? undefined : text.textMissing}>
    <span className="gamedata-source-chip__dot" aria-hidden="true" />{label}
  </span>;
}

/** One line when the dataset's text + images bundle is missing from this build. */
export function TextMissingRow({ text, data, settled }: { text: Text; data: MergedGameData; settled: boolean }) {
  if (!settled || data.textAvailable || data.datasetBuild === null) return null;
  return <p className="gamedata-mismatch-row gamedata-mismatch-row--info" role="status">{text.textMissing}</p>;
}

export function BuildMismatchRow({ text, data }: { text: Text; data: MergedGameData }) {
  const mismatch = data.buildMismatch;
  if (!mismatch) return null;
  return <p className="gamedata-mismatch-row" role="status">
    {text.buildMismatch(mismatch.patch ?? "", mismatch.fallbackBuild ?? 0, mismatch.installedBuild)}
  </p>;
}
