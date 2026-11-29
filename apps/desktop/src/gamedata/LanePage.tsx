import { useMemo, useState } from "react";
import { GAME_DATA_COPY, type Locale } from "../copy";
import { laneWaveAt, type GameDataRules, type LaneWaveGold, type MergedGameData, type MergedUnit } from "./gameDataModel.mjs";
import { laneConflictRows, laneGoldPerMinuteForView, laneUnitAtTime, laneViewRows, laneWaveGoldForView } from "./gameDataViewModel.mjs";
import { CreepCard } from "./CreepCard";

const LANE_TYPES = [
  "melee", "ranged", "siege", "flagbearer",
  "super_melee", "super_ranged", "super_siege", "super_flagbearer",
  "mega_melee", "mega_ranged", "mega_siege", "mega_flagbearer",
] as const;

function clock(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  return `${Math.floor(safe / 60)}:${String(safe % 60).padStart(2, "0")}`;
}

function formatted(value: number | null, locale: Locale): string {
  return value === null ? GAME_DATA_COPY[locale].unknown : value.toLocaleString(locale === "th" ? "th-TH" : "en-US", { maximumFractionDigits: 2 });
}

function conflictValue(value: unknown, locale: Locale): string {
  if (Array.isArray(value)) return value.map(item => typeof item === "number" ? formatted(item, locale) : GAME_DATA_COPY[locale].unknown).join("–");
  return typeof value === "number" ? formatted(value, locale) : GAME_DATA_COPY[locale].unknown;
}

function sideName(side: "radiant" | "dire" | "both", locale: Locale): string {
  const text = GAME_DATA_COPY[locale];
  return side === "radiant" ? text.radiant : side === "dire" ? text.dire : text.bothSides;
}

function rulesForSide(rules: GameDataRules, side: "radiant" | "dire"): GameDataRules {
  const unitIds = Object.fromEntries(Object.entries(rules.lane.unit_ids ?? {}).map(([type, mapping]) => {
    if (mapping && !Array.isArray(mapping) && typeof mapping === "object") {
      const sideId = (mapping as Record<string, unknown>)[side];
      return [type, typeof sideId === "string" ? sideId : mapping];
    }
    return [type, mapping];
  }));
  return { ...rules, lane: { ...rules.lane, unit_ids: unitIds } };
}

function sameTotals(left: LaneWaveGold, right: LaneWaveGold): boolean {
  return left.goldMin === right.goldMin && left.goldMax === right.goldMax && left.goldMean === right.goldMean
    && left.xp === right.xp && left.flagbearerBonusMean === right.flagbearerBonusMean;
}

function rangeFormatted(min: number | null, max: number | null, locale: Locale): string {
  return min === null || max === null ? GAME_DATA_COPY[locale].unknown : `${formatted(min, locale)}–${formatted(max, locale)}`;
}

export function LanePage({ locale, data, rules, gameAvailable, snapshotSettled }: {
  locale: Locale; data: MergedGameData; rules: GameDataRules; gameAvailable: boolean; snapshotSettled: boolean;
}) {
  const text = GAME_DATA_COPY[locale];
  const [timeSeconds, setTimeSeconds] = useState(0);
  const selectedWave = useMemo(() => laneWaveAt(timeSeconds, rules), [timeSeconds, rules]);
  const totals = useMemo(() => {
    const sides = (["radiant", "dire"] as const).map(side => {
      const sideRules = rulesForSide(rules, side);
      return {
        side,
        wave: laneWaveGoldForView(selectedWave, timeSeconds, data.units, sideRules),
        minute: laneGoldPerMinuteForView(Math.floor(timeSeconds / 60), data.units, sideRules),
      };
    });
    return sameTotals(sides[0]!.wave, sides[1]!.wave) && sameTotals(sides[0]!.minute, sides[1]!.minute)
      ? [{ ...sides[0]!, side: "both" as const }]
      : sides;
  }, [data.units, rules, selectedWave, timeSeconds]);
  const selectedWaveConflicts = [
    ...(selectedWave.flagbearer && selectedWave.flagbearer > 0 ? laneConflictRows(rules, "flagbearer") : []),
    ...(timeSeconds >= 3600 && selectedWave.siege && selectedWave.siege > 0 ? laneConflictRows(rules, "mega_siege") : []),
  ];
  const selectedWaveNumber = selectedWave.waveNumber ?? 1;
  const waves = useMemo(() => Array.from({ length: 11 }, (_, offset) => {
    const number = selectedWaveNumber + offset;
    const seconds = (number - 1) * rules.lane.wave_every_s;
    return { number, seconds, composition: laneWaveAt(seconds, rules) };
  }), [rules, selectedWaveNumber]);

  return <div className="gamedata-lane-page">
    <section className="jungle-timebar gamedata-lane-timebar" aria-label={text.time}>
      <div className="jungle-timebar__label"><label htmlFor="gamedata-lane-time">{text.time}</label><output htmlFor="gamedata-lane-time">{clock(timeSeconds)}</output></div>
      <input id="gamedata-lane-time" type="range" min={0} max={60} step={0.5} value={timeSeconds / 60}
        onChange={event => setTimeSeconds(Number(event.currentTarget.value) * 60)} aria-label={`${text.time}: ${clock(timeSeconds)}`} />
      <small>{text.laneGrowth}</small>
    </section>

    <section className="gamedata-wave-summary" aria-label={text.selectedWave}>
      <header><h2>{text.selectedWave} · {text.wave} {selectedWave.waveNumber ?? text.unknown} · {clock(timeSeconds)}</h2><small>{text.fullLastHits}</small></header>
      <div className="gamedata-wave-totals">
        {totals.map(row => <section className="gamedata-wave-side" key={row.side}>
          <h3>{sideName(row.side, locale)}</h3>
          <p><span>{text.goldRange}</span><b>{rangeFormatted(row.wave.goldMin, row.wave.goldMax, locale)}</b></p>
          <p><span>{text.goldMean}</span><b>{formatted(row.wave.goldMean, locale)}</b></p>
          <p><span>{text.xpTotal}</span><b>{formatted(row.wave.xp, locale)}</b></p>
          <p><span>{text.goldPerMinute}</span><b>{rangeFormatted(row.minute.goldMin, row.minute.goldMax, locale)}</b></p>
        </section>)}
      </div>
      {selectedWaveConflicts.map(conflict => <div className="gamedata-needs-check" key={conflict.field}>
        <strong>{text.needsCheck}</strong><span>{text.conflictFields[conflict.field as keyof typeof text.conflictFields] ?? conflict.field}</span>
        <p>{text.source}: {conflict.gameSource} · {conflictValue(conflict.gameValue, locale)}</p>
        <p>{text.conflictWith}: {conflict.conflictingSource} · {conflictValue(conflict.conflictingValue, locale)}</p>
      </div>)}
      <p className="gamedata-wave-note">{text.flagbearerBonus}</p>
      <p className="gamedata-wave-note">{text.denied}</p>
    </section>

    <section className="gamedata-wave-strip" aria-label={text.nextWaves}>
      <h2>{text.nextWaves}</h2>
      <ol>{waves.map(wave => <li key={wave.number} data-selected={wave.number === selectedWave.waveNumber}>
        <strong>{text.wave} {wave.number}</strong><small>{clock(wave.seconds)}</small>
        <span>{wave.composition.melee ?? text.unknown} × {text.laneTypes.melee}</span>
        <span>{wave.composition.ranged ?? text.unknown} × {text.laneTypes.ranged}</span>
        {wave.composition.flagbearer !== 0 && <span>{wave.composition.flagbearer ?? text.unknown} × {text.laneTypes.flagbearer}</span>}
        {wave.composition.siege !== 0 && <span>{wave.composition.siege ?? text.unknown} × {text.laneTypes.siege}</span>}
      </li>)}</ol>
    </section>

    <section className="gamedata-lane-cards" aria-label={text.lane}>
      {LANE_TYPES.map(type => {
        const rows = laneViewRows(type, rules, data.units, gameAvailable);
        const conflicts = laneConflictRows(rules, type);
        return <section className="gamedata-lane-type" key={type}>
          <h2>{text.laneTypes[type]}</h2>
          <div className="gamedata-lane-sides">{rows.map(row => {
            const currentUnit = laneUnitAtTime(type, row.unit, timeSeconds, rules) as MergedUnit | null;
            const rowData: MergedGameData = { ...data, units: { ...data.units, [row.id]: currentUnit ?? data.units[row.id]! } };
            return <CreepCard key={`${type}-${row.side}`} unitId={row.id} locale={locale} data={rowData} rules={rules} gameAvailable={gameAvailable}
              snapshotSettled={snapshotSettled} timeSeconds={timeSeconds} text={text} growth="none" title={text.laneTypes[type]} sideLabel={rows.length > 1 || row.side === "both" ? sideName(row.side, locale) : undefined} />;
          })}</div>
          {conflicts.map(conflict => <div className="gamedata-needs-check" key={conflict.field}>
            <strong>{text.needsCheck}</strong><span>{text.conflictFields[conflict.field as keyof typeof text.conflictFields] ?? conflict.field}</span>
            <p>{text.source}: {conflict.gameSource} · {conflictValue(conflict.gameValue, locale)}</p>
            <p>{text.conflictWith}: {conflict.conflictingSource} · {conflictValue(conflict.conflictingValue, locale)}</p>
          </div>)}
        </section>;
      })}
    </section>
  </div>;
}
