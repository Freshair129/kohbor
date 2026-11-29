import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { JUNGLE_MAP_COPY, GAME_DATA_COPY, type Locale } from "../copy";
import { replayMapUrlForPatch } from "../replay/bundledIcons";
import { chooseMapCalibration, replayPackForPatch } from "../replay/replayPack.mjs";
import { campExpectedGold, routeTotals, type JungleCamp, type JungleData } from "./gameDataModel.mjs";
import type { GameDataRules, MergedGameData } from "./gameDataModel.mjs";
import { CampCard } from "./CampCard";
import { CampOverview } from "./CampOverview";
import { CreepPanel } from "./CreepPanel";
import { JungleInspector, type InspectorTab } from "./JungleInspector";
import { JungleMap } from "./JungleMap";
import { RoutePanel } from "./RoutePanel";
import { clock } from "./TimeControl";

const LEGEND_HEIGHT = 36;
const INSPECTOR_MIN = 660;

/** Map side = min(body height − legend, max(40 % of width, width − 660 px)), so the inspector keeps about 600 px. */
export function jungleMapSide(width: number, height: number): number {
  if (!(width > 0) || !(height > 0)) return 0;
  return Math.max(0, Math.floor(Math.min(height - LEGEND_HEIGHT, Math.max(width * 0.4, width - INSPECTOR_MIN))));
}

export function JunglePage({ locale, data, rules, dataAvailable, snapshotSettled, timeSeconds }: {
  locale: Locale; data: MergedGameData; rules: GameDataRules; dataAvailable: boolean; snapshotSettled: boolean; timeSeconds: number;
}) {
  const text = GAME_DATA_COPY[locale];
  const mapText = JUNGLE_MAP_COPY[locale];
  const [selectedCampId, setSelectedCampId] = useState<number | null>(null);
  const [inspectorTab, setInspectorTab] = useState<InspectorTab>("camp");
  const [campUnitId, setCampUnitId] = useState<string | null>(null);
  const [browserUnitId, setBrowserUnitId] = useState<string | null>(null);
  const [routeIds, setRouteIds] = useState<number[]>([]);
  const pageRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });

  useEffect(() => {
    const page = pageRef.current;
    if (!page) return undefined;
    const measure = () => {
      const next = { width: page.clientWidth, height: page.clientHeight };
      setSize(current => current.width === next.width && current.height === next.height ? current : next);
    };
    measure();
    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver(measure);
      observer.observe(page);
      return () => observer.disconnect();
    }
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, []);

  const jungleData = useMemo(() => ({ ...rules, game_build: data.gameBuild ?? data.fallbackBuild, units: data.units }) as unknown as JungleData, [data, rules]);
  const pack = useMemo(() => replayPackForPatch(rules.patch), [rules.patch]);
  const calibration = useMemo(() => pack.state === "ready" ? chooseMapCalibration(null, null, pack.pack.map).calibration : null, [pack]);
  const mapUrl = replayMapUrlForPatch(rules.patch);
  const camps = rules.camps ?? [];
  const byId = useMemo(() => new Map(camps.map(camp => [camp.id, camp])), [camps]);
  const selectedCamp = selectedCampId === null ? null : byId.get(selectedCampId) ?? null;
  const route = routeTotals(routeIds, camps, jungleData, timeSeconds);
  const side = jungleMapSide(size.width, size.height);
  const goldFor = useCallback((camp: JungleCamp) => campExpectedGold(camp, jungleData, camps, timeSeconds), [jungleData, camps, timeSeconds]);

  function selectCamp(id: number) {
    setSelectedCampId(id);
    setCampUnitId(null);
    setInspectorTab("camp");
  }
  function addCamp(id: number) {
    setRouteIds(current => [...current, id]);
  }
  function clearSelection() {
    setSelectedCampId(null);
  }
  function stepCamp(delta: number) {
    if (!selectedCamp || camps.length === 0) return;
    const index = camps.findIndex(camp => camp.id === selectedCamp.id);
    selectCamp(camps[(index + delta + camps.length) % camps.length]!.id);
  }

  return <div className="gamedata-jungle" ref={pageRef}
    style={{ gridTemplateColumns: side > 0 ? `${side}px minmax(0, 1fr)` : undefined } as CSSProperties}
    onKeyDown={event => { if (event.key === "Escape" && selectedCampId !== null) clearSelection(); }}>
    <section className="gamedata-jungle__map" aria-label={mapText.title}>
      <JungleMap camps={camps} calibration={calibration} mapUrl={mapUrl} side={side} selectedId={selectedCampId} routeIds={routeIds}
        goldFor={goldFor} onSelect={selectCamp} onAdd={addCamp} onClear={clearSelection} text={text} mapText={mapText} patch={rules.patch} />
      <footer className="gamedata-map-legend">
        <span><i className="gamedata-legend-dot" data-size="small" />{mapText.small}</span>
        <span><i className="gamedata-legend-dot" data-size="medium" />{mapText.medium}</span>
        <span><i className="gamedata-legend-dot" data-size="large" />{mapText.large}</span>
        <span><i className="gamedata-legend-dot" data-size="ancient" />{mapText.ancient}</span>
        <span><i className="gamedata-legend-dot" data-side="radiant" />{mapText.radiant}</span>
        <span><i className="gamedata-legend-dot" data-side="dire" />{mapText.dire}</span>
        {routeIds.length > 0 && <span className="gamedata-chip">{text.routeChip(routeIds.length, route.expectedGold === null ? text.unknown : String(Math.round(route.expectedGold)), clock(route.walkSeconds))}</span>}
        <details className="gamedata-sources">
          <summary>{text.dataSourceTitle}</summary>
          <ul>
            <li>{text.dataSourceCamps}</li>
            <li>{text.dataSourceGold}</li>
            <li>{text.dataSourceGroups}</li>
            <li>{text.dataSourceLimits}</li>
          </ul>
        </details>
      </footer>
    </section>
    <JungleInspector tab={inspectorTab} onTab={setInspectorTab} routeCount={routeIds.length} text={text}>
      {inspectorTab === "camp" && (selectedCamp
        ? <CampCard camp={selectedCamp} jungleData={jungleData} data={data} rules={rules} timeSeconds={timeSeconds} routeIds={routeIds}
          selectedUnitId={campUnitId} onSelectUnit={setCampUnitId} onBack={clearSelection} onStep={stepCamp} onAdd={() => addCamp(selectedCamp.id)}
          onCampSelect={selectCamp} dataAvailable={dataAvailable} snapshotSettled={snapshotSettled} locale={locale} text={text} mapText={mapText} />
        : <CampOverview camps={camps} jungleData={jungleData} timeSeconds={timeSeconds} onSelect={selectCamp} text={text} mapText={mapText} />)}
      {inspectorTab === "creeps" && <CreepPanel locale={locale} data={data} rules={rules} dataAvailable={dataAvailable} snapshotSettled={snapshotSettled}
        timeSeconds={timeSeconds} selectedUnitId={browserUnitId} onSelect={setBrowserUnitId} onCampSelect={selectCamp} />}
      {inspectorTab === "route" && <RoutePanel routeIds={routeIds} setRouteIds={setRouteIds} camps={camps} jungleData={jungleData}
        timeSeconds={timeSeconds} onSelect={selectCamp} text={text} mapText={mapText} />}
    </JungleInspector>
  </div>;
}
