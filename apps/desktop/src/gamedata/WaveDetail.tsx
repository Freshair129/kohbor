import type { ReactNode } from "react";
import type { GAME_DATA_COPY, Locale } from "../copy";
import type { GameDataRules, LaneWaveGold } from "./gameDataModel.mjs";
import { laneConflictRows, type LaneWaveBreakdown } from "./gameDataViewModel.mjs";
import { CreepPortrait, creepKindForType } from "./CreepPortrait";
import { NeedsCheckBlock, NeedsCheckMark } from "./NeedsCheck";
import { clock } from "./TimeControl";

type Text = typeof GAME_DATA_COPY[Locale];

function num(value: number | null, text: Text): string {
  return value === null ? text.unknown : String(Math.round(value * 100) / 100);
}

function range(values: [number | null, number | null] | { min: number | null; max: number | null }, text: Text): string {
  const [min, max] = Array.isArray(values) ? values : [values.min, values.max];
  return min === null || max === null ? text.unknown : min === max ? num(min, text) : `${num(min, text)}–${num(max, text)}`;
}

function conflictValue(value: unknown, text: Text): string {
  if (Array.isArray(value)) return value.map(item => typeof item === "number" ? String(item) : text.unknown).join(" / ");
  return typeof value === "number" ? String(value) : text.unknown;
}

export function WaveSummary({ breakdown, minute, minuteIndex, text, arrival }: {
  breakdown: LaneWaveBreakdown; minute: LaneWaveGold; minuteIndex: number; text: Text; arrival?: ReactNode;
}) {
  const total = breakdown.total;
  const xpCheck = breakdown.rows.some(row => row.needsCheck.length > 0 && row.xpEach !== null);
  return <div className="gamedata-wave-summary">
    <div className="gamedata-wave-totals">
      <div className="gamedata-stat-box">
        <span>{text.waveGoldTotal}</span>
        <b>{range({ min: total.goldMin, max: total.goldMax }, text)}</b>
        <small>{text.meanShort} {num(total.goldMean, text)}{breakdown.bonus && <> · {text.flagBonusShort} {range(breakdown.bonus.gold, text)}</>}</small>
      </div>
      <div className="gamedata-stat-box">
        <span>{text.xpTotal}</span>
        <b>{num(total.xp, text)}</b>
        {xpCheck && <NeedsCheckMark text={text} />}
      </div>
    </div>
    {arrival}
    <div className="gamedata-stat-box gamedata-stat-box--dashed">
      <span>{text.laneGoldPerMinute} · {text.minuteWaves(minuteIndex, minuteIndex * 2 + 1, minuteIndex * 2 + 2)}</span>
      <b>{range({ min: minute.goldMin, max: minute.goldMax }, text)}</b>
    </div>
  </div>;
}

export function WaveBreakdown({ breakdown, rules, selectedType, onSelectType, dataAvailable, text }: {
  breakdown: LaneWaveBreakdown; rules: GameDataRules; selectedType: string; onSelectType: (type: string) => void;
  dataAvailable: boolean; text: Text;
}) {
  const conflicts = breakdown.rows.flatMap(row => laneConflictRows(rules, row.unitType));
  return <div className="gamedata-wave-breakdown">
    <h3>{text.breakdownTitle} <small>· {text.breakdownHint}</small></h3>
    <div className="gamedata-table-scroll">
      <table className="gamedata-breakdown-table">
        <thead><tr>
          <th scope="col">{text.columns.creep}</th><th scope="col">{text.columns.count}</th><th scope="col">{text.columns.goldEach}</th>
          <th scope="col">{text.columns.xpEach}</th><th scope="col">{text.columns.gold}</th><th scope="col">{text.columns.xp}</th>
        </tr></thead>
        <tbody>
          {breakdown.rows.map(row => <tr key={row.type} aria-selected={row.type === selectedType} data-selected={row.type === selectedType ? "true" : undefined}>
            <th scope="row">
              <button type="button" className="gamedata-row-button" aria-pressed={row.type === selectedType} onClick={() => onSelectType(row.type)}>
                <CreepPortrait unitId={row.unitId} kind={creepKindForType(row.type)} dataAvailable={dataAvailable} size="sm" text={text} />
                <span>{text.laneTypes[row.unitType as keyof typeof text.laneTypes] ?? text.laneTypes[row.type]}</span>
              </button>
            </th>
            <td>×{row.count}</td>
            <td>{range(row.goldEach, text)}</td>
            <td>{row.needsCheck.length > 0 && <><NeedsCheckMark text={text} compact /> </>}{num(row.xpEach, text)}</td>
            <td>{range(row.gold, text)}</td>
            <td>{num(row.xp, text)}</td>
          </tr>)}
          {breakdown.bonus && <tr className="gamedata-breakdown-bonus">
            <th scope="row">{text.flagBonusRow} <small>{breakdown.bonus.flat === null || breakdown.bonus.bountyPct === null ? text.unknown : text.flagBonusRule(breakdown.bonus.flat, breakdown.bonus.bountyPct)}</small></th>
            <td>×{breakdown.bonus.count}</td><td /><td /><td>{range(breakdown.bonus.gold, text)}</td><td />
          </tr>}
        </tbody>
        <tfoot><tr>
          <th scope="row">{text.totalRow}</th><td /><td /><td />
          <td>{range({ min: breakdown.total.goldMin, max: breakdown.total.goldMax }, text)}</td><td>{num(breakdown.total.xp, text)}</td>
        </tr></tfoot>
      </table>
    </div>
    {conflicts.map(conflict => <NeedsCheckBlock key={conflict.field} text={text}
      title={text.conflictFields[conflict.field as keyof typeof text.conflictFields] ?? text.needsCheck}
      usedValue={conflictValue(conflict.gameValue, text)} usedSource={conflict.gameSource}
      conflictValue={conflictValue(conflict.conflictingValue, text)} conflictSource={conflict.conflictingSource} />)}
  </div>;
}

export function WaveDetailHeader({ breakdown, text, onPrev, onNext, canPrev }: {
  breakdown: LaneWaveBreakdown; text: Text; onPrev: () => void; onNext: () => void; canPrev: boolean;
}) {
  return <header className="gamedata-wave-detail__header">
    <h2>{text.wave} {breakdown.waveNumber} · {text.spawnAt(clock(breakdown.spawnSeconds ?? 0))}</h2>
    <span className="gamedata-chip">{text.fullLastHits}</span>
    <span className="gamedata-chip">{text.laneUpgrades(breakdown.upgrades ?? 0)}</span>
    <p className="gamedata-wave-detail__note">{text.denied}</p>
    <button type="button" className="gamedata-button" disabled={!canPrev} onClick={onPrev}>{text.prevWave}</button>
    <button type="button" className="gamedata-button" onClick={onNext}>{text.nextWave}</button>
  </header>;
}
