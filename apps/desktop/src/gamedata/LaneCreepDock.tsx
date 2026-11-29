import type { GAME_DATA_COPY, Locale } from "../copy";
import type { GameDataRules, MergedGameData, MergedUnit } from "./gameDataModel.mjs";
import { laneUnitAtTime, laneViewRows } from "./gameDataViewModel.mjs";
import { CreepCard } from "./CreepCard";
import { creepKindForType } from "./CreepPortrait";

type Text = typeof GAME_DATA_COPY[Locale];
export type LaneBaseType = "melee" | "ranged" | "flagbearer" | "siege";
export type LaneTier = "normal" | "super" | "mega";
const TIERS: LaneTier[] = ["normal", "super", "mega"];

export function laneTypeFor(base: LaneBaseType, tier: LaneTier): keyof Text["laneTypes"] {
  return tier === "normal" ? base : `${tier}_${base}`;
}

/** The single docked lane creep card, with a normal / Super / Mega switch. */
export function LaneCreepDock({ base, tier, onTier, side, locale, data, rules, dataAvailable, snapshotSettled, timeSeconds, text }: {
  base: LaneBaseType; tier: LaneTier; onTier: (tier: LaneTier) => void; side: "radiant" | "dire";
  locale: Locale; data: MergedGameData; rules: GameDataRules; dataAvailable: boolean; snapshotSettled: boolean; timeSeconds: number; text: Text;
}) {
  const type = laneTypeFor(base, tier);
  const rows = laneViewRows(type, rules, data.units, dataAvailable);
  const row = rows.find(candidate => candidate.side === "both") ?? rows.find(candidate => candidate.side === side) ?? rows[0];
  const grown = row ? laneUnitAtTime(type, row.unit, timeSeconds, rules) as MergedUnit | null : null;
  const cardData: MergedGameData = row && grown ? { ...data, units: { ...data.units, [row.id]: grown } } : data;
  const subtitle = row?.side === "both" ? text.sideEqual : side === "radiant" ? text.radiant : text.dire;

  return <section className="gamedata-creep-dock" aria-label={text.creepCardTitle}>
    <header className="gamedata-creep-dock__header">
      <h3>{text.creepCardTitle}</h3>
      <div className="gamedata-segmented" role="radiogroup" aria-label={text.tierLabel}>
        {TIERS.map(id => <button key={id} type="button" role="radio" aria-checked={tier === id} onClick={() => onTier(id)}>{text.tiers[id]}</button>)}
      </div>
    </header>
    <div className="gamedata-creep-dock__body">
      {row
        ? <CreepCard unitId={row.id} locale={locale} data={cardData} rules={rules} dataAvailable={dataAvailable} snapshotSettled={snapshotSettled}
          timeSeconds={timeSeconds} text={text} growth="lane" title={text.laneTypes[type]} subtitle={subtitle} kind={creepKindForType(base)} />
        : <p className="gamedata-unknown-reason">{text.unknown} · {text.unknownReason}</p>}
    </div>
  </section>;
}
