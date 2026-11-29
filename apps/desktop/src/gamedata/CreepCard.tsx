import type { Locale, GAME_DATA_COPY } from "../copy";
import type { GameDataRules, MergedGameData, MergedUnit } from "./gameDataModel.mjs";
import { campIdsForUnit, creepCardRows } from "./gameDataViewModel.mjs";
import { useCreepPortrait } from "./useCreepPortrait";

type Text = typeof GAME_DATA_COPY[Locale];

function number(value: number, locale: Locale): string {
  return value.toLocaleString(locale === "th" ? "th-TH" : "en-US", { maximumFractionDigits: 2 });
}

function displayValue(value: number | [number | null, number | null] | null, locale: Locale, unknown: string): string {
  if (value === null) return unknown;
  if (Array.isArray(value)) return value[0] === null || value[1] === null ? unknown : `${number(value[0], locale)}–${number(value[1], locale)}`;
  return number(value, locale);
}

export function CreepCard({
  unitId, locale, data, rules, gameAvailable, snapshotSettled, timeSeconds, text, compact = false, growth = "neutral", title, sideLabel,
}: {
  unitId: string;
  locale: Locale;
  data: MergedGameData;
  rules: GameDataRules;
  gameAvailable: boolean;
  snapshotSettled: boolean;
  timeSeconds: number;
  text: Text;
  compact?: boolean;
  growth?: "neutral" | "none";
  title?: string;
  sideLabel?: string;
}) {
  const unit: MergedUnit | undefined = data.units[unitId];
  const portrait = useCreepPortrait(unitId, gameAvailable);
  const statRows = creepCardRows(unit ?? null, timeSeconds, rules, gameAvailable, growth);
  const thName = gameAvailable ? unit?.name_th ?? null : null;
  const enName = gameAvailable ? unit?.name_en ?? null : null;
  const camps = campIdsForUnit(unitId, rules);
  const damage = statRows.find(row => row.key === "damage")?.value ?? null;
  const gold = statRows.find(row => row.key === "bounty_gold")?.value ?? null;
  const compactRows = [
    [text.statLabels.hp, statRows.find(row => row.key === "hp")?.value ?? null],
    [text.statLabels.armor, statRows.find(row => row.key === "armor")?.value ?? null],
    [text.statLabels.damage, damage],
    [text.statLabels.bounty_gold, gold],
  ] as const;
  const name = title ?? (locale === "th" ? thName ?? enName ?? text.unknown : enName ?? thName ?? text.unknown);
  const unitBountyFallback = unit?.bounty_source === "fallback";

  return <article className={`gamedata-creep-card${compact ? " gamedata-creep-card--compact" : ""}`} data-unit-id={unitId}>
    <header className="gamedata-creep-card__header">
      <div className="gamedata-creep-portrait" aria-label={portrait ? name : gameAvailable ? text.portraitMissing : snapshotSettled ? text.noInstall : text.loading}>
        {portrait ? <img src={portrait} alt="" /> : <span aria-label={gameAvailable ? text.portraitMissing : snapshotSettled ? text.noInstall : text.loading}>{text.unknown}</span>}
      </div>
      <div className="gamedata-creep-card__names">
        {sideLabel && <small className="gamedata-creep-side">{sideLabel}</small>}
        <h3>{name}</h3>
        {!title && <p><span lang="th">{thName ?? text.unknown}</span><span aria-hidden="true"> · </span><span lang="en">{enName ?? text.unknown}</span></p>}
        {!portrait && <small>{gameAvailable ? text.portraitMissing : snapshotSettled ? text.noInstall : text.loading}</small>}
        {data.buildLabel && !compact && <small>{text.buildLabel(data.buildLabel)}</small>}
      </div>
    </header>

    <dl className="gamedata-stat-grid">
      {(compact ? compactRows : statRows.map(row => [text.statLabels[row.key], row.value] as const)).map(([label, value]) => {
        const row = statRows.find(candidate => text.statLabels[candidate.key] === label);
        const display = displayValue(value, locale, text.unknown);
        return <div key={label} title={display === text.unknown ? text.unknownReason : undefined}>
          <dt>{label}</dt><dd>{display}</dd>
          {!compact && display === text.unknown && <small>{!snapshotSettled ? text.loading : row?.reason === "game_unavailable" ? text.noInstall : text.unknownReason}</small>}
          {!compact && row?.grown && <small>{text.neutralGrowth}</small>}
          {!compact && row?.key === "bounty_gold" && unitBountyFallback && <small>{text.fallbackSource} {rules.fallback_bounty.build}</small>}
        </div>;
      })}
    </dl>
    {!compact && <>
      <section className="gamedata-card-section">
        <h4>{text.abilities}</h4>
        {!gameAvailable ? <p><b>{text.unknown}</b> · {snapshotSettled ? text.noInstall : text.loading}</p>
          : !unit?.abilities?.length ? <p>{text.noAbilities}</p>
            : <ul className="gamedata-ability-list">{unit.abilities.map((ability, index) => <li key={`${ability.id}-${index}`}>
              <strong>{ability.name ?? text.unknown}</strong>
              {ability.description && <p>{ability.description}</p>}
              {ability.notes.length > 0 && <ul>{ability.notes.map((note, noteIndex) => <li key={noteIndex}>{note}</li>)}</ul>}
              {ability.values.length > 0 && <div className="gamedata-ability-values">{ability.values.map((value, valueIndex) => <p key={`${value.key}-${valueIndex}`}>
                <span>{value.label ?? value.key}</span><b>{value.per_level.length ? value.per_level.map(part => number(part, locale)).join(" / ") : text.unknown}</b>
              </p>)}</div>}
            </li>)}</ul>}
      </section>
      {growth === "neutral" && <section className="gamedata-card-section">
        <h4>{text.camps}</h4>
        {camps.length ? <p>{camps.map(id => `${id}`).join(", ")}</p> : <p>{text.noCamps}</p>}
      </section>}
    </>}
  </article>;
}
