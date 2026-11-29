import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { JUNGLE_MAP_COPY, GAME_DATA_COPY, type Locale } from "../copy";
import rulesJson from "../assets/game-data/7.42/rules.json" with { type: "json" };
import { replayMapUrlForPatch } from "./bundledIcons";
import type { MatchBundle } from "./matchBundle";
import { chooseMapCalibration, replayPackForPatch } from "./replayPack.mjs";
import { campMapPoint, markerDiameter, observedCampGold, ownJungleRoute, replayJungleSectionVisible, squareMapGeometry, type JungleCamp } from "../analytics/jungleMapModel.mjs";
import type { OwnJungleRoute } from "../gamedata/gameDataModel.mjs";
import "../analytics/jungleMap.css";

const RULES = rulesJson as unknown as { patch: string; camps: JungleCamp[] };

function clock(seconds: number, unknown: string): string {
  if (!Number.isFinite(seconds)) return unknown;
  const safe = Math.max(0, Math.floor(seconds));
  return `${Math.floor(safe / 60)}:${String(safe % 60).padStart(2, "0")}`;
}

function amount(value: number | undefined, locale: Locale, unknown: string): string {
  return value === undefined ? unknown : value.toLocaleString(locale === "th" ? "th-TH" : "en-US");
}

export function ReplayJungleSection({ locale, bundle, ownHeroId, hashLinked }: {
  locale: Locale; bundle: MatchBundle; ownHeroId: string | null; hashLinked: boolean;
}) {
  const text = JUNGLE_MAP_COPY[locale];
  const copy = GAME_DATA_COPY[locale];
  const [beforeSeconds, setBeforeSeconds] = useState(600);
  const mapPanelRef = useRef<HTMLDivElement>(null);
  const [mapPanelSize, setMapPanelSize] = useState({ width: 0, height: 0 });
  const visible = replayJungleSectionVisible(bundle);
  const pack = useMemo(() => replayPackForPatch(bundle.patch), [bundle.patch]);
  const calibration = useMemo(() => pack.state === "ready"
    ? chooseMapCalibration(bundle.calibration, bundle.mapSize, pack.pack.map).calibration
    : null, [bundle.calibration, bundle.mapSize, pack]);
  const mapUrl = replayMapUrlForPatch(bundle.patch);
  const geometry = squareMapGeometry(mapPanelSize.width, mapPanelSize.height);
  const observed = useMemo(() => observedCampGold({ bundle, ownHeroId, hashLinked, referenceCamps: RULES.camps }), [bundle, hashLinked, ownHeroId]);
  const ownRoute = useMemo(() => ownJungleRoute({ bundle, ownHeroId, hashLinked, beforeSeconds, referenceCamps: RULES.camps }), [beforeSeconds, bundle, hashLinked, ownHeroId]);

  useEffect(() => {
    const panel = mapPanelRef.current;
    if (!panel) return undefined;
    const measure = () => setMapPanelSize({ width: panel.clientWidth, height: panel.clientHeight });
    measure();
    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver(measure);
      observer.observe(panel);
      return () => observer.disconnect();
    }
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, []);

  if (!visible) return null;
  return <details className="replay-jungle-section" data-schema="3.3+">
    <summary>{copy.jungle}</summary>
    <div className="replay-jungle-content">
      <section className="replay-jungle-map-column" aria-label={copy.jungle}>
        <div className="jungle-map-panel replay-jungle-map" ref={mapPanelRef}>
          {mapUrl && calibration && geometry.size > 0 ? <div className="jungle-map-canvas" style={{ width: geometry.canvas.width, height: geometry.canvas.height }}>
            <img className="jungle-map-image" style={{ width: geometry.image.width, height: geometry.image.height }} src={mapUrl} alt={text.mapAlt(bundle.patch ?? RULES.patch)} draggable={false} />
            <div className="jungle-marker-layer" style={{ width: geometry.markerLayer.width, height: geometry.markerLayer.height }}>
              {RULES.camps.map(camp => {
                const point = campMapPoint(camp, calibration);
                if (!point) return null;
                const gold = observed.available ? observed.goldByCamp[camp.id] : undefined;
                return <span key={camp.id} className="jungle-map-marker" data-size={camp.size} data-zone={camp.zone}
                  style={{ left: `${point.x}%`, top: `${point.y}%`, "--jungle-marker-size": `${markerDiameter(camp.size, geometry.size)}px` } as CSSProperties}>
                  <span className="jungle-map-marker__id">{camp.id}</span>
                  {gold !== undefined && <span className="jungle-map-marker__gold">{amount(gold, locale, copy.unknown)}</span>}
                </span>;
              })}
            </div>
          </div> : <p role="status">{copy.unknown} · {text.reasons.camp_positions_unknown}</p>}
        </div>
        <ul className="replay-jungle-observed-list" aria-label={text.observedGold}>
          {RULES.camps.map(camp => <li key={camp.id}><span>{text.camp} {camp.id} · {camp.zone}</span>
            <b title={!observed.available ? observed.reason : undefined}>{amount(observed.available ? observed.goldByCamp[camp.id] : undefined, locale, copy.unknown)}</b></li>)}
        </ul>
        {!observed.available && <p role="status">{copy.unknown} · {text.reasons[observed.reason as keyof typeof text.reasons] ?? text.unknownReason}</p>}
        {observed.available && (observed.unplacedRows > 0 || observed.unresolvedRows > 0) && <p>
          {text.unplacedRows}: {observed.unplacedRows} · {text.unresolvedRows}: {observed.unresolvedRows}
        </p>}
      </section>
      <section className="replay-jungle-route" aria-label={text.ownRoute}>
        <h3>{text.ownRoute}</h3>
        <label htmlFor="replay-jungle-time">{text.beforeMinute} {clock(beforeSeconds, copy.unknown)}</label>
        <input id="replay-jungle-time" type="range" min={0} max={3600} step={30} value={beforeSeconds}
          onChange={event => setBeforeSeconds(Number(event.currentTarget.value))} aria-label={text.beforeMinute} />
        {!ownRoute.available ? <p role="status">{copy.unknown} · {text.reasons[ownRoute.reason as keyof typeof text.reasons] ?? text.unknownReason}</p>
          : <>
            {ownRoute.visits.length === 0 ? <p>{text.routeEmpty}</p> : <ol>{ownRoute.visits.map((visit: OwnJungleRoute["visits"][number], index: number) => <li key={`${visit.campId}-${visit.atSeconds}-${index}`}>
              {clock(visit.atSeconds, copy.unknown)} · {text.camp} {visit.campId} · {visit.zone} · {amount(visit.gold, locale, copy.unknown)}
            </li>)}</ol>}
            <p>{text.ownRouteGoldTotal}: <b>{amount(ownRoute.totalGold, locale, copy.unknown)}</b></p>
            <p>{text.unplacedRows}: {ownRoute.unplacedRows} · {text.unresolvedRows}: {ownRoute.unresolvedRows}</p>
          </>}
      </section>
    </div>
  </details>;
}
