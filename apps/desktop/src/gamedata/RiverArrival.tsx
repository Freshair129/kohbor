import type { GAME_DATA_COPY, Locale } from "../copy";
import type { LaneArrival } from "./gameDataModel.mjs";
import { NeedsCheckMark } from "./NeedsCheck";
import { UnknownReason } from "./UnknownReason";
import { clock } from "./TimeControl";

type Text = typeof GAME_DATA_COPY[Locale];
export type LaneId = "top" | "mid" | "bot";
export const LANES: LaneId[] = ["top", "mid", "bot"];

function seconds(value: number): string {
  return (Math.round(value * 10) / 10).toFixed(1);
}

function arrivalText(arrival: LaneArrival, text: Text, short = false): string {
  if (arrival.basis === "clash" && arrival.clashSeconds !== null) {
    return short ? text.clashShort(seconds(arrival.clashSeconds)) : text.clashBeforeRiver(seconds(arrival.clashSeconds));
  }
  if (arrival.arrivalSeconds === null) return text.unknown;
  const value = clock(Math.round(arrival.arrivalSeconds));
  return arrival.basis === "computed" ? `≈ ${value}` : value;
}

/** The river row on a wave card: "≈ m:ss" or "—" (the reason is printed once in the selected wave's detail). */
export function ArrivalCardRow({ arrival, text }: { arrival: LaneArrival | null; text: Text }) {
  return <span className="gamedata-wave-card__row gamedata-wave-card__river">
    <span>{text.cardRiver}</span>
    <b title={arrival ? arrivalText(arrival, text) : undefined}>{arrival ? arrivalText(arrival, text, true) : text.unknown}{arrival?.needsCheck && <> <NeedsCheckMark text={text} compact /></>}</b>
  </span>;
}

/** Three lanes × Radiant / Dire for the selected wave, the chosen lane highlighted, one reason line for unknown values. */
export function ArrivalTable({ arrivals, lane, spawnSeconds, text }: {
  arrivals: Record<LaneId, Record<"radiant" | "dire", LaneArrival>>; lane: LaneId; spawnSeconds: number | null; text: Text;
}) {
  const all = LANES.flatMap(id => [arrivals[id].radiant, arrivals[id].dire]);
  const reason = all.find(arrival => arrival.reason)?.reason ?? null;
  const computed = all.find(arrival => arrival.basis === "computed");
  const observed = all.some(arrival => arrival.basis === "observed");
  const clash = all.some(arrival => arrival.basis === "clash");
  const cell = (arrival: LaneArrival) => <td>
    {arrivalText(arrival, text)}
    {arrival.travelSeconds !== null && <small> +{clock(Math.round(arrival.travelSeconds))}</small>}
    {arrival.needsCheck && <> <NeedsCheckMark text={text} compact /></>}
  </td>;
  return <div className="gamedata-stat-box gamedata-arrival">
    <header>
      <span>{text.arrivalTitle}</span>
      {computed && <span className="gamedata-chip gamedata-chip--estimate">{text.estimate}</span>}
      <small>{text.spawnAt(clock(spawnSeconds ?? 0))}</small>
    </header>
    <table className="gamedata-arrival__table">
      <thead><tr><th scope="col">{text.laneLabel}</th><th scope="col">{text.radiant}</th><th scope="col">{text.dire}</th></tr></thead>
      <tbody>{LANES.map(id => <tr key={id} data-selected={id === lane ? "true" : undefined}>
        <th scope="row">{text.lanes[id]}</th>{cell(arrivals[id].radiant)}{cell(arrivals[id].dire)}
      </tr>)}</tbody>
    </table>
    {reason && <UnknownReason>{text.arrivalReasons[reason]}</UnknownReason>}
    {computed?.speed != null && <small>{text.arrivalComputed(computed.speed)}</small>}
    {observed && <small>{text.arrivalObserved}</small>}
    {clash && <small>{text.clashNote}</small>}
    <small>{text.arrivalNote}</small>
  </div>;
}
