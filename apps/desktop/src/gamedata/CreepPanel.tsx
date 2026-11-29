import { useMemo, useState } from "react";
import { GAME_DATA_COPY, JUNGLE_MAP_COPY, type Locale } from "../copy";
import type { GameDataRules, MergedGameData } from "./gameDataModel.mjs";
import { creepPanelGroups, filterCreepUnits } from "./gameDataViewModel.mjs";
import { CreepCard } from "./CreepCard";

type PanelEntry = { id: string; name_th: string | null; name_en: string | null; group: string; parentId?: string };

export function CreepPanel({
  locale, data, rules, gameAvailable, snapshotSettled, timeSeconds, selectedUnitId, onSelect, open, onClose,
}: {
  locale: Locale;
  data: MergedGameData;
  rules: GameDataRules;
  gameAvailable: boolean;
  snapshotSettled: boolean;
  timeSeconds: number;
  selectedUnitId: string | null;
  onSelect: (id: string) => void;
  open: boolean;
  onClose: () => void;
}) {
  const text = GAME_DATA_COPY[locale];
  const mapText = JUNGLE_MAP_COPY[locale];
  const [query, setQuery] = useState("");
  const groups = useMemo(() => creepPanelGroups(rules) as Array<{ size: string; units: Array<string | { id: string; summons: string[] }>; reason?: string }>, [rules]);
  const allEntries = useMemo(() => groups.flatMap(group => group.units.flatMap(entry => {
    const id = typeof entry === "string" ? entry : entry.id;
    const unit = data.units[id];
    const parent: PanelEntry = { id, name_th: unit?.name_th ?? null, name_en: unit?.name_en ?? null, group: group.size };
    const children = typeof entry === "string" ? [] : entry.summons.map(childId => {
      const child = data.units[childId];
      return { id: childId, name_th: child?.name_th ?? null, name_en: child?.name_en ?? null, group: group.size, parentId: id };
    });
    return [parent, ...children];
  })), [data.units, groups]);
  const matches = useMemo(() => new Set(filterCreepUnits(allEntries, query).map(entry => entry.id)), [allEntries, query]);
  const selected = selectedUnitId && allEntries.some(entry => entry.id === selectedUnitId) ? selectedUnitId : null;

  return <aside className="gamedata-creep-panel" data-open={String(open)} aria-label={text.listTitle}>
    <header className="gamedata-creep-panel__header">
      <div><h2>{text.listTitle}</h2><small>{mapText.title}</small></div>
      <button type="button" className="gamedata-creep-panel__close" aria-label={text.close} onClick={onClose}>×</button>
    </header>
    <label className="gamedata-creep-search">
      <span>{text.search}</span>
      <input type="search" value={query} onChange={event => setQuery(event.currentTarget.value)} placeholder={text.search} />
    </label>
    <div className="gamedata-creep-panel__body">
      <div className="gamedata-creep-list" role="list" aria-label={text.listTitle}>
        {groups.map(group => {
          const visible = group.units.filter(entry => {
            const id = typeof entry === "string" ? entry : entry.id;
            const childMatch = typeof entry !== "string" && entry.summons.some(childId => matches.has(childId));
            return matches.has(id) || childMatch;
          });
          if (query && visible.length === 0 && group.size !== "river") return null;
          const label = group.size === "river" ? text.river : mapText[group.size as "small" | "medium" | "large" | "ancient"];
          return <section className="gamedata-creep-group" key={group.size} aria-label={label}>
            <h3>{label}</h3>
            {group.reason && <p className="gamedata-creep-group__note">{text.riverLocationUnknown}</p>}
            {visible.map(entry => {
              const id = typeof entry === "string" ? entry : entry.id;
              const unit = data.units[id];
              const name = locale === "th" ? unit?.name_th ?? unit?.name_en ?? text.unknown : unit?.name_en ?? unit?.name_th ?? text.unknown;
              const children = typeof entry === "string" ? [] : entry.summons.filter(childId => matches.has(childId) || !query);
              return <div className="gamedata-creep-list-item" key={id}>
                <button type="button" role="listitem" aria-current={selected === id ? "true" : undefined}
                  onClick={() => onSelect(id)}><span>{name}</span><small>{id}</small></button>
                {children.map(childId => {
                  const child = data.units[childId];
                  const childName = locale === "th" ? child?.name_th ?? child?.name_en ?? text.unknown : child?.name_en ?? child?.name_th ?? text.unknown;
                  return <button type="button" className="gamedata-creep-list-item__summon" key={childId}
                    aria-current={selected === childId ? "true" : undefined} onClick={() => onSelect(childId)}>
                    <span aria-hidden="true">↳ </span>{childName}<small>{childId}</small>
                  </button>;
                })}
              </div>;
            })}
          </section>;
        })}
        {query && matches.size === 0 && <p role="status">{text.searchEmpty}</p>}
      </div>
      <div className="gamedata-creep-panel__detail">
        {selected
          ? <CreepCard unitId={selected} locale={locale} data={data} rules={rules} gameAvailable={gameAvailable}
            snapshotSettled={snapshotSettled} timeSeconds={timeSeconds} text={text} />
          : <p className="gamedata-creep-select-prompt">{text.selectCreep}</p>}
      </div>
    </div>
  </aside>;
}
