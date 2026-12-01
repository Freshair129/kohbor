import type { GAME_DATA_COPY, JUNGLE_MAP_COPY, Locale } from "../copy";
import type { JungleCamp, JungleData } from "./gameDataModel.mjs";
import { campCode, campOverviewByZone } from "./gameDataViewModel.mjs";
import { clock } from "./TimeControl";

type Text = typeof GAME_DATA_COPY[Locale];

function gold(value: number | null | undefined, text: Text): string {
  return value === null || value === undefined ? text.unknown : String(Math.round(value));
}

/** No-selection view of the Camps tab: zones with their totals, each listing its camps. A keyboard equivalent of the map. */
export function CampOverview({ camps, jungleData, timeSeconds, onSelect, text, mapText }: {
  camps: JungleCamp[]; jungleData: JungleData; timeSeconds: number; onSelect: (id: number) => void;
  text: Text; mapText: typeof JUNGLE_MAP_COPY[Locale];
}) {
  const zones = campOverviewByZone(camps, jungleData, timeSeconds);
  const reasons = mapText.reasons as Record<string, string>;
  return <div className="gamedata-overview">
    <h2>{text.overviewTitle(clock(timeSeconds))}</h2>
    <p className="gamedata-overview__hint">{text.overviewHint}</p>
    <div className="gamedata-overview__sides">
      {(["radiant", "dire"] as const).map(side => <section key={side} className="gamedata-overview__side" data-side={side} aria-label={text.jungleSide[side]}>
        <h3>{text.jungleSide[side]}</h3>
        {zones.filter(zone => zone.side === side).map(zone => <div className="gamedata-overview__zone" key={zone.zone}>
          <header>
            <strong>{text.zoneHeading(zone.zone, zone.camps.length)}</strong>
            <b>≈ {gold(zone.total?.mean, text)} <small>({gold(zone.total?.min, text)}–{gold(zone.total?.max, text)})</small></b>
          </header>
          {zone.total?.reason && <p className="gamedata-unknown-reason">{reasons[zone.total.reason] ?? mapText.unknownReason}</p>}
          <ul>{zone.camps.map(({ camp, gold: campGold }) => <li key={camp.id}>
            <button type="button" className="gamedata-overview__camp" onClick={() => onSelect(camp.id)}>
              <span>{text.campTitle(campCode(camp), mapText[camp.size])}</span><b>≈ {gold(campGold.mean, text)}</b>
            </button>
          </li>)}</ul>
        </div>)}
      </section>)}
    </div>
  </div>;
}
