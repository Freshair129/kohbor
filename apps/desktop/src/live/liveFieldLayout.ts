import type { Rect } from "./secondMonitorLayout";

export type CardForm = "full" | "row" | "tile" | "portrait";
export type CardSection = "mana" | "kda" | "name" | "econ" | "items" | "abilities" | "stats";
export interface CardFit { form: CardForm; show: readonly CardSection[]; rank: number }
export type FieldArrangement = "side" | "columns" | "rows";
export interface LiveFieldLayout {
  mode: "field";
  arrangement: FieldArrangement;
  centre: Rect;
  radiant: Rect;
  dire: Rect;
  cardDirection: "column" | "row";
  card: { w: number; h: number };
  fit: CardFit;
  mapSize: number;
}
export type LiveFieldLayoutResult = LiveFieldLayout | { mode: "too_small" };

export const FIELD_GAP = 8, FIELD_CARD_GAP = 4, MAP_PANE_PAD = 12, MAP_PANE_CHROME_H = 68;
export const MAP_COMFORT = 320, MAP_FLOOR = 200, STACKED_CARD_MAX_H = 200;
export const DRAFT_CENTRE_MIN = { w: 280, h: 420 } as const;
export const POPOVER_SIZE = { w: 320, h: 170 } as const;

const SIDE_PROBES = [40, 48, 64, 96, 150, 200, 224, 260, 300, 340, 400, 480] as const;
const COLUMN_PROBES = [40, 52, 76, 100, 114, 156] as const;
const ROW_PROBES = [40, 60, 80, 98, 114, 156] as const;

type ScoredLayout = { layout: LiveFieldLayout; score: readonly [number, number, number] };

/** Returns the richest card representation that fits its measured cell. */
export function cardFit(cell: { w: number; h: number }): CardFit | null {
  const w = Math.floor(cell.w);
  const h = Math.floor(cell.h);
  if (w < 40 || h < 40) return null;

  if ((w >= 260 && h >= 114) || (w >= 224 && h >= 156)) {
    return { form: "full", show: ["mana", "kda", "name", "econ", "items", "abilities", "stats"], rank: 6 };
  }

  if (w < 150 && (w < 56 || h < 60)) return { form: "portrait", show: [], rank: 0 };

  if (w < 150) {
    const show: CardSection[] = ["mana"];
    if (h >= 80) show.push("kda");
    if (h >= 98 && w >= 72) show.push("name");
    return { form: "tile", show, rank: h >= 80 ? 2 : 1 };
  }

  if (h < 52) {
    return { form: "row", show: w >= 200 ? ["kda", "name"] : ["name"], rank: 2.5 };
  }

  const show: CardSection[] = ["mana", "kda", "name"];
  if (w >= 200) show.push("econ");
  let rank = 3;
  if (h >= 76) {
    show.push("items");
    rank = 4;
  }
  if ((w >= 300 && h >= 76) || h >= 100) {
    show.push("abilities");
    rank = 5;
  }
  return { form: "row", show, rank };
}

function addCandidate(
  candidates: ScoredLayout[],
  layout: Omit<LiveFieldLayout, "fit">,
  score: readonly [number, number, number],
): void {
  const fit = cardFit(layout.card);
  if (!fit) return;
  candidates.push({ layout: { ...layout, fit }, score });
}

function compareScore(a: readonly [number, number, number], b: readonly [number, number, number]): number {
  for (let i = 0; i < a.length; i++) {
    const left = a[i] ?? 0;
    const right = b[i] ?? 0;
    if (left !== right) return left > right ? 1 : -1;
  }
  return 0;
}

function bestCandidate(candidates: ScoredLayout[]): LiveFieldLayoutResult {
  let best: ScoredLayout | undefined;
  for (const candidate of candidates) {
    if (!best || compareScore(candidate.score, best.score) > 0) best = candidate;
  }
  return best?.layout ?? { mode: "too_small" };
}

/** Chooses the best field arrangement using only the measured Live box. */
export function liveFieldLayout(input: {
  width: number;
  height: number;
  centre: "map" | "draft";
}): LiveFieldLayoutResult {
  const width = Math.floor(input.width);
  const height = Math.floor(input.height);
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
    return { mode: "too_small" };
  }

  const candidates: ScoredLayout[] = [];

  if (input.centre === "draft") {
    if (height < DRAFT_CENTRE_MIN.h) return { mode: "too_small" };
    const cardH = Math.floor((height - 4 * FIELD_CARD_GAP) / 5);
    for (const sideW of SIDE_PROBES) {
      const centreW = width - 2 * sideW - 2 * FIELD_GAP;
      if (centreW < DRAFT_CENTRE_MIN.w) continue;
      const centre: Rect = { x: sideW + FIELD_GAP, y: 0, w: centreW, h: height };
      const radiant: Rect = { x: 0, y: 0, w: sideW, h: height };
      const dire: Rect = { x: sideW + FIELD_GAP + centreW + FIELD_GAP, y: 0, w: sideW, h: height };
      const mapSize = centreW - MAP_PANE_PAD;
      const fit = cardFit({ w: sideW, h: cardH });
      if (!fit) continue;
      candidates.push({
        layout: {
          mode: "field",
          arrangement: "side",
          centre,
          radiant,
          dire,
          cardDirection: "column",
          card: { w: sideW, h: cardH },
          fit,
          mapSize,
        },
        // Cards first, as in the layout this replaces: the draft centre takes what the richest
        // cards leave, counts only up to 44 % of the box, and ties go to the wider cards.
        score: [fit.rank, Math.min(centreW, Math.floor(0.44 * width)), sideW],
      });
    }
    return bestCandidate(candidates);
  }

  for (const sideW of SIDE_PROBES) {
    const mapSize = Math.min(width - 2 * sideW - 2 * FIELD_GAP - MAP_PANE_PAD, height - MAP_PANE_CHROME_H);
    if (mapSize < MAP_FLOOR) continue;
    const centreW = mapSize + MAP_PANE_PAD;
    const teamW = Math.floor((width - centreW - 2 * FIELD_GAP) / 2);
    const cardH = Math.floor((height - 4 * FIELD_CARD_GAP) / 5);
    const radiant: Rect = { x: 0, y: 0, w: teamW, h: height };
    const centre: Rect = { x: teamW + FIELD_GAP, y: 0, w: centreW, h: height };
    const dire: Rect = { x: teamW + 2 * FIELD_GAP + centreW, y: 0, w: teamW, h: height };
    const fit = cardFit({ w: teamW, h: cardH });
    if (!fit) continue;
    candidates.push({
      layout: {
        mode: "field",
        arrangement: "side",
        centre,
        radiant,
        dire,
        cardDirection: "column",
        card: { w: teamW, h: cardH },
        fit,
        mapSize,
      },
      score: [mapSize >= MAP_COMFORT ? 1 : 0, fit.rank, mapSize],
    });
  }

  const columnW = Math.floor((width - FIELD_GAP) / 2);
  for (const probeH of COLUMN_PROBES) {
    const mapSize = Math.min(
      width - MAP_PANE_PAD,
      height - FIELD_GAP - (5 * probeH + 4 * FIELD_CARD_GAP) - MAP_PANE_CHROME_H,
    );
    if (mapSize < MAP_FLOOR) continue;
    const centreH = mapSize + MAP_PANE_CHROME_H;
    const centreW = mapSize + MAP_PANE_PAD;
    const cardH = Math.min(
      STACKED_CARD_MAX_H,
      Math.floor((height - centreH - FIELD_GAP - 4 * FIELD_CARD_GAP) / 5),
    );
    const teamH = 5 * cardH + 4 * FIELD_CARD_GAP;
    const y0 = Math.floor((height - centreH - FIELD_GAP - teamH) / 2);
    const centre: Rect = {
      x: Math.floor((width - centreW) / 2),
      y: y0,
      w: centreW,
      h: centreH,
    };
    const radiant: Rect = { x: 0, y: y0 + centreH + FIELD_GAP, w: columnW, h: teamH };
    const dire: Rect = { x: columnW + FIELD_GAP, y: y0 + centreH + FIELD_GAP, w: columnW, h: teamH };
    addCandidate(candidates, {
      mode: "field",
      arrangement: "columns",
      centre,
      radiant,
      dire,
      cardDirection: "column",
      card: { w: columnW, h: cardH },
      mapSize,
    }, [mapSize >= MAP_COMFORT ? 1 : 0, cardFit({ w: columnW, h: cardH })?.rank ?? -1, mapSize]);
  }

  const rowW = Math.floor((width - 4 * FIELD_CARD_GAP) / 5);
  for (const probeH of ROW_PROBES) {
    const mapSize = Math.min(
      width - MAP_PANE_PAD,
      height - FIELD_GAP - (2 * probeH + FIELD_CARD_GAP) - MAP_PANE_CHROME_H,
    );
    if (mapSize < MAP_FLOOR) continue;
    const centreH = mapSize + MAP_PANE_CHROME_H;
    const centreW = mapSize + MAP_PANE_PAD;
    const cardH = Math.min(
      STACKED_CARD_MAX_H,
      Math.floor((height - centreH - FIELD_GAP - FIELD_CARD_GAP) / 2),
    );
    const y0 = Math.floor((height - centreH - FIELD_GAP - 2 * cardH - FIELD_CARD_GAP) / 2);
    const centre: Rect = {
      x: Math.floor((width - centreW) / 2),
      y: y0,
      w: centreW,
      h: centreH,
    };
    const radiant: Rect = { x: 0, y: y0 + centreH + FIELD_GAP, w: width, h: cardH };
    const dire: Rect = { x: 0, y: radiant.y + cardH + FIELD_CARD_GAP, w: width, h: cardH };
    addCandidate(candidates, {
      mode: "field",
      arrangement: "rows",
      centre,
      radiant,
      dire,
      cardDirection: "row",
      card: { w: rowW, h: cardH },
      mapSize,
    }, [mapSize >= MAP_COMFORT ? 1 : 0, cardFit({ w: rowW, h: cardH })?.rank ?? -1, mapSize]);
  }

  return bestCandidate(candidates);
}

/** Centres a popover on its anchor, then clamps it inside the available box. */
export function popoverRect(anchor: Rect, box: { width: number; height: number }): Rect {
  const width = Math.min(POPOVER_SIZE.w, box.width - 8);
  const height = Math.min(POPOVER_SIZE.h, box.height - 8);
  const x = anchor.x + (anchor.w - width) / 2;
  const y = anchor.y + (anchor.h - height) / 2;
  return {
    x: Math.min(Math.max(x, 4), box.width - width - 4),
    y: Math.min(Math.max(y, 4), box.height - height - 4),
    w: width,
    h: height,
  };
}
