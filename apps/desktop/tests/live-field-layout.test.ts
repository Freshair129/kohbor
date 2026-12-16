import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import {
  DRAFT_CENTRE_MIN,
  FIELD_CARD_GAP,
  FIELD_GAP,
  MAP_COMFORT,
  MAP_FLOOR,
  MAP_PANE_CHROME_H,
  MAP_PANE_PAD,
  POPOVER_SIZE,
  STACKED_CARD_MAX_H,
  cardFit,
  liveFieldLayout,
  popoverRect,
} from "../src/live/liveFieldLayout.ts";
import type { Rect } from "../src/live/secondMonitorLayout.ts";

test("cardFit: floors of each form", () => {
  assert.equal(cardFit({ w: 39, h: 200 }), null);
  assert.equal(cardFit({ w: 200, h: 39 }), null);
  assert.deepEqual(cardFit({ w: 48, h: 117 }), { form: "portrait", show: [], rank: 0 });
  assert.deepEqual(cardFit({ w: 63, h: 101 }), { form: "tile", show: ["mana", "kda"], rank: 2 });
  assert.deepEqual(cardFit({ w: 116, h: 100 }), { form: "tile", show: ["mana", "kda", "name"], rank: 2 });
  assert.deepEqual(cardFit({ w: 162, h: 41 }), { form: "row", show: ["name"], rank: 2.5 });
  assert.deepEqual(cardFit({ w: 150, h: 52 }), { form: "row", show: ["mana", "kda", "name"], rank: 3 });
  assert.deepEqual(cardFit({ w: 150, h: 93 }), { form: "row", show: ["mana", "kda", "name", "items"], rank: 4 });
  assert.deepEqual(cardFit({ w: 200, h: 100 }), { form: "row", show: ["mana", "kda", "name", "econ", "items", "abilities"], rank: 5 });
  assert.deepEqual(cardFit({ w: 300, h: 76 }), { form: "row", show: ["mana", "kda", "name", "econ", "items", "abilities"], rank: 5 });
  assert.equal(cardFit({ w: 260, h: 114 })?.form, "full");
  assert.equal(cardFit({ w: 224, h: 156 })?.form, "full");
  assert.equal(cardFit({ w: 224, h: 155 })?.form, "row");
  assert.equal(cardFit({ w: 259, h: 114 })?.form, "row");
});

test("liveFieldLayout: half-screen box keeps full cards beside the map", () => {
  const l = liveFieldLayout({ width: 864, height: 914, centre: "map" });
  assert.equal(l.mode, "field");
  if (l.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([l.arrangement, l.mapSize, l.card, l.fit.form], ["side", 388, { w: 224, h: 179 }, "full"]);
});

test("liveFieldLayout: 800x600 window box uses row cards with items", () => {
  const l = liveFieldLayout({ width: 704, height: 482, centre: "map" });
  if (l.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([l.arrangement, l.mapSize, l.card, l.fit.rank], ["side", 376, { w: 150, h: 93 }, 4]);
});

test("liveFieldLayout: portrait box puts the map on top with two full-card columns", () => {
  const l = liveFieldLayout({ width: 984, height: 1762, centre: "map" });
  if (l.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([l.arrangement, l.mapSize, l.card, l.fit.form, l.cardDirection], ["columns", 972, { w: 488, h: 139 }, "full", "column"]);
});

test("liveFieldLayout: narrow tall box uses one row of tiles per team", () => {
  const l = liveFieldLayout({ width: 332, height: 602, centre: "map" });
  if (l.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([l.arrangement, l.mapSize, l.card, l.fit.form, l.cardDirection], ["rows", 320, { w: 63, h: 101 }, "tile", "row"]);
});

test("liveFieldLayout: below the floor, and for unusable boxes, the result is too_small", () => {
  for (const [width, height] of [[272, 182], [0, 0], [-5, 400], [NaN, 600], [800, Infinity]])
    assert.deepEqual(liveFieldLayout({ width, height, centre: "map" }), { mode: "too_small" });
});

test("liveFieldLayout: draft centre keeps today's shape at the half-screen box", () => {
  const l = liveFieldLayout({ width: 864, height: 914, centre: "draft" });
  if (l.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([l.arrangement, l.centre.w, l.centre.h, l.card], ["side", 400, 914, { w: 224, h: 179 }]);
  assert.deepEqual(liveFieldLayout({ width: 864, height: 419, centre: "draft" }), { mode: "too_small" });
});

test("liveFieldLayout: the floor is a 200 px map beside ten 40 px portraits", () => {
  // Measured Live box of a 480x400 window with the one-row header.
  const l = liveFieldLayout({ width: 316, height: 292, centre: "map" });
  if (l.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([l.arrangement, l.mapSize, l.card, l.fit.form], ["side", 208, { w: 40, h: 55 }, "portrait"]);
});

test("liveFieldLayout: draft puts the richest cards first and caps the centre's claim at 44 %", () => {
  // Measured Live box of a 960x1032 window: full cards, not wider-centre row cards.
  const narrow = liveFieldLayout({ width: 796, height: 924, centre: "draft" });
  if (narrow.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([narrow.centre.w, narrow.card, narrow.fit.form], [332, { w: 224, h: 181 }, "full"]);
  // Measured Live box of a 1920x1040 window: the spare width goes to the cards.
  const wide = liveFieldLayout({ width: 1756, height: 932, centre: "draft" });
  if (wide.mode !== "field") throw new Error("expected field layout");
  assert.deepEqual([wide.centre.w, wide.card, wide.fit.form], [780, { w: 480, h: 183 }, "full"]);
});

const inside = (r: Rect, width: number, height: number) => r.x >= 0 && r.y >= 0 && r.x + r.w <= width && r.y + r.h <= height && r.w > 0 && r.h > 0;
const overlaps = (a: Rect, b: Rect) => Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) > 0 && Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) > 0;

test("liveFieldLayout: over a sweep of boxes every region is inside the box and regions do not overlap", () => {
  let fieldCount = 0;
  for (const centre of ["map", "draft"] as const) {
    for (let width = 300; width <= 2000; width += 37) for (let height = 240; height <= 1900; height += 41) {
      const l = liveFieldLayout({ width, height, centre });
      if (l.mode !== "field") continue;
      fieldCount++;
      const regions = [l.centre, l.radiant, l.dire];
      for (const [index, region] of regions.entries()) {
        assert.ok(inside(region, width, height), `${centre} ${width}x${height}: region ${index} outside ${JSON.stringify(region)}`);
      }
      for (let i = 0; i < regions.length; i++) for (let j = i + 1; j < regions.length; j++) {
        assert.ok(!overlaps(regions[i], regions[j]), `${centre} ${width}x${height}: regions ${i} and ${j} overlap`);
      }
      assert.ok(l.card.w >= 40 && l.card.h >= 40, `${centre} ${width}x${height}: card below floor`);
      assert.deepEqual(cardFit(l.card), l.fit);
      if (centre === "map") assert.ok(l.mapSize >= MAP_FLOOR, `${width}x${height}: map below floor`);
    }
  }
  assert.ok(fieldCount >= 3000, `only ${fieldCount} swept boxes returned field mode`);
});

test("popoverRect: clamps inside the box with a 4 px margin and shrinks in a small box", () => {
  assert.deepEqual(popoverRect({ x: 0, y: 0, w: 63, h: 101 }, { width: 864, height: 914 }), { x: 4, y: 4, w: 320, h: 170 });
  assert.deepEqual(popoverRect({ x: 800, y: 880, w: 60, h: 30 }, { width: 864, height: 914 }), { x: 540, y: 740, w: 320, h: 170 });
  assert.deepEqual(popoverRect({ x: 10, y: 10, w: 40, h: 40 }, { width: 300, height: 150 }), { x: 4, y: 4, w: 292, h: 142 });
});

test("map pane chrome constants match the stylesheet", () => {
  const css = readFileSync(new URL("../src/live/secondMonitor.css", import.meta.url), "utf8");
  assert.match(css, /\.deck-field-map \.live-map-toolbar\s*\{[^}]*height:\s*54px/);
  assert.match(css, /\.deck-field-map\s*>\s*\.live-map-pane\s*\{[^}]*padding:\s*6px/);
  assert.equal(MAP_PANE_CHROME_H, 68);
  assert.equal(MAP_PANE_PAD, 12);
  assert.equal(FIELD_GAP, 8);
  assert.equal(FIELD_CARD_GAP, 4);
  assert.equal(MAP_COMFORT, 320);
  assert.equal(MAP_FLOOR, 200);
  assert.equal(STACKED_CARD_MAX_H, 200);
  assert.deepEqual(DRAFT_CENTRE_MIN, { w: 280, h: 420 });
  assert.deepEqual(POPOVER_SIZE, { w: 320, h: 170 });
});
