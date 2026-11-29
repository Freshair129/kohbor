import type { GAME_DATA_COPY, JUNGLE_MAP_COPY, Locale } from "../copy";
import type { GameDataRules, JungleCamp, JungleData, MergedGameData } from "./gameDataModel.mjs";
import { campExpectedGold, groupsForCamp } from "./gameDataModel.mjs";
import { campChanceSummary, campCode, campTooltipRows, campUsesFallbackGold, creepDisplayName } from "./gameDataViewModel.mjs";
import { CreepCard } from "./CreepCard";
import { CreepPortrait } from "./CreepPortrait";
import { NeedsCheckBlock, NeedsCheckMark } from "./NeedsCheck";
import { UnknownReason } from "./UnknownReason";
import { clock } from "./TimeControl";

type Text = typeof GAME_DATA_COPY[Locale];
type MapText = typeof JUNGLE_MAP_COPY[Locale];

function range(min: number | null, max: number | null, text: Text): string {
  return min === null || max === null ? text.unknown : `${Math.round(min)}–${Math.round(max)}`;
}

/** The static camp card: header, expected gold with the assumption stated once, groups, and a docked creep card. */
export function CampCard({ camp, jungleData, data, rules, timeSeconds, routeIds, selectedUnitId, onSelectUnit, onBack, onStep, onAdd, onCampSelect,
  gameAvailable, snapshotSettled, locale, text, mapText }: {
  camp: JungleCamp; jungleData: JungleData; data: MergedGameData; rules: GameDataRules; timeSeconds: number; routeIds: number[];
  selectedUnitId: string | null; onSelectUnit: (id: string) => void; onBack: () => void; onStep: (delta: number) => void; onAdd: () => void;
  onCampSelect: (id: number) => void; gameAvailable: boolean; snapshotSettled: boolean; locale: Locale; text: Text; mapText: MapText;
}) {
  const gold = campExpectedGold(camp, jungleData, rules.camps ?? [], timeSeconds);
  const groups = groupsForCamp(camp, jungleData);
  const rows = campTooltipRows(groups, jungleData.units, timeSeconds, gold.chance);
  const chance = campChanceSummary(groups.length);
  const step = routeIds.indexOf(camp.id);
  const side = camp.zone.startsWith("R") ? "radiant" : "dire";
  const fallback = campUsesFallbackGold(groups, data.units) && data.fallbackBuild !== null;
  const firstUnit = rows[0]?.units[0]?.id ?? null;
  const unitId = selectedUnitId && rows.some(row => row.units.some(unit => unit.id === selectedUnitId)) ? selectedUnitId : firstUnit;
  const reasons = mapText.reasons as Record<string, string>;

  return <article className="gamedata-camp-card" aria-label={text.campTitle(campCode(camp), mapText[camp.size])}>
    <header className="gamedata-camp-card__header">
      <button type="button" className="gamedata-button" aria-label={text.allCampsLabel} onClick={onBack}>{text.allCamps}</button>
      <h2>{text.campTitle(campCode(camp), mapText[camp.size])}</h2>
      <span className="gamedata-chip gamedata-zone-chip" data-side={side}>{text.zoneChip(camp.zone, mapText[side])}</span>
      {step >= 0 && <span className="gamedata-chip">{text.routeStepChip(step + 1)}</span>}
      <span className="gamedata-camp-card__actions">
        <button type="button" className="gamedata-button" aria-label={text.prevCamp} onClick={() => onStep(-1)}>‹</button>
        <button type="button" className="gamedata-button" aria-label={text.nextCamp} onClick={() => onStep(1)}>›</button>
        <button type="button" className="gamedata-button gamedata-button--primary" title={text.addToRouteLabel} onClick={onAdd}>{text.addToRoute}</button>
      </span>
    </header>
    <div className="gamedata-camp-gold">
      <div>
        <span>{text.expectedGoldAt(clock(timeSeconds))}</span>
        {gold.reason ? <b>{text.unknown}</b> : <b>≈ {Math.round(gold.mean!)} <small>({range(gold.min, gold.max, text)})</small></b>}
        {fallback && <span className="gamedata-chip">{text.fallbackChip(data.fallbackBuild!)}</span>}
      </div>
      {gold.reason ? <UnknownReason>{reasons[gold.reason] ?? mapText.unknownReason}</UnknownReason>
        : <p className="gamedata-camp-gold__chance"><span className="gamedata-chip gamedata-chip--assumption">? {text.assumption}</span> {text.chanceSentence(chance.groups, Math.round((chance.first ?? 0) * 100))}</p>}
    </div>
    <div className="gamedata-camp-card__body">
      <section className="gamedata-camp-groups" aria-label={text.groupsTitle(rows.length)}>
        <h3>{text.groupsTitle(rows.length)} <small>· {text.groupsHint}</small></h3>
        {rows.map(row => <div className="gamedata-group" key={`${row.name}-${row.index}`}>
          <header><strong>{row.name}</strong>{row.needsCheck && <NeedsCheckMark text={text} />}<b>{row.gold ? range(row.gold.min, row.gold.max, text) : text.unknown} <small>{text.goldUnit}</small></b></header>
          <div className="gamedata-group__creeps">{row.units.map(unit => {
            const name = creepDisplayName(gameAvailable ? data.units[unit.id] : null, unit.id, locale);
            return <button type="button" key={unit.id} className="gamedata-creep-chip" aria-pressed={unitId === unit.id} onClick={() => onSelectUnit(unit.id)}>
              <b>{unit.count}×</b><CreepPortrait unitId={unit.id} kind="neutral" gameAvailable={gameAvailable} size="md" text={text} /><span>{name.text}</span>
            </button>;
          })}</div>
          {row.needsCheck && <NeedsCheckBlock text={text} title={text.groupTotalCheck}
            usedValue={range(row.needsCheck.game_file_total.min, row.needsCheck.game_file_total.max, text)} usedSource={"unit_bounty"}
            conflictValue={range(row.needsCheck.liquipedia_total.min, row.needsCheck.liquipedia_total.max, text)} conflictSource={"groups"} />}
          {row.note && <p className="gamedata-group__note">{text.skeletonExcluded}</p>}
        </div>)}
      </section>
      <div className="gamedata-camp-creep">
        {unitId && <CreepCard unitId={unitId} locale={locale} data={data} rules={rules} gameAvailable={gameAvailable} snapshotSettled={snapshotSettled}
          timeSeconds={timeSeconds} text={text} onCampSelect={onCampSelect} />}
      </div>
    </div>
  </article>;
}
