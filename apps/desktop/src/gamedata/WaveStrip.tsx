import { useRef, type KeyboardEvent, type ReactNode } from "react";
import type { GAME_DATA_COPY, Locale } from "../copy";
import type { LaneWaveCard } from "./gameDataViewModel.mjs";
import { CreepPortrait, type CreepKind } from "./CreepPortrait";
import { NeedsCheckMark } from "./NeedsCheck";
import { clock } from "./TimeControl";

type Text = typeof GAME_DATA_COPY[Locale];

function goldRange(min: number | null, max: number | null, text: Text): string {
  return min === null || max === null ? text.unknown : `${Math.round(min)}–${Math.round(max)}`;
}

function Slot({ kind, count, unitId, dataAvailable, text, marker = false }: {
  kind: CreepKind; count: number | null; unitId: string | null; dataAvailable: boolean; text: Text; marker?: boolean;
}) {
  const empty = count === 0;
  return <span className="gamedata-wave-slot" data-empty={empty ? "true" : undefined} data-marker={marker && !empty ? "true" : undefined}
    aria-hidden={empty ? "true" : undefined}>
    <CreepPortrait unitId={unitId} kind={kind} dataAvailable={dataAvailable} size="sm" text={text} />
    <b>×{count ?? text.unknown}</b>
  </span>;
}

/** Eleven wave cards in one row: a tablist with roving tabindex; the detail is the tabpanel. */
export function WaveStrip<A>({ cards, selected, onSelect, onShift, unitIds, dataAvailable, text, renderArrival }: {
  cards: Array<LaneWaveCard<A>>;
  selected: number;
  onSelect: (wave: number) => void;
  onShift: (delta: number) => void;
  unitIds: Record<"melee" | "ranged" | "flagbearer" | "siege", string | null>;
  dataAvailable: boolean;
  text: Text;
  renderArrival?: (card: LaneWaveCard<A>) => ReactNode;
}) {
  const refs = useRef<Record<number, HTMLButtonElement | null>>({});
  const focus = (wave: number) => window.requestAnimationFrame(() => refs.current[wave]?.focus());

  function onKey(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    const last = cards.length - 1;
    let target: number | null = null;
    if (event.key === "ArrowRight") {
      if (index === last) { event.preventDefault(); onShift(1); focus(cards[last]!.number + 1); return; }
      target = index + 1;
    } else if (event.key === "ArrowLeft") {
      if (index === 0) { event.preventDefault(); onShift(-1); focus(cards[0]!.number - 1); return; }
      target = index - 1;
    } else if (event.key === "Home") target = 0;
    else if (event.key === "End") target = last;
    if (target === null) return;
    event.preventDefault();
    const wave = cards[target]!.number;
    onSelect(wave);
    refs.current[wave]?.focus();
  }

  return <div className="gamedata-wave-strip" role="tablist" aria-label={text.selectWave}>
    {cards.map((card, index) => {
      const isSelected = card.number === selected;
      const c = card.composition;
      return <button key={card.number} type="button" role="tab" id={`gamedata-wave-${card.number}`} aria-controls="gamedata-wave-detail"
        aria-selected={isSelected} tabIndex={isSelected ? 0 : -1} className="gamedata-wave-card"
        aria-label={text.waveCardLabel(card.number, clock(card.spawnSeconds ?? 0))}
        ref={element => { refs.current[card.number] = element; }}
        onClick={() => onSelect(card.number)} onKeyDown={event => onKey(event, index)}>
        <span className="gamedata-wave-card__head"><strong>{text.wave} {card.number}</strong><small>{clock(card.spawnSeconds ?? 0)}</small></span>
        <span className="gamedata-wave-card__slots">
          <Slot kind="melee" count={c?.melee ?? null} unitId={unitIds.melee} dataAvailable={dataAvailable} text={text} />
          <Slot kind="ranged" count={c?.ranged ?? null} unitId={unitIds.ranged} dataAvailable={dataAvailable} text={text} />
          <Slot kind="flagbearer" count={c?.flagbearer ?? null} unitId={unitIds.flagbearer} dataAvailable={dataAvailable} text={text} marker />
          <Slot kind="siege" count={c?.siege ?? null} unitId={unitIds.siege} dataAvailable={dataAvailable} text={text} marker />
        </span>
        <span className="gamedata-wave-card__row"><span>{text.cardGold}</span><b>{goldRange(card.gold.min, card.gold.max, text)}</b></span>
        <span className="gamedata-wave-card__row"><span>{text.cardXp}</span><b>{card.xp === null ? text.unknown : Math.round(card.xp)}{card.needsCheck && <> <NeedsCheckMark text={text} compact /></>}</b></span>
        {renderArrival?.(card)}
      </button>;
    })}
  </div>;
}
