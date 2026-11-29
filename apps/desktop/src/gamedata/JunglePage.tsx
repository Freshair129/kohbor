import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { JUNGLE_MAP_COPY, GAME_DATA_COPY, type Locale } from "../copy";
import { replayMapUrlForPatch } from "../replay/bundledIcons";
import { chooseMapCalibration, replayPackForPatch } from "../replay/replayPack.mjs";
import { campMapPoint, markerDiameter, squareMapGeometry } from "../analytics/jungleMapModel.mjs";
import {
  campExpectedGold, groupsForCamp, readSavedJungleRoutes, routeTotals,
  upsertSavedJungleRoute, writeSavedJungleRoutes, zoneGoldTotals,
  type CampSize, type JungleCamp, type JungleData, type JungleSavedRoute,
} from "../gamedata/gameDataModel.mjs";
import { campTooltipRows } from "./gameDataViewModel.mjs";
import type { GameDataRules, MergedGameData } from "./gameDataModel.mjs";
import { CreepCard } from "./CreepCard";
import { CreepPanel } from "./CreepPanel";
import { useCreepPortrait } from "./useCreepPortrait";
import "../analytics/jungleMap.css";

function readRoutes(): JungleSavedRoute[] {
  try { return typeof window === "undefined" ? [] : readSavedJungleRoutes(window.localStorage); } catch { return []; }
}

function writeRoutes(routes: JungleSavedRoute[]): boolean {
  try { return typeof window !== "undefined" && writeSavedJungleRoutes(window.localStorage, routes); } catch { return false; }
}

function formatNumber(value: number, locale: Locale): string {
  return value.toLocaleString(locale === "th" ? "th-TH" : "en-US", { maximumFractionDigits: 2 });
}

function formatGold(value: number, locale: Locale): string {
  return Math.round(value).toLocaleString(locale === "th" ? "th-TH" : "en-US");
}

function formatClock(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  return `${Math.floor(safe / 60)}:${String(safe % 60).padStart(2, "0")}`;
}

function sizeLabel(size: CampSize, text: typeof JUNGLE_MAP_COPY[Locale]): string {
  return text[size];
}

function zoneLabel(zone: string, locale: Locale): string {
  const text = JUNGLE_MAP_COPY[locale];
  const side = zone.startsWith("R") ? text.radiant : text.dire;
  return locale === "th" ? `${text.zone} ${side} ${zone.slice(1)} (${zone})` : `${side} jungle ${zone.slice(1)} (${zone})`;
}

function rangeLabel(min: number | null, max: number | null, locale: Locale): string {
  return min === null || max === null ? JUNGLE_MAP_COPY[locale].unknown : `${formatGold(min, locale)}–${formatGold(max, locale)}`;
}

function chanceLabel(value: number | null, locale: Locale): string {
  return value === null ? JUNGLE_MAP_COPY[locale].unknown : `${Math.round(value * 100)}%`;
}

function reasonText(reason: string | null | undefined, locale: Locale): string {
  const text = JUNGLE_MAP_COPY[locale];
  if (!reason) return text.unknownReason;
  return text.reasons[reason as keyof typeof text.reasons] ?? text.unknownReason;
}

function tooltipCreepName(id: string, data: MergedGameData, locale: Locale): string {
  const unit = data.units[id];
  const name = locale === "th" ? unit?.name_th ?? unit?.name_en : unit?.name_en ?? unit?.name_th;
  return name ?? id.replace(/^npc_dota_neutral_/, "").replaceAll("_", " ");
}

function TooltipCreepButton({ id, name, count, locale, gameAvailable, snapshotSettled, text, onPreview, onSelect }: {
  id: string; name: string; count: number; locale: Locale; gameAvailable: boolean; snapshotSettled: boolean; text: typeof GAME_DATA_COPY[Locale];
  onPreview: (id: string | null) => void; onSelect: (id: string) => void;
}) {
  const portrait = useCreepPortrait(id, gameAvailable);
  return <button type="button" className="gamedata-tooltip-creep" aria-label={`${count}× ${name}`}
    onMouseEnter={() => onPreview(id)}
    onFocus={() => onPreview(id)} onBlur={() => onPreview(null)} onClick={() => onSelect(id)}>
    <b>{count}×</b><span className="gamedata-tooltip-creep__portrait">
      {portrait ? <img src={portrait} alt="" /> : <span aria-label={gameAvailable ? text.portraitMissing : snapshotSettled ? text.noInstall : text.loading}>{text.unknown}</span>}
    </span><span className="gamedata-tooltip-creep__id">{name}</span>
  </button>;
}

export function JunglePage({ locale, data, rules, gameAvailable, snapshotSettled }: {
  locale: Locale; data: MergedGameData; rules: GameDataRules; gameAvailable: boolean; snapshotSettled: boolean;
}) {
  const text = JUNGLE_MAP_COPY[locale];
  const gameText = GAME_DATA_COPY[locale];
  const [timeSeconds, setTimeSeconds] = useState(600);
  const [routeIds, setRouteIds] = useState<number[]>([]);
  const [activeCampId, setActiveCampId] = useState<number | null>(null);
  const [selectedUnitId, setSelectedUnitId] = useState<string | null>(null);
  const [hoverUnitId, setHoverUnitId] = useState<string | null>(null);
  const [panelOpen, setPanelOpen] = useState(false);
  const [savedRoutes, setSavedRoutes] = useState(readRoutes);
  const [routeName, setRouteName] = useState("");
  const [routeMessage, setRouteMessage] = useState("");
  const mapPanelRef = useRef<HTMLDivElement>(null);
  const [mapPanelSize, setMapPanelSize] = useState({ width: 0, height: 0 });

  useEffect(() => {
    const panel = mapPanelRef.current;
    if (!panel) return undefined;
    const measure = () => {
      const next = { width: panel.clientWidth, height: panel.clientHeight };
      setMapPanelSize(current => current.width === next.width && current.height === next.height ? current : next);
    };
    measure();
    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver(measure);
      observer.observe(panel);
      return () => observer.disconnect();
    }
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, []);

  const jungleData = useMemo(() => ({ ...rules, game_build: data.buildLabel, units: data.units }) as unknown as JungleData, [data, rules]);
  const pack = useMemo(() => replayPackForPatch(rules.patch), [rules.patch]);
  const calibration = useMemo(() => pack.state === "ready" ? chooseMapCalibration(null, null, pack.pack.map).calibration : null, [pack]);
  const mapUrl = replayMapUrlForPatch(rules.patch);
  const mapGeometry = squareMapGeometry(mapPanelSize.width, mapPanelSize.height);
  const mapImageStyle: CSSProperties = { width: mapGeometry.image.width, height: mapGeometry.image.height };
  const byId = useMemo(() => new Map((rules.camps ?? []).map(camp => [camp.id, camp])), [rules.camps]);
  const camps = rules.camps ?? [];
  const zoneTotals = useMemo(() => zoneGoldTotals(camps, jungleData, timeSeconds), [camps, jungleData, timeSeconds]);
  const route = useMemo(() => routeTotals(routeIds, camps, jungleData, timeSeconds), [routeIds, camps, jungleData, timeSeconds]);
  const activeCamp = activeCampId === null ? null : byId.get(activeCampId) ?? null;
  const activeGold = activeCamp ? campExpectedGold(activeCamp, jungleData, camps, timeSeconds) : null;
  const activeGroups = activeCamp ? groupsForCamp(activeCamp, jungleData) : [];
  const tooltipRows = activeCamp && activeGold ? campTooltipRows(activeGroups, jungleData.units, timeSeconds, activeGold.chance) : [];
  const tooltipPoint = activeCamp ? campMapPoint(activeCamp, calibration) : null;
  const tooltipStyle: CSSProperties = tooltipPoint ? {
    left: tooltipPoint.x > 50 ? "auto" : "2%", right: tooltipPoint.x > 50 ? "2%" : "auto",
    top: tooltipPoint.y > 50 ? "auto" : "2%", bottom: tooltipPoint.y > 50 ? "2%" : "auto",
  } : {};
  const routeResult = routeIds.map((id, index) => {
    const camp = byId.get(id);
    return camp ? { camp, index } : null;
  }).filter((value): value is { camp: JungleCamp; index: number } => value !== null);
  const sortedZones = Object.keys(zoneTotals).sort();

  function appendCamp(campId: number) {
    setRouteIds(current => [...current, campId]);
    setActiveCampId(campId);
  }
  function saveRoute() {
    const result = upsertSavedJungleRoute(savedRoutes, routeName, routeIds);
    if (!result.ok) { setRouteMessage(result.reason === "route_limit" ? text.routeLimit : text.routeNameRequired); return; }
    setSavedRoutes(result.routes);
    setRouteName("");
    setRouteMessage(writeRoutes(result.routes) ? text.routeSaved : text.routeSaveFailed);
  }
  function removeSavedRoute(name: string) {
    const next = savedRoutes.filter(routeRow => routeRow.name !== name);
    setSavedRoutes(next);
    setRouteMessage(writeRoutes(next) ? "" : text.routeSaveFailed);
  }
  function openCreep(id: string) {
    setSelectedUnitId(id);
    setPanelOpen(true);
  }

  return <div className="jungle-tab gamedata-jungle-page" role="tabpanel" aria-label={gameText.jungle}>
    <section className="jungle-timebar" aria-label={gameText.time}>
      <div className="jungle-timebar__label"><label htmlFor="gamedata-jungle-time">{gameText.time}</label><output htmlFor="gamedata-jungle-time">{formatClock(timeSeconds)}</output></div>
      <input id="gamedata-jungle-time" type="range" min={0} max={60} step={0.5} value={timeSeconds / 60}
        onChange={event => setTimeSeconds(Number(event.currentTarget.value) * 60)} aria-label={`${gameText.time}: ${formatClock(timeSeconds)}`} />
      <small>{gameText.neutralGrowth}</small>
    </section>

    <div className="jungle-workspace gamedata-jungle-workspace">
      <section className="jungle-map-column" aria-label={gameText.jungle}>
        <div className="jungle-map-panel" ref={mapPanelRef} onMouseLeave={() => { setActiveCampId(null); setHoverUnitId(null); }}>
          {mapUrl && calibration ? mapGeometry.size > 0 && <div className="jungle-map-canvas" role="group" aria-label={text.title}
            style={{ width: mapGeometry.canvas.width, height: mapGeometry.canvas.height }}>
            <img className="jungle-map-image" style={mapImageStyle} src={mapUrl} alt={text.mapAlt(rules.patch)} draggable={false} />
            <div className="jungle-marker-layer" style={{ width: mapGeometry.markerLayer.width, height: mapGeometry.markerLayer.height }}>
              {camps.map(camp => {
                const point = campMapPoint(camp, calibration);
                if (!point) return null;
                const routeStep = routeIds.indexOf(camp.id);
                const diameter = markerDiameter(camp.size, mapGeometry.size);
                return <button key={camp.id} type="button" className="jungle-map-marker" data-size={camp.size} data-zone={camp.zone}
                  style={{ left: `${point.x}%`, top: `${point.y}%`, "--jungle-marker-size": `${diameter}px`, "--jungle-marker-step-size": `${Math.max(14, Math.round(diameter * 0.62))}px` } as CSSProperties}
                  aria-label={`${text.camp} ${camp.id}, ${sizeLabel(camp.size, text)}, ${zoneLabel(camp.zone, locale)}${routeStep >= 0 ? `, ${routeStep + 1}` : ""}`}
                  aria-describedby={activeCampId === camp.id ? `gamedata-camp-tooltip-${camp.id}` : undefined}
                  onMouseEnter={() => setActiveCampId(camp.id)} onFocus={() => setActiveCampId(camp.id)}
                  onBlur={event => {
                    const next = event.relatedTarget as HTMLElement | null;
                    if (!next?.closest(".jungle-map-marker") && !next?.closest(".jungle-camp-tooltip")) setActiveCampId(null);
                  }}
                  onClick={() => appendCamp(camp.id)}>
                  <span className="jungle-map-marker__id">{camp.id}</span>
                  {routeStep >= 0 && <span className="jungle-map-marker__step">{routeStep + 1}</span>}
                </button>;
              })}
            </div>
            {activeCamp && activeGold && <div id={`gamedata-camp-tooltip-${activeCamp.id}`} className="jungle-camp-tooltip" role="tooltip" style={tooltipStyle}>
              <header><strong>{text.camp} {activeCamp.id} · {sizeLabel(activeCamp.size, text)}</strong><span data-zone={activeCamp.zone}>{zoneLabel(activeCamp.zone, locale)}</span></header>
              <p className="jungle-camp-tooltip__expected">
                {activeGold.reason ? <><b>{gameText.unknown}</b> · {reasonText(activeGold.reason, locale)}</>
                  : <>{formatGold(activeGold.mean!, locale)} <small>({rangeLabel(activeGold.min, activeGold.max, locale)})</small> · {formatClock(timeSeconds)}</>}
              </p>
              {data.units && Object.values(data.units).some(unit => unit.bounty_source === "fallback") && <small className="gamedata-fallback-tooltip">{gameText.fallbackBounty(rules.fallback_bounty.build)}</small>}
              <table><thead><tr><th>{text.possibleGroups}</th><th>{text.chance}</th><th>{text.groupGold}</th></tr></thead>
                <tbody>{tooltipRows.map(row => <tr key={`${row.name}-${row.index}`}>
                  <td><strong>{row.name}</strong><div className="gamedata-tooltip-creeps">{row.units.map(unit => <TooltipCreepButton key={unit.id} id={unit.id} name={tooltipCreepName(unit.id, data, locale)} count={unit.count}
                    locale={locale} gameAvailable={gameAvailable} snapshotSettled={snapshotSettled} text={gameText} onPreview={setHoverUnitId} onSelect={openCreep} />)}</div>
                    {row.needsCheck && <span className="jungle-needs-check">{text.needsCheck}: {text.gameFile} {rangeLabel(row.needsCheck.game_file_total.min, row.needsCheck.game_file_total.max, locale)} · {text.liquipedia} {rangeLabel(row.needsCheck.liquipedia_total.min, row.needsCheck.liquipedia_total.max, locale)}</span>}
                    {row.note && <span className="jungle-group-note">{text.skeletonExcluded}</span>}
                  </td>
                  <td>{chanceLabel(row.chance, locale)}<small>{text.firstSpawn}</small><small>{chanceLabel(row.laterChance, locale)} {text.laterSpawn}</small></td>
                  <td>{row.gold ? rangeLabel(row.gold.min, row.gold.max, locale) : gameText.unknown}</td>
                </tr>)}</tbody>
              </table>
              <small className="jungle-assumption">{text.chanceAssumption}</small>
              <small className="jungle-provenance">{text.dataSource}</small>
              {hoverUnitId && <div className="gamedata-tooltip-preview"><CreepCard unitId={hoverUnitId} locale={locale} data={data} rules={rules}
                gameAvailable={gameAvailable} snapshotSettled={snapshotSettled} timeSeconds={timeSeconds} text={gameText} compact /></div>}
            </div>}
          </div> : <div className="jungle-map-unavailable" role="status">{gameText.unknown} · {text.reasons.camp_positions_unknown}</div>}
        </div>
        <footer className="jungle-map-caption"><span>{text.calibration}</span><span>{text.dataSource}</span><span>{text.riverCamps} · {text.noBestRoute} · {text.noNetwork}</span></footer>
      </section>

      <aside className="jungle-info-scroll gamedata-jungle-info" aria-label={text.infoLabel}>
        <button type="button" className="gamedata-creep-open" aria-label={gameText.openPanel} onClick={() => setPanelOpen(value => !value)}>{gameText.openPanel}</button>
        <section className="jungle-card jungle-zone-card">
          <h2>{text.zoneTotals}</h2>
          <table className="jungle-zone-table"><thead><tr><th>{text.zone}</th><th>{text.minimum}</th><th>{text.mean}</th><th>{text.maximum}</th></tr></thead>
            <tbody>{sortedZones.map(zone => {
              const total = zoneTotals[zone]!;
              return <tr key={zone}><th scope="row"><span className="jungle-zone-swatch" data-zone={zone} />{zoneLabel(zone, locale)}
                {total.reason && <small className="jungle-unknown-reason">{reasonText(total.reason, locale)}</small>}</th>
                <td>{total.min === null ? gameText.unknown : formatGold(total.min, locale)}</td>
                <td>{total.mean === null ? gameText.unknown : formatGold(total.mean, locale)}</td>
                <td>{total.max === null ? gameText.unknown : formatGold(total.max, locale)}</td></tr>;
            })}</tbody>
          </table>
        </section>
        <section className="jungle-card jungle-route-card">
          <h2>{text.routeBuilder}</h2>
          {routeResult.length === 0 ? <p>{text.routeEmpty}</p> : <ol className="jungle-route-list">{routeResult.map(({ camp, index }) => <li key={`${camp.id}-${index}`}>
            <span>{index + 1}. {text.camp} {camp.id} · {zoneLabel(camp.zone, locale)}</span>
            <button type="button" aria-label={`${text.undo} ${index + 1}`} onClick={() => setRouteIds(current => current.filter((_, i) => i !== index))}>×</button>
          </li>)}</ol>}
          <p className="jungle-route-total">{text.routeGold}: <b>{route.expectedGold === null ? gameText.unknown : formatGold(route.expectedGold, locale)}</b>
            <span>{text.straightDistance}: {formatNumber(Math.round(route.distance), locale)} {text.worldUnits}</span>
            <span>{text.walkAtSpeed}: {formatClock(route.walkSeconds)}</span><small>{text.fightDetoursExcluded}</small></p>
          {route.reason && <small>{gameText.unknown} · {reasonText(route.reason, locale)}</small>}
          <div className="jungle-route-actions">
            <button type="button" disabled={!routeIds.length} onClick={() => setRouteIds(current => current.slice(0, -1))}>{text.undo}</button>
            <button type="button" disabled={!routeIds.length} onClick={() => setRouteIds([])}>{text.clear}</button>
          </div>
          <div className="jungle-route-save">
            <label htmlFor="gamedata-route-name">{text.routeName}</label>
            <input id="gamedata-route-name" value={routeName} onChange={event => setRouteName(event.currentTarget.value)} placeholder={text.routeNamePlaceholder} />
            <button type="button" disabled={!routeIds.length} onClick={saveRoute}>{text.saveRoute}</button>
            <small>{text.routeLimit}</small>{routeMessage && <p role="status">{routeMessage}</p>}
          </div>
          {savedRoutes.length > 0 && <div className="jungle-saved-routes"><h3>{text.savedRoutes}</h3><ul>{savedRoutes.map(routeRow => <li key={routeRow.name}>
            <button type="button" className="jungle-saved-route-name" onClick={() => setRouteIds(routeRow.campIds.filter(id => byId.has(id)))}>{routeRow.name}</button>
            <button type="button" aria-label={`${text.deleteRoute}: ${routeRow.name}`} onClick={() => removeSavedRoute(routeRow.name)}>×</button>
          </li>)}</ul></div>}
        </section>
      </aside>

      <CreepPanel locale={locale} data={data} rules={rules} gameAvailable={gameAvailable} timeSeconds={timeSeconds}
        snapshotSettled={snapshotSettled} selectedUnitId={selectedUnitId} onSelect={setSelectedUnitId} open={panelOpen} onClose={() => setPanelOpen(false)} />
    </div>
  </div>;
}
