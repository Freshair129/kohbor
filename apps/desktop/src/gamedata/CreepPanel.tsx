import { useMemo, useState } from "react";
import { GAME_DATA_COPY, JUNGLE_MAP_COPY, type Locale } from "../copy";
import type { GameDataRules, MergedGameData } from "./gameDataModel.mjs";
import { creepDisplayName, creepPanelGroups, filterCreepUnits } from "./gameDataViewModel.mjs";
import { CreepCard } from "./CreepCard";
import { CreepPortrait } from "./CreepPortrait";

type PanelEntry = { id: string; name_th: string | null; name_en: string | null; group: string; parentId?: string };

/** The "all neutral creeps" tab: search, a list with portraits and names (no raw ids), and a creep card. Never empty. */
export function CreepPanel({ locale, data, rules, gameAvailable, snapshotSettled, timeSeconds, selectedUnitId, onSelect, onCampSelect }: {
  locale: Locale;
  data: MergedGameData;
  rules: GameDataRules;
  gameAvailable: boolean;
  snapshotSettled: boolean;
  timeSeconds: number;
  selectedUnitId: string | null;
  onSelect: (id: string) => void;
  onCampSelect: (campId: number) => void;
}) {
  const text = GAME_DATA_COPY[locale];
  const mapText = JUNGLE_MAP_COPY[locale];
  const [query, setQuery] = useState("");
  const groups = useMemo(() => creepPanelGroups(rules) as Array<{ size: string; units: Array<string | { id: string; summons: string[] }>; reason?: string }>, [rules]);
  const nameOf = (id: string) => creepDisplayName(gameAvailable ? data.units[id] : null, id, locale);
  const allEntries = useMemo(() => groups.flatMap(group => group.units.flatMap(entry => {
    const id = typeof entry === "string" ? entry : entry.id;
    const unit = data.units[id];
    const parent: PanelEntry = { id, name_th: unit?.name_th ?? null, name_en: unit?.name_en ?? creepDisplayName(null, id, "en").text, group: group.size };
    const children = typeof entry === "string" ? [] : entry.summons.map(childId => {
      const child = data.units[childId];
      return { id: childId, name_th: child?.name_th ?? null, name_en: child?.name_en ?? creepDisplayName(null, childId, "en").text, group: group.size, parentId: id };
    });
    return [parent, ...children];
  })), [data.units, groups]);
  const matches = useMemo(() => new Set(filterCreepUnits(allEntries, query).map(entry => entry.id)), [allEntries, query]);
  const selected = selectedUnitId && allEntries.some(entry => entry.id === selectedUnitId) ? selectedUnitId : allEntries[0]?.id ?? null;

  const row = (id: string, summon = false) => {
    const name = nameOf(id);
    return <li key={id}>
      <button type="button" className={`gamedata-creep-row${summon ? " gamedata-creep-row--summon" : ""}`} aria-pressed={selected === id} onClick={() => onSelect(id)}>
        {summon && <span aria-hidden="true">↳</span>}
        <CreepPortrait unitId={id} kind="neutral" gameAvailable={gameAvailable} size="md" text={text} />
        <span>{name.text}{name.source === "unit_id" && <small>{text.nameFromId}</small>}</span>
      </button>
    </li>;
  };

  return <div className="gamedata-creep-browser">
    <div className="gamedata-creep-browser__list">
      <label className="gamedata-creep-search">
        <span>{text.creepSearch}</span>
        <input type="search" value={query} onChange={event => setQuery(event.currentTarget.value)} placeholder={text.search} />
      </label>
      <div className="gamedata-creep-list">
        {groups.map(group => {
          const visible = group.units.filter(entry => {
            const id = typeof entry === "string" ? entry : entry.id;
            return matches.has(id) || (typeof entry !== "string" && entry.summons.some(childId => matches.has(childId)));
          });
          if (query && visible.length === 0 && group.size !== "river") return null;
          const label = group.size === "river" ? text.river : mapText[group.size as "small" | "medium" | "large" | "ancient"];
          return <section className="gamedata-creep-group" key={group.size} aria-label={label}>
            <h3>{label}</h3>
            {group.reason && <p className="gamedata-creep-group__note">{text.riverListNote}</p>}
            <ul>{visible.flatMap(entry => {
              const id = typeof entry === "string" ? entry : entry.id;
              const children = typeof entry === "string" ? [] : entry.summons.filter(childId => matches.has(childId) || !query);
              return [row(id), ...children.map(childId => row(childId, true))];
            })}</ul>
          </section>;
        })}
        {query && matches.size === 0 && <p role="status">{text.searchEmpty}</p>}
      </div>
    </div>
    <div className="gamedata-creep-browser__detail">
      {selected && <CreepCard unitId={selected} locale={locale} data={data} rules={rules} gameAvailable={gameAvailable}
        snapshotSettled={snapshotSettled} timeSeconds={timeSeconds} text={text} onCampSelect={onCampSelect} />}
    </div>
  </div>;
}
