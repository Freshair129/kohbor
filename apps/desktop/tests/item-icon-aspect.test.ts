// Source-level guard: item art is 88x64 and must never be cropped or stretched by a size variant.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const strip = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, "");
const heroCss = strip(readFileSync(new URL("../src/live/heroCard.css", import.meta.url), "utf8"));
const liveCss = strip(readFileSync(new URL("../src/live/live.css", import.meta.url), "utf8"));
const RATIO = 88 / 64;

type Rule = { selectors: string[]; props: Map<string, string> };
function rules(css: string): Rule[] {
  const out: Rule[] = [];
  for (const match of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const props = new Map<string, string>();
    for (const decl of match[2].split(";")) {
      const at = decl.indexOf(":");
      if (at > 0) props.set(decl.slice(0, at).trim(), decl.slice(at + 1).trim());
    }
    out.push({ selectors: match[1].split(",").map(item => item.trim().replace(/\s+/g, " ")), props });
  }
  return out;
}
const px = (value: string | undefined) => { const hit = value?.match(/^(\d+(?:\.\d+)?)px$/); return hit ? Number(hit[1]) : null; };
/** A selector styles a main item tile when its last compound is .lhc-ic.is-it (or .rc .ic.it for replay). */
const itemTile = (selector: string) => selector.endsWith('.lhc-ic.is-it') || /\.rc\s+\.ic\.it$/.test(selector);
const itemImg = (selector: string) => /\.lhc-ic\.is-it\s*>\s*img$/.test(selector) || /\.rc\s+\.ic\.it\s*>\s*img$/.test(selector);

/** Effective declarations per item-tile selector, later rules winning, like the cascade for equal specificity. */
function tileDeclarations(): Map<string, Map<string, string>> {
  const merged = new Map<string, Map<string, string>>();
  for (const rule of rules(heroCss)) {
    for (const selector of rule.selectors.filter(itemTile)) {
      const into = merged.get(selector) ?? new Map<string, string>();
      for (const [name, value] of rule.props) into.set(name, value);
      merged.set(selector, into);
    }
  }
  return merged;
}

test("no item tile pairs a fixed height with a stretched width", () => {
  for (const [selector, props] of tileDeclarations()) {
    const height = props.get("height");
    if (!height || height === "auto") continue;
    const width = props.get("width");
    assert.notEqual(width, undefined, `${selector}: fixed height ${height} without its own width stretches to the column`);
    assert.notEqual(width, "auto", `${selector}: fixed height ${height} with auto width stretches to the column`);
    assert.doesNotMatch(width ?? "", /%|fr|stretch|auto/, `${selector}: width ${width} must not follow the column`);
  }
});

test("no item image is cropped with object-fit cover", () => {
  const imgRules = rules(heroCss).filter(rule => rule.selectors.some(itemImg));
  assert.ok(imgRules.length >= 3, "expected item image guards for Live, Live replay-style and Replay cards");
  for (const rule of imgRules) assert.equal(rule.props.get("object-fit"), "contain", rule.selectors.join(", "));
  const postGame = rules(liveCss).find(rule => rule.selectors.includes(".live-postgame-final-card-item img"));
  assert.equal(postGame?.props.get("object-fit"), "contain");
});

test("every fixed item tile size keeps the 88:64 ratio within one pixel", () => {
  let checked = 0;
  for (const [selector, props] of tileDeclarations()) {
    const width = px(props.get("width"));
    const height = px(props.get("height"));
    if (width === null || height === null) continue;
    checked += 1;
    assert.ok(Math.abs(width - height * RATIO) <= 1, `${selector}: ${width}x${height} is off ${RATIO.toFixed(3)}`);
  }
  assert.ok(checked >= 10, `expected to check the item size variants, checked ${checked}`);
});

test("post-game final item wells are 33x24 (88:64 within one pixel) and never crop the art", () => {
  const box = rules(liveCss).find(rule => rule.selectors.includes(".live-postgame-final-card-item"));
  assert.ok(box);
  assert.equal(box!.props.get("flex"), "none");
  assert.equal(box!.props.get("box-sizing"), "border-box");
  assert.equal(box!.props.get("width"), "33px");
  assert.match(box!.props.get("height") ?? "", /^var\(--pg-item-h\)$/);
  assert.ok(Math.abs(33 - 24 * RATIO) <= 1, "33x24 keeps the item art ratio within one pixel");
  const row = rules(liveCss).find(rule => rule.selectors.includes(".live-postgame-final-card-items"));
  assert.equal(row?.props.get("display"), "flex");
  assert.doesNotMatch(row?.props.get("grid-template-columns") ?? "", /fr/);
  const img = rules(liveCss).find(rule => rule.selectors.includes(".live-postgame-final-card-item img"));
  assert.equal(img?.props.get("position"), "absolute");
  assert.equal(img?.props.get("height"), "100%");
});
