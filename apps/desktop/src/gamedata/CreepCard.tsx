import type { ReactNode } from "react";
import type { Locale, GAME_DATA_COPY } from "../copy";
import { neutralTierAt, type GameDataRules, type MergedGameData, type MergedUnit } from "./gameDataModel.mjs";
import { campCode, campIdsForUnit, creepCardRows, creepDisplayName, type CreepCardRow } from "./gameDataViewModel.mjs";
import { CreepPortrait, type CreepKind } from "./CreepPortrait";
import { UnknownReason } from "./UnknownReason";
import { NeedsCheckBlock, NeedsCheckMark } from "./NeedsCheck";
import { clock } from "./TimeControl";

type Text = typeof GAME_DATA_COPY[Locale];

const TIMED_KEYS: Record<"neutral" | "lane", CreepCardRow["key"][]> = {
  neutral: ["bounty_gold", "bounty_xp", "hp", "armor", "damage", "attack_speed_bonus"],
  lane: ["bounty_gold", "bounty_xp"],
};

function number(value: number, locale: Locale): string {
  return value.toLocaleString(locale === "th" ? "th-TH" : "en-US", { maximumFractionDigits: 2 });
}

function displayValue(value: CreepCardRow["value"], locale: Locale, unknown: string): string {
  if (value === null) return unknown;
  if (Array.isArray(value)) return value[0] === null || value[1] === null ? unknown : `${number(value[0], locale)}–${number(value[1], locale)}`;
  return number(value, locale);
}

/**
 * One creep: stats in two labelled groups ("changes with time" and the required "ค่าเริ่มต้น"),
 * one reason line for the card instead of one per stat, abilities collapsed.
 */
export function CreepCard({
  unitId, locale, data, rules, dataAvailable, snapshotSettled, timeSeconds, text, growth = "neutral", title, subtitle, kind = "neutral",
  headerExtra, onCampSelect,
}: {
  unitId: string;
  locale: Locale;
  data: MergedGameData;
  rules: GameDataRules;
  dataAvailable: boolean;
  snapshotSettled: boolean;
  timeSeconds: number;
  text: Text;
  growth?: "neutral" | "lane";
  title?: string;
  subtitle?: string;
  kind?: CreepKind;
  headerExtra?: ReactNode;
  onCampSelect?: (campId: number) => void;
}) {
  const unit: MergedUnit | undefined = data.units[unitId];
  const statRows = creepCardRows(unit ?? null, timeSeconds, rules, dataAvailable, growth === "neutral" ? "neutral" : "none");
  const display = creepDisplayName(unit, unitId, locale);
  const name = title ?? display.text;
  const caption = subtitle ?? (display.source === "unit_id" ? text.nameFromId : text.nameFromGame);
  const timed = statRows.filter(row => TIMED_KEYS[growth].includes(row.key));
  const base = statRows.filter(row => !TIMED_KEYS[growth].includes(row.key));
  const fallbackGold = unit?.bounty_source === "fallback" && data.fallbackBuild !== null;
  const camps = growth === "neutral" ? campIdsForUnit(unitId, rules) : [];
  const tier = neutralTierAt(timeSeconds, rules);
  const reasons = text.datasetReasons as Record<string, string>;
  const missingRow = statRows.find(row => row.value === null || (Array.isArray(row.value) && row.value.includes(null)));
  const reason = !snapshotSettled ? text.loading
    : !unit ? text.unknownReason
      : missingRow ? reasons[missingRow.reason ?? ""] ?? text.unknownReason : null;
  const abilities = unit?.abilities_by_locale?.[locale] ?? unit?.abilities ?? [];
  const checks = statRows.filter(row => row.check);
  const sources = text.datasetSources as Record<string, string>;

  const statList = (rows: CreepCardRow[]) => <dl className="gamedata-stat-grid">
    {rows.map(row => {
      const shown = displayValue(row.value, locale, text.unknown);
      return <div key={row.key} data-unknown={shown === text.unknown ? "true" : undefined}>
        <dt>{text.statLabels[row.key]}</dt>
        <dd>{row.status === "derived" && shown !== text.unknown ? "≈ " : ""}{shown}{row.check && <> <NeedsCheckMark text={text} compact /></>}{row.key === "bounty_gold" && fallbackGold && <small className="gamedata-chip gamedata-chip--fallback">{text.fallbackChip(data.fallbackBuild!)}</small>}</dd>
      </div>;
    })}
  </dl>;

  return <article className="gamedata-creep-card" data-unit-id={unitId} aria-label={name}>
    <header className="gamedata-creep-card__header">
      <CreepPortrait unitId={unitId} kind={kind} dataAvailable={dataAvailable} size="lg" text={text} />
      <div className="gamedata-creep-card__names">
        <h3>{name}</h3>
        <p>{caption}</p>
      </div>
      {headerExtra}
    </header>
    {reason && <UnknownReason>{reason}</UnknownReason>}
    {checks.map(row => row.check!.alt.length
      ? <NeedsCheckBlock key={row.key} text={text} title={text.statLabels[row.key]} usedValue={displayValue(row.value, locale, text.unknown)}
        usedSource={null} usedLabel={sources[row.check!.source ?? "unknown"] ?? sources.unknown!}
        conflictValue={row.check!.alt.map(alt => typeof alt.value === "number" ? number(alt.value, locale) : text.unknown).join(" / ")}
        conflictSource={null} conflictLabel={row.check!.alt.map(alt => alt.note ?? sources[alt.source ?? "unknown"] ?? sources.unknown!).join(" · ")} />
      : <p key={row.key} className="gamedata-check-line"><NeedsCheckMark text={text} compact /> {text.statLabels[row.key]}: {reasons[row.check!.reason ?? ""] ?? text.needsCheck}</p>)}
    <section className="gamedata-card-section">
      <h4>{growth === "neutral" ? text.timedGroupNeutral(clock(timeSeconds), tier.upgrades ?? 0) : text.timedGroup(clock(timeSeconds))}</h4>
      {statList(timed)}
    </section>
    <section className="gamedata-card-section">
      <h4>{text.baseGroup}{growth === "lane" && <small> · {text.baseGroupLaneNote}</small>}</h4>
      {statList(base)}
    </section>
    <details className="gamedata-card-section gamedata-abilities">
      <summary>{text.abilitiesCount(abilities.length)}</summary>
      {!unit ? <p>{text.unknown} · {snapshotSettled ? text.unknownReason : text.loading}</p>
        : !abilities.length ? <p>{text.noAbilities}</p>
          : <ul className="gamedata-ability-list">{abilities.map((ability, index) => <li key={`${ability.id}-${index}`}>
            <strong>{ability.name ?? creepDisplayName(null, ability.id, locale).text}</strong>
            {ability.description && <p>{ability.description}</p>}
            {ability.notes.length > 0 && <ul>{ability.notes.map((note, noteIndex) => <li key={noteIndex}>{note}</li>)}</ul>}
            {ability.values.length > 0 && <div className="gamedata-ability-values">{ability.values.map((value, valueIndex) => <p key={`${value.key}-${valueIndex}`}>
              <span>{value.label ?? value.key}</span><b>{value.per_level.length ? value.per_level.map(part => number(part, locale)).join(" / ") : text.unknown}</b>
            </p>)}</div>}
          </li>)}</ul>}
    </details>
    {growth === "neutral" && <section className="gamedata-card-section">
      <h4>{text.camps}</h4>
      {camps.length ? <div className="gamedata-camp-chips">{camps.map(id => {
        const camp = rules.camps?.find(candidate => candidate.id === id);
        const label = camp ? campCode(camp) : String(id);
        return onCampSelect
          ? <button type="button" key={id} className="gamedata-chip" onClick={() => onCampSelect(id)}>{label}</button>
          : <span key={id} className="gamedata-chip">{label}</span>;
      })}</div> : <p>{text.noCamps}</p>}
    </section>}
  </article>;
}
