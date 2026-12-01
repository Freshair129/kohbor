import type { GAME_DATA_COPY, Locale } from "../copy";
import { sourceLabelId } from "./gameDataViewModel.mjs";

type Text = typeof GAME_DATA_COPY[Locale];

export function sourceLabel(raw: unknown, text: Text): string {
  return text.sourceLabels[sourceLabelId(raw)];
}

/** Amber "! ต้องตรวจ" mark placed at the value. `compact` draws only the glyph with a screen-reader label. */
export function NeedsCheckMark({ text, compact = false }: { text: Text; compact?: boolean }) {
  return compact
    ? <span className="gamedata-check-glyph" role="img" aria-label={text.checkMark} title={text.checkMark}>!</span>
    : <span className="gamedata-chip gamedata-chip--check"><span aria-hidden="true">!</span> {text.needsCheck}</span>;
}

/** Both sources of a conflict, always visible together. */
export function NeedsCheckBlock({ text, title, usedValue, usedSource, conflictValue, conflictSource, usedLabel, conflictLabel }: {
  text: Text; title: string; usedValue: string; usedSource: unknown; conflictValue: string; conflictSource: unknown;
  usedLabel?: string; conflictLabel?: string;
}) {
  return <div className="gamedata-needs-check">
    <p><NeedsCheckMark text={text} /> <strong>{title}</strong></p>
    <p><span>{text.checkUsing}</span> <b>{usedValue}</b> · {usedLabel ?? sourceLabel(usedSource, text)}</p>
    <p><span>{text.checkConflict}</span> <b>{conflictValue}</b> · {conflictLabel ?? sourceLabel(conflictSource, text)}</p>
  </div>;
}

