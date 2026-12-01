import { useState } from "react";
import type { GAME_DATA_COPY, JUNGLE_MAP_COPY, Locale } from "../copy";
import {
  readSavedJungleRoutes, routeTotals, SAVED_JUNGLE_ROUTE_LIMIT, upsertSavedJungleRoute, writeSavedJungleRoutes,
  type JungleCamp, type JungleData, type JungleSavedRoute,
} from "./gameDataModel.mjs";
import { campCode } from "./gameDataViewModel.mjs";
import { clock } from "./TimeControl";

function readRoutes(): JungleSavedRoute[] {
  try { return typeof window === "undefined" ? [] : readSavedJungleRoutes(window.localStorage); } catch { return []; }
}

function writeRoutes(routes: JungleSavedRoute[]): boolean {
  try { return typeof window !== "undefined" && writeSavedJungleRoutes(window.localStorage, routes); } catch { return false; }
}

export function RoutePanel({ routeIds, setRouteIds, camps, jungleData, timeSeconds, onSelect, text, mapText }: {
  routeIds: number[]; setRouteIds: (update: (current: number[]) => number[]) => void; camps: JungleCamp[]; jungleData: JungleData;
  timeSeconds: number; onSelect: (id: number) => void; text: typeof GAME_DATA_COPY[Locale]; mapText: typeof JUNGLE_MAP_COPY[Locale];
}) {
  const [savedRoutes, setSavedRoutes] = useState(readRoutes);
  const [routeName, setRouteName] = useState("");
  const [routeMessage, setRouteMessage] = useState("");
  const byId = new Map(camps.map(camp => [camp.id, camp]));
  const route = routeTotals(routeIds, camps, jungleData, timeSeconds);
  const reasons = mapText.reasons as Record<string, string>;

  function saveRoute() {
    const result = upsertSavedJungleRoute(savedRoutes, routeName, routeIds);
    if (!result.ok) { setRouteMessage(result.reason === "route_limit" ? mapText.routeLimit : mapText.routeNameRequired); return; }
    setSavedRoutes(result.routes);
    setRouteName("");
    setRouteMessage(writeRoutes(result.routes) ? mapText.routeSaved : mapText.routeSaveFailed);
  }
  function removeSavedRoute(name: string) {
    const next = savedRoutes.filter(row => row.name !== name);
    setSavedRoutes(next);
    setRouteMessage(writeRoutes(next) ? "" : mapText.routeSaveFailed);
  }

  return <div className="gamedata-route">
    <h2>{text.routeTitle(routeIds.length)}</h2>
    <p className="gamedata-overview__hint">{text.routeHelp}</p>
    {routeIds.length === 0 ? <p>{mapText.routeEmpty}</p> : <ol className="gamedata-route__list">{routeIds.map((id, index) => {
      const camp = byId.get(id);
      return <li key={`${id}-${index}`}>
        <button type="button" className="gamedata-overview__camp" onClick={() => onSelect(id)}>
          <span>{index + 1}. {camp ? text.campTitle(campCode(camp), mapText[camp.size]) : `${mapText.camp} ${id}`}</span>
        </button>
        <button type="button" className="gamedata-button" aria-label={text.removeStep(index + 1)} onClick={() => setRouteIds(current => current.filter((_, i) => i !== index))}>×</button>
      </li>;
    })}</ol>}
    <dl className="gamedata-route__totals">
      <div><dt>{mapText.routeGold}</dt><dd>{route.expectedGold === null ? text.unknown : `≈ ${Math.round(route.expectedGold)}`}</dd></div>
      <div><dt>{mapText.straightDistance} ({mapText.worldUnits})</dt><dd>{Math.round(route.distance)}</dd></div>
      <div><dt>{mapText.walkAtSpeed}</dt><dd>{clock(route.walkSeconds)}</dd></div>
    </dl>
    {route.reason && <p className="gamedata-unknown-reason">{text.unknown} · {reasons[route.reason] ?? mapText.unknownReason}</p>}
    <p className="gamedata-overview__hint">{mapText.fightDetoursExcluded} · {mapText.noBestRoute}</p>
    <div className="gamedata-route__actions">
      <button type="button" className="gamedata-button" disabled={!routeIds.length} onClick={() => setRouteIds(current => current.slice(0, -1))}>{mapText.undo}</button>
      <button type="button" className="gamedata-button" disabled={!routeIds.length} onClick={() => setRouteIds(() => [])}>{mapText.clear}</button>
    </div>
    <section className="gamedata-route__save" aria-label={text.routeSaveTitle}>
      <h3>{text.routeSaveTitle}</h3>
      <label htmlFor="gamedata-route-name">{mapText.routeName}</label>
      <div>
        <input id="gamedata-route-name" value={routeName} onChange={event => setRouteName(event.currentTarget.value)} placeholder={mapText.routeNamePlaceholder} />
        <button type="button" className="gamedata-button" disabled={!routeIds.length} onClick={saveRoute}>{text.save}</button>
      </div>
      <small>{text.routeUsed(SAVED_JUNGLE_ROUTE_LIMIT, savedRoutes.length)}</small>
      {routeMessage && <p role="status">{routeMessage}</p>}
      {savedRoutes.length > 0 && <ul className="gamedata-route__saved">{savedRoutes.map(row => <li key={row.name}>
        <button type="button" className="gamedata-overview__camp" onClick={() => setRouteIds(() => row.campIds.filter(id => byId.has(id)))}><span>{row.name}</span></button>
        <button type="button" className="gamedata-button" aria-label={`${mapText.deleteRoute}: ${row.name}`} onClick={() => removeSavedRoute(row.name)}>×</button>
      </li>)}</ul>}
    </section>
  </div>;
}
