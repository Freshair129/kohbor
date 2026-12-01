import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { GAME_DATA_COPY, type Locale } from "../copy";
import { laneMoveSpeedFromUnits, laneWaveArrivalSeconds, laneWaveAt, type GameDataRules, type LaneArrival, type LaneMoveSpeedSource, type MergedGameData } from "./gameDataModel.mjs";
import { laneGoldPerMinuteForView, laneRulesForSide, laneWaveBreakdown, laneWaveCards } from "./gameDataViewModel.mjs";
import { WaveStrip } from "./WaveStrip";
import { WaveBreakdown, WaveDetailHeader, WaveSummary } from "./WaveDetail";
import { LaneCreepDock, type LaneBaseType, type LaneTier } from "./LaneCreepDock";
import { ArrivalCardRow, ArrivalTable, LANES, type LaneId } from "./RiverArrival";

const WAVE_COUNT = 11;
type Side = "radiant" | "dire";

function laneId(mapping: unknown): string | null {
  if (typeof mapping === "string") return mapping;
  if (Array.isArray(mapping)) return typeof mapping[0] === "string" ? mapping[0] : null;
  return null;
}

/**
 * The move-speed source for river arrival: the melee creeps' move speed from the merged units, i.e. the
 * Kohbor game dataset, or the installed game when it is newer and supplied the value.
 */
function laneSpeedSource(data: MergedGameData, rules: GameDataRules): LaneMoveSpeedSource {
  const meleeIds = rules.lane.unit_ids?.melee;
  const radiantId = meleeIds && typeof meleeIds === "object" && !Array.isArray(meleeIds) ? meleeIds.radiant : undefined;
  const fromInstalled = typeof radiantId === "string" && data.units[radiantId]?.field_status?.move_speed?.source === "installed_game";
  return fromInstalled
    ? laneMoveSpeedFromUnits(data.units, rules, { source: "installed_game", build: data.gameBuild })
    : laneMoveSpeedFromUnits(data.units, rules, { source: "dataset", build: data.datasetBuild });
}

function arrivalsFor(waveNumber: number, speedSource: LaneMoveSpeedSource | null, rules: GameDataRules): Record<LaneId, Record<Side, LaneArrival>> {
  return Object.fromEntries(LANES.map(lane => [lane, {
    radiant: laneWaveArrivalSeconds({ waveNumber, lane, side: "radiant" }, speedSource, rules),
    dire: laneWaveArrivalSeconds({ waveNumber, lane, side: "dire" }, speedSource, rules),
  }])) as Record<LaneId, Record<Side, LaneArrival>>;
}

export function LanePage({ locale, data, rules, dataAvailable, snapshotSettled, timeSeconds, onTimeChange }: {
  locale: Locale; data: MergedGameData; rules: GameDataRules; dataAvailable: boolean; snapshotSettled: boolean;
  timeSeconds: number; onTimeChange: (seconds: number) => void;
}) {
  const text = GAME_DATA_COPY[locale];
  const every = rules.lane.wave_every_s;
  const timeWave = laneWaveAt(timeSeconds, rules).waveNumber ?? 1;
  const lastWindowStart = Math.floor(3600 / every) + 1;
  const [selected, setSelected] = useState(timeWave);
  const [side, setSide] = useState<Side>("radiant");
  const [lane, setLane] = useState<LaneId>("mid");
  const [base, setBase] = useState<LaneBaseType>("melee");
  const [tier, setTier] = useState<LaneTier>("normal");
  const keepSelection = useRef(false);

  // The time control sets the first card; moving it selects that first card again.
  useEffect(() => {
    if (keepSelection.current) { keepSelection.current = false; return; }
    setSelected(timeWave);
  }, [timeWave]);

  const sideRules = useMemo(() => laneRulesForSide(rules, side), [rules, side]);
  const speedSource = useMemo(() => laneSpeedSource(data, rules), [data, rules]);
  const cards = useMemo(() => laneWaveCards(timeWave, WAVE_COUNT, data.units, sideRules, {
    arrival: (waveNumber: number) => laneWaveArrivalSeconds({ waveNumber, lane, side }, speedSource, rules),
  }), [timeWave, data.units, sideRules, lane, side, speedSource, rules]);
  const selectedWave = Math.min(Math.max(selected, timeWave), timeWave + WAVE_COUNT - 1);
  const breakdown = useMemo(() => laneWaveBreakdown(selectedWave, data.units, sideRules), [selectedWave, data.units, sideRules]);
  const arrivals = useMemo(() => arrivalsFor(selectedWave, speedSource, rules), [selectedWave, speedSource, rules]);
  const minuteIndex = Math.floor((breakdown.spawnSeconds ?? 0) / 60);
  const minute = useMemo(() => laneGoldPerMinuteForView(minuteIndex, data.units, sideRules), [minuteIndex, data.units, sideRules]);
  const baseInWave = breakdown.rows.some(row => row.type === base) ? base : breakdown.rows[0]?.type ?? "melee";
  const effectiveTier: LaneTier = tier === "normal" && baseInWave === "siege" && breakdown.rows.some(row => row.unitType === "mega_siege") ? "mega" : tier;
  const unitIds = {
    melee: laneId(sideRules.lane.unit_ids?.melee),
    ranged: laneId(sideRules.lane.unit_ids?.ranged),
    flagbearer: laneId(sideRules.lane.unit_ids?.flagbearer),
    siege: laneId(sideRules.lane.unit_ids?.siege),
  };

  function shift(delta: number) {
    const start = timeWave + delta;
    if (start < 1 || start > lastWindowStart) return;
    keepSelection.current = true;
    setSelected(delta > 0 ? start + WAVE_COUNT - 1 : start);
    onTimeChange((start - 1) * every);
  }
  function select(wave: number) {
    if (wave < timeWave) { shift(-1); return; }
    if (wave > timeWave + WAVE_COUNT - 1) { shift(1); return; }
    setSelected(wave);
  }

  return <div className="gamedata-lane-page">
    <header className="gamedata-strip-header">
      <h2>{text.nextWaves}</h2>
      <span className="gamedata-chip">{text.fullLastHits}</span>
      <div className="gamedata-strip-header__end">
        <span>{text.arrivalOf}</span>
        <div className="gamedata-segmented" role="radiogroup" aria-label={text.laneLabel}>
          {LANES.map(id => <button key={id} type="button" role="radio" aria-checked={lane === id} onClick={() => setLane(id)}>{text.lanes[id]}</button>)}
        </div>
        <div className="gamedata-segmented" role="radiogroup" aria-label={text.sideLabel}>
          {(["radiant", "dire"] as const).map(id => <button key={id} type="button" role="radio" aria-checked={side === id} onClick={() => setSide(id)}>{text[id]}</button>)}
        </div>
      </div>
    </header>
    <WaveStrip cards={cards} selected={selectedWave} onSelect={select} onShift={shift} unitIds={unitIds} dataAvailable={dataAvailable} text={text}
      renderArrival={card => <ArrivalCardRow arrival={card.arrival} text={text} />} />
    <section className="gamedata-wave-detail" id="gamedata-wave-detail" role="tabpanel" aria-labelledby={`gamedata-wave-${selectedWave}`}
      style={{ "--gamedata-caret": `${((selectedWave - timeWave) + 0.5) / WAVE_COUNT * 100}%` } as CSSProperties}>
      <WaveDetailHeader breakdown={breakdown} text={text} canPrev={selectedWave > 1} onPrev={() => select(selectedWave - 1)} onNext={() => select(selectedWave + 1)} />
      <div className="gamedata-wave-detail__columns">
        <WaveSummary breakdown={breakdown} minute={minute} minuteIndex={minuteIndex} text={text}
          arrival={<ArrivalTable arrivals={arrivals} lane={lane} spawnSeconds={breakdown.spawnSeconds} text={text} />} />
        <WaveBreakdown breakdown={breakdown} rules={sideRules} selectedType={baseInWave} onSelectType={type => setBase(type as LaneBaseType)} dataAvailable={dataAvailable} text={text} />
        <LaneCreepDock base={baseInWave} tier={effectiveTier} onTier={setTier} side={side} locale={locale} data={data} rules={rules}
          dataAvailable={dataAvailable} snapshotSettled={snapshotSettled} timeSeconds={breakdown.spawnSeconds ?? 0} text={text} />
      </div>
    </section>
  </div>;
}
