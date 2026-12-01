import { useRef, useState, type CSSProperties, type KeyboardEvent, type MouseEvent } from "react";
import type { GAME_DATA_COPY, JUNGLE_MAP_COPY, Locale } from "../copy";
import { campMapPoint } from "../analytics/jungleMapModel.mjs";
import type { CampGold, JungleCamp } from "./gameDataModel.mjs";
import { campCode, campMarkerDiameter, nearestCampInDirection } from "./gameDataViewModel.mjs";

type Calibration = Parameters<typeof campMapPoint>[1];
const ARROWS: Record<string, "up" | "down" | "left" | "right"> = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" };

/**
 * The map is the primary object: markers coloured by side, one tab stop with arrow-key movement,
 * a one-line tag on hover or focus, click/Enter selects, Shift+click/Shift+Enter adds to the route.
 * Nothing else floats over it.
 */
export function JungleMap({ camps, calibration, mapUrl, side, selectedId, routeIds, goldFor, onSelect, onAdd, onClear, text, mapText, patch }: {
  camps: JungleCamp[];
  calibration: Calibration | null;
  mapUrl: string | null;
  side: number;
  selectedId: number | null;
  routeIds: number[];
  goldFor: (camp: JungleCamp) => CampGold;
  onSelect: (id: number) => void;
  onAdd: (id: number) => void;
  onClear: () => void;
  text: typeof GAME_DATA_COPY[Locale];
  mapText: typeof JUNGLE_MAP_COPY[Locale];
  patch: string;
}) {
  const [hoverId, setHoverId] = useState<number | null>(null);
  const [focusId, setFocusId] = useState<number | null>(null);
  const refs = useRef<Record<number, HTMLButtonElement | null>>({});
  const points = new Map(camps.map(camp => [camp.id, campMapPoint(camp, calibration)]));
  const tabStop = selectedId ?? focusId ?? camps[0]?.id ?? null;
  const tagId = hoverId ?? focusId;
  const tagCamp = tagId === null ? null : camps.find(camp => camp.id === tagId) ?? null;
  const tagPoint = tagCamp ? points.get(tagCamp.id) : null;
  const routePoints = routeIds.map(id => points.get(id)).filter((point): point is { x: number; y: number } => Boolean(point));

  if (!mapUrl || !calibration || side <= 0) {
    return <div className="gamedata-map gamedata-map--unavailable" role="status">{text.unknown} · {text.mapUnavailable}</div>;
  }

  function tag(camp: JungleCamp): string {
    const gold = goldFor(camp);
    const value = gold.mean === null ? text.unknown
      : `${Math.round(gold.mean)} (${Math.round(gold.min!)}–${Math.round(gold.max!)})`;
    return text.campTag(campCode(camp), mapText[camp.size], value);
  }
  function onKey(event: KeyboardEvent<HTMLButtonElement>, camp: JungleCamp) {
    const direction = ARROWS[event.key];
    if (direction) {
      event.preventDefault();
      const next = nearestCampInDirection(camp.id, direction, camps, candidate => points.get(candidate.id) ?? null);
      if (next !== null) { setFocusId(next); refs.current[next]?.focus(); }
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (event.shiftKey) onAdd(camp.id); else onSelect(camp.id);
    } else if (event.key === "Escape") {
      onClear();
    }
  }
  function onClick(event: MouseEvent<HTMLButtonElement>, camp: JungleCamp) {
    if (event.shiftKey) onAdd(camp.id); else onSelect(camp.id);
  }

  return <div className="gamedata-map" style={{ width: side, height: side }} role="group" aria-label={text.mapLabel}>
    <img className="gamedata-map__image" src={mapUrl} alt={mapText.mapAlt(patch)} draggable={false} />
    {routePoints.length > 1 && <svg className="gamedata-map__route" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
      <polyline points={routePoints.map(point => `${point.x},${point.y}`).join(" ")} />
    </svg>}
    {camps.map(camp => {
      const point = points.get(camp.id);
      if (!point) return null;
      const step = routeIds.indexOf(camp.id);
      const campSide = camp.zone.startsWith("R") ? "radiant" : "dire";
      const diameter = campMarkerDiameter(camp.size, side);
      return <button key={camp.id} type="button" className="gamedata-marker" data-side={campSide} data-size={camp.size}
        data-selected={selectedId === camp.id ? "true" : undefined} tabIndex={tabStop === camp.id ? 0 : -1}
        aria-pressed={selectedId === camp.id} aria-label={`${tag(camp)}${step >= 0 ? ` · ${text.routeStepChip(step + 1)}` : ""}`}
        ref={element => { refs.current[camp.id] = element; }}
        style={{ left: `${point.x}%`, top: `${point.y}%`, "--gamedata-marker": `${diameter}px` } as CSSProperties}
        onMouseEnter={() => setHoverId(camp.id)} onMouseLeave={() => setHoverId(current => current === camp.id ? null : current)}
        onFocus={() => setFocusId(camp.id)} onBlur={() => setFocusId(current => current === camp.id ? null : current)}
        onClick={event => onClick(event, camp)} onKeyDown={event => onKey(event, camp)}>
        <span className="gamedata-marker__dot" aria-hidden="true" />
        <span className="gamedata-marker__code" aria-hidden="true">{campCode(camp)}</span>
        {step >= 0 && <span className="gamedata-marker__step" aria-hidden="true">{step + 1}</span>}
      </button>;
    })}
    {tagCamp && tagPoint && <span className="gamedata-map__tag" aria-hidden="true"
      data-below={tagPoint.y < 12 ? "true" : undefined}
      style={{ left: `${Math.min(80, Math.max(20, tagPoint.x))}%`, top: `${tagPoint.y}%` }}>{tag(tagCamp)}</span>}
  </div>;
}
