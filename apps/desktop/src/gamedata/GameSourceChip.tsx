import type { GAME_DATA_COPY, Locale } from "../copy";
import type { MergedGameData } from "./gameDataModel.mjs";

type Text = typeof GAME_DATA_COPY[Locale];

export function GameSourceChip({ text, settled, gameAvailable, data }: {
  text: Text; settled: boolean; gameAvailable: boolean; data: MergedGameData;
}) {
  if (!settled) return <span className="gamedata-chip gamedata-source-chip" role="status">{text.loading}</span>;
  if (!gameAvailable) {
    return <span className="gamedata-chip gamedata-source-chip gamedata-chip--warning" role="status">
      <span aria-hidden="true">! </span>{text.noInstall} · {data.fallbackBuild === null ? text.unknown : text.fallbackBounty(data.fallbackBuild)}
    </span>;
  }
  return <span className="gamedata-chip gamedata-source-chip" role="status">
    <span className="gamedata-source-chip__dot" aria-hidden="true" />{text.sourceGame(data.gameBuild)}
  </span>;
}

export function BuildMismatchRow({ text, data }: { text: Text; data: MergedGameData }) {
  const mismatch = data.buildMismatch;
  if (!mismatch) return null;
  return <p className="gamedata-mismatch-row" role="status">
    {text.buildMismatch(mismatch.patch ?? "", mismatch.fallbackBuild ?? 0, mismatch.installedBuild)}
  </p>;
}
