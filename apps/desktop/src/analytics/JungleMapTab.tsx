import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import jungleDataJson from "../assets/replay-packs/7.42/jungle-data.json" with { type: "json" };
import { JUNGLE_MAP_COPY, type Locale } from "../copy";
import { replayMapUrlForPatch } from "../replay/bundledIcons";
import type { MatchBundle } from "../replay/matchBundle";
import { chooseMapCalibration, replayPackForPatch } from "../replay/replayPack.mjs";
import {
  campExpectedGold,
  campMapPoint,
  groupsForCamp,
  markerDiameter,
  observedCampGold,
  ownJungleRoute,
  readSavedJungleRoutes,
  routeTotals,
  squareMapGeometry,
  upsertSavedJungleRoute,
  writeSavedJungleRoutes,
  zoneGoldTotals,
  type CampSize,
  type JungleCamp,
  type JungleData,
  type JungleGroup,
  type JungleSavedRoute,
} from "./jungleMapModel.mjs";
import "./jungleMap.css";

const DATA = jungleDataJson as unknown as JungleData;

type Props = {
  locale: Locale;
  replayBundle: MatchBundle | null;
  replayHashLinked: boolean;
  replayOwnHeroId: string | null;
};

function readRoutesSafely(): JungleSavedRoute[] {
  try {
    if (typeof window === "undefined") return [];
    return readSavedJungleRoutes(window.localStorage);
  } catch {
    return [];
  }
}

function writeRoutesSafely(routes: JungleSavedRoute[]): boolean {
  try {
    if (typeof window === "undefined") return false;
    return writeSavedJungleRoutes(window.localStorage, routes);
  } catch {
    return false;
  }
}

function formatNumber(value: number, locale: Locale): string {
  return value.toLocaleString(locale === "th" ? "th-TH" : "en-US", { maximumFractionDigits: 4 });
}

function formatGold(value: number, locale: Locale): string {
  return Math.round(value).toLocaleString(locale === "th" ? "th-TH" : "en-US");
}

function formatClock(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  return `${Math.floor(safe / 60)}:${String(safe % 60).padStart(2, "0")}`;
}

function formatUnitName(unitId: string): string {
  return unitId.replace(/^npc_dota_neutral_/, "").replaceAll("_", " ");
}

function sizeLabel(size: CampSize, text: typeof JUNGLE_MAP_COPY[Locale]): string {
  return text[size];
}

function zoneLabel(zone: string, locale: Locale): string {
  const copy = JUNGLE_MAP_COPY[locale];
  const side = zone.startsWith("R") ? copy.radiant : copy.dire;
  return locale === "th" ? `${copy.zone} ${side} ${zone.slice(1)} (${zone})` : `${side} jungle ${zone.slice(1)} (${zone})`;
}

function formatRange(min: number | null, max: number | null, locale: Locale): string {
  return min === null || max === null ? JUNGLE_MAP_COPY[locale].unknown : `${formatGold(min, locale)}–${formatGold(max, locale)}`;
}

function reasonText(reason: string | null | undefined, locale: Locale): string {
  const copy = JUNGLE_MAP_COPY[locale];
  if (!reason) return copy.unknownReason;
  if (reason === "no_replay") return copy.noReplay;
  return copy.reasons[reason as keyof typeof copy.reasons] ?? reason;
}

function chanceLabel(value: number | null, locale: Locale): string {
  return value === null ? JUNGLE_MAP_COPY[locale].unknown : `${Math.round(value * 100)}%`;
}

function unitCounts(group: JungleGroup): string {
  return group.units.map(([unit, count]) => `${count}× ${formatUnitName(unit)}`).join(", ");
}

export function JungleMapTab({ locale, replayBundle, replayHashLinked, replayOwnHeroId }: Props) {
  const text = JUNGLE_MAP_COPY[locale];
  const [timeSeconds, setTimeSeconds] = useState(600);
  const [routeIds, setRouteIds] = useState<number[]>([]);
  const [activeCampId, setActiveCampId] = useState<number | null>(null);
  const [savedRoutes, setSavedRoutes] = useState(readRoutesSafely);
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

  const pack = useMemo(() => replayPackForPatch(DATA.patch), []);
  const calibration = useMemo(() => pack.state === "ready"
    ? chooseMapCalibration(null, null, pack.pack.map).calibration
    : null, [pack]);
  const mapUrl = replayMapUrlForPatch(DATA.patch);
  const mapGeometry = squareMapGeometry(mapPanelSize.width, mapPanelSize.height);
  const mapImageStyle: CSSProperties = { width: mapGeometry.image.width, height: mapGeometry.image.height };
  const byId = useMemo(() => new Map(DATA.camps.map(camp => [camp.id, camp])), []);
  const zoneTotals = useMemo(() => zoneGoldTotals(DATA.camps, DATA, timeSeconds), [timeSeconds]);
  const route = useMemo(() => routeTotals(routeIds, DATA.camps, DATA, timeSeconds), [routeIds, timeSeconds]);
  const observed = useMemo(() => {
    if (!replayBundle) return { available: false as const, reason: "no_replay" };
    return observedCampGold({
      bundle: replayBundle,
      ownHeroId: replayOwnHeroId,
      hashLinked: replayHashLinked,
      referenceCamps: DATA.camps,
    });
  }, [replayBundle, replayHashLinked, replayOwnHeroId]);
  const ownRoute = useMemo(() => replayBundle
    ? ownJungleRoute({
      bundle: replayBundle,
      ownHeroId: replayOwnHeroId,
      hashLinked: replayHashLinked,
      beforeSeconds: timeSeconds,
      referenceCamps: DATA.camps,
    })
    : { available: false as const, reason: "no_replay" },
  [replayBundle, replayHashLinked, replayOwnHeroId, timeSeconds]);
  const activeCamp = activeCampId === null ? null : byId.get(activeCampId) ?? null;
  const activeGold = activeCamp ? campExpectedGold(activeCamp, DATA, DATA.camps, timeSeconds) : null;
  const activeGroups = activeCamp ? groupsForCamp(activeCamp, DATA) : [];
  const tooltipPoint = activeCamp ? campMapPoint(activeCamp, calibration) : null;
  const tooltipStyle: CSSProperties = tooltipPoint ? {
    left: tooltipPoint.x > 50 ? "auto" : "2%",
    right: tooltipPoint.x > 50 ? "2%" : "auto",
    top: tooltipPoint.y > 50 ? "auto" : "2%",
    bottom: tooltipPoint.y > 50 ? "2%" : "auto",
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
    if (!result.ok) {
      setRouteMessage(result.reason === "route_limit" ? text.routeLimit : text.routeNameRequired);
      return;
    }
    setSavedRoutes(result.routes);
    setRouteName("");
    setRouteMessage(writeRoutesSafely(result.routes) ? text.routeSaved : text.routeSaveFailed);
  }

  function removeSavedRoute(name: string) {
    const next = savedRoutes.filter(routeRow => routeRow.name !== name);
    setSavedRoutes(next);
    setRouteMessage(writeRoutesSafely(next) ? "" : text.routeSaveFailed);
  }

  function observedValue(campId: number): { value: string; reason?: string } {
    if (!observed.available) return { value: text.unknown, reason: reasonText(observed.reason, locale) };
    const amount = observed.goldByCamp[campId];
    return amount === undefined
      ? { value: text.unknown, reason: text.noObservedRows }
      : { value: formatGold(amount, locale) };
  }

  return <main className="jungle-tab" role="tabpanel" aria-label={text.title}>
    <section className="jungle-timebar" aria-label={text.time}>
      <div className="jungle-timebar__label">
        <label htmlFor="jungle-time">{text.time}</label>
        <output htmlFor="jungle-time">{formatClock(timeSeconds)}</output>
      </div>
      <input id="jungle-time" type="range" min={0} max={60} step={0.5} value={timeSeconds / 60}
        onChange={event => setTimeSeconds(Number(event.currentTarget.value) * 60)}
        aria-label={`${text.time}: ${formatClock(timeSeconds)}`} />
      <small>{text.upgradeRule}</small>
    </section>

    <div className="jungle-workspace">
      <section className="jungle-map-column" aria-label={text.title}>
        <div className="jungle-map-panel" ref={mapPanelRef}>
          {mapUrl && calibration ? mapGeometry.size > 0 && <div className="jungle-map-canvas" role="group" aria-label={text.title}
            style={{ width: mapGeometry.canvas.width, height: mapGeometry.canvas.height }}>
                <img className="jungle-map-image" style={mapImageStyle} src={mapUrl} alt={text.mapAlt(DATA.patch)} draggable={false} />
            <div className="jungle-marker-layer" style={{ width: mapGeometry.markerLayer.width, height: mapGeometry.markerLayer.height }}>
            {DATA.camps.map(camp => {
              const point = campMapPoint(camp, calibration);
              if (!point) return null;
              const routeStep = routeIds.indexOf(camp.id);
              const observedGold = observed.available ? observed.goldByCamp[camp.id] : undefined;
              const size = markerDiameter(camp.size, mapGeometry.size);
              return <button key={camp.id} type="button" className="jungle-map-marker" data-size={camp.size} data-zone={camp.zone}
                style={{ left: `${point.x}%`, top: `${point.y}%`, "--jungle-marker-size": `${size}px`, "--jungle-marker-step-size": `${Math.max(14, Math.round(size * 0.62))}px` } as CSSProperties}
                aria-label={`${text.camp} ${camp.id}, ${sizeLabel(camp.size, text)}, ${zoneLabel(camp.zone, locale)}${observedGold !== undefined ? `, ${text.observedGold} ${formatGold(observedGold, locale)}` : ""}${routeStep >= 0 ? `, ${routeStep + 1}` : ""}`}
                aria-describedby={activeCampId === camp.id ? `jungle-camp-tooltip-${camp.id}` : undefined}
                onMouseEnter={() => setActiveCampId(camp.id)} onMouseLeave={() => setActiveCampId(null)}
                onFocus={() => setActiveCampId(camp.id)} onBlur={() => setActiveCampId(null)}
                onClick={() => appendCamp(camp.id)}>
                <span className="jungle-map-marker__id">{camp.id}</span>
                {routeStep >= 0 && <span className="jungle-map-marker__step">{routeStep + 1}</span>}
                {observedGold !== undefined && <span className="jungle-map-marker__gold">{formatGold(observedGold, locale)}</span>}
              </button>;
            })}
            </div>
            {activeCamp && activeGold && <div id={`jungle-camp-tooltip-${activeCamp.id}`} className="jungle-camp-tooltip" role="tooltip" style={tooltipStyle}>
              <header><strong>{text.camp} {activeCamp.id} · {sizeLabel(activeCamp.size, text)}</strong><span data-zone={activeCamp.zone}>{zoneLabel(activeCamp.zone, locale)}</span></header>
              <p className="jungle-camp-tooltip__expected">
                {activeGold.reason ? <><b>{text.unknown}</b> · {reasonText(activeGold.reason, locale)}</>
                  : <>{formatGold(activeGold.mean!, locale)} <small>({formatRange(activeGold.min, activeGold.max, locale)})</small> · {formatClock(timeSeconds)}</>}
              </p>
              <p className="jungle-camp-tooltip__observed">
                {text.observedGold}: <b title={observedValue(activeCamp.id).reason}>{observedValue(activeCamp.id).value}</b>
                {observedValue(activeCamp.id).reason && <small> · {observedValue(activeCamp.id).reason}</small>}
              </p>
              <table><thead><tr><th>{text.possibleGroups}</th><th>{text.chance}</th><th>{text.groupGold}</th></tr></thead>
                <tbody>{activeGroups.map((group, index) => {
                  const range = activeGold.groupGold[index];
                  return <tr key={`${group.name}-${index}`}>
                    <td><strong>{group.name}</strong><small>{unitCounts(group)}</small>
                      {group.needs_check && <span className="jungle-needs-check">{text.needsCheck}: {text.gameFile} {formatRange(group.needs_check.game_file_total.min, group.needs_check.game_file_total.max, locale)} · {text.liquipedia} {formatRange(group.needs_check.liquipedia_total.min, group.needs_check.liquipedia_total.max, locale)}</span>}
                      {group.note && <span className="jungle-group-note">{text.skeletonExcluded}</span>}
                    </td>
                    <td>{chanceLabel(activeGold.chance?.first ?? null, locale)}<small>{text.firstSpawn}</small><small>{chanceLabel(activeGold.chance?.later ?? null, locale)} {text.laterSpawn}</small></td>
                    <td>{range ? formatRange(range.min, range.max, locale) : text.unknown}</td>
                  </tr>;
                })}</tbody>
              </table>
              <small className="jungle-assumption">{text.chanceAssumption}</small>
              <small className="jungle-provenance">Valve 7.42 patch notes · Liquipedia · {String((DATA.sources.groups as { accessed?: unknown }).accessed ?? "")}</small>
            </div>}
          </div> : <div className="jungle-map-unavailable" role="status">{text.unknown} · {reasonText("camp_positions_unknown", locale)}</div>}
        </div>
        <footer className="jungle-map-caption">
          <span>{text.calibration}</span>
          <span>{text.dataSource}</span>
        <span>{text.riverCamps} · {text.noBestRoute} · {text.noNetwork}</span>
        </footer>
      </section>

      <aside className="jungle-info-scroll" aria-label={text.infoLabel}>
        <section className="jungle-card jungle-zone-card">
          <h2>{text.zoneTotals}</h2>
          <table className="jungle-zone-table"><thead><tr><th>{text.zone}</th><th>{text.minimum}</th><th>{text.mean}</th><th>{text.maximum}</th></tr></thead>
            <tbody>{sortedZones.map(zone => {
              const total = zoneTotals[zone]!;
              return <tr key={zone}>
                <th scope="row"><span className="jungle-zone-swatch" data-zone={zone} />{zoneLabel(zone, locale)}
                  {total.reason && <small className="jungle-unknown-reason">{reasonText(total.reason, locale)}</small>}</th>
                <td title={total.reason ? reasonText(total.reason, locale) : undefined}>{total.min === null ? text.unknown : formatGold(total.min, locale)}</td>
                <td title={total.reason ? reasonText(total.reason, locale) : undefined}>{total.mean === null ? text.unknown : formatGold(total.mean, locale)}</td>
                <td title={total.reason ? reasonText(total.reason, locale) : undefined}>{total.max === null ? text.unknown : formatGold(total.max, locale)}</td>
              </tr>;
            })}</tbody>
          </table>
          <details className="jungle-observed-list">
            <summary>{text.observedGold}</summary>
            {!observed.available && <p title={reasonText(observed.reason, locale)}>{text.unknown} · {reasonText(observed.reason, locale)}</p>}
            <ul>{DATA.camps.map(camp => {
              const result = observedValue(camp.id);
              return <li key={camp.id} title={result.reason}>{text.camp} {camp.id} · {zoneLabel(camp.zone, locale)} <b>{result.value}</b></li>;
            })}</ul>
          </details>
        </section>

        <section className="jungle-card jungle-route-card">
          <h2>{text.routeBuilder}</h2>
          {routeResult.length === 0 ? <p>{text.routeEmpty}</p> : <ol className="jungle-route-list">
            {routeResult.map(({ camp, index }) => <li key={`${camp.id}-${index}`}>
              <span>{index + 1}. {text.camp} {camp.id} · {zoneLabel(camp.zone, locale)}</span>
              <button type="button" aria-label={`${text.undo} ${index + 1}`} onClick={() => setRouteIds(current => current.filter((_, i) => i !== index))}>×</button>
            </li>)}
          </ol>}
          <p className="jungle-route-total">
            {text.routeGold}: <b>{route.expectedGold === null ? text.unknown : formatGold(route.expectedGold, locale)}</b>
            <span>{text.straightDistance}: {formatNumber(Math.round(route.distance), locale)} {text.worldUnits}</span>
            <span>{text.walkAtSpeed}: {formatClock(route.walkSeconds)}</span>
            <small>{text.fightDetoursExcluded}</small>
          </p>
          {route.reason && <small>{text.unknown} · {reasonText(route.reason, locale)}</small>}
          <div className="jungle-route-actions">
            <button type="button" disabled={!routeIds.length} onClick={() => setRouteIds(current => current.slice(0, -1))}>{text.undo}</button>
            <button type="button" disabled={!routeIds.length} onClick={() => setRouteIds([])}>{text.clear}</button>
          </div>
          <div className="jungle-route-save">
            <label htmlFor="jungle-route-name">{text.routeName}</label>
            <input id="jungle-route-name" value={routeName} onChange={event => setRouteName(event.currentTarget.value)} placeholder={text.routeNamePlaceholder} />
            <button type="button" disabled={!routeIds.length} onClick={saveRoute}>{text.saveRoute}</button>
            <small>{text.routeLimit}</small>
            {routeMessage && <p role="status">{routeMessage}</p>}
          </div>
          {savedRoutes.length > 0 && <div className="jungle-saved-routes">
            <h3>{text.savedRoutes}</h3>
            <ul>{savedRoutes.map(routeRow => <li key={routeRow.name}>
              <button type="button" className="jungle-saved-route-name" onClick={() => setRouteIds(routeRow.campIds.filter(id => byId.has(id)))}>{routeRow.name}</button>
              <button type="button" aria-label={`${text.deleteRoute}: ${routeRow.name}`} onClick={() => removeSavedRoute(routeRow.name)}>×</button>
            </li>)}</ul>
          </div>}
        </section>

        <section className="jungle-card jungle-own-route" aria-label={text.ownRoute}>
          <h2>{text.ownRoute}</h2>
          <p>{text.beforeMinute} {formatClock(timeSeconds)} · {text.ownRouteDefault}</p>
          {!ownRoute.available ? <p className="jungle-route-unavailable" role="status" title={reasonText(ownRoute.reason, locale)}>{text.unknown} · {reasonText(ownRoute.reason, locale)}</p>
            : <>
              {ownRoute.visits.length === 0 ? <p>{text.routeEmpty}</p> : <ol>{ownRoute.visits.map((visit, index) => <li key={`${visit.campId}-${visit.atSeconds}-${index}`}>
                {formatClock(visit.atSeconds)} · {text.camp} {visit.campId} · {zoneLabel(visit.zone, locale)} · {formatGold(visit.gold, locale)}
              </li>)}</ol>}
              <p className="jungle-own-route-counts">
                {text.unplacedRows}: {ownRoute.unplacedRows} · {text.unresolvedRows}: {ownRoute.unresolvedRows}
              </p>
              <p>{text.ownRouteGoldTotal}: <b>{formatGold(ownRoute.totalGold, locale)}</b></p>
            </>}
        </section>
      </aside>
    </div>
  </main>;
}
