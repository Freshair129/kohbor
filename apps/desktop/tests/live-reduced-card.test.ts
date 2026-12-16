import assert from "node:assert/strict";
import { createRequire, registerHooks } from "node:module";
import { runInThisContext } from "node:vm";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithOxc } from "vite";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { parseOwnSnapshot } from "../src/ownSnapshot.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { deriveOwnHeroViewModel } from "../src/deck/ownHeroModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { deriveLoadoutViewModel } from "../src/deck/loadoutModel.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { allyHeroCard } from "../src/live/secondMonitorCards.ts";
// @ts-ignore Node's built-in TypeScript loader requires the explicit source extension.
import { cardFit } from "../src/live/liveFieldLayout.ts";

type ReducedKeyEvent = { key: string; currentTarget: HTMLElement; preventDefault: () => void };
interface HeroCardModule {
  CompactHeroCards: React.ComponentType<Record<string, unknown>>;
  CompactHeroCardItem: React.ComponentType<Record<string, unknown>>;
  OwnHeroCard: React.ComponentType<Record<string, unknown>>;
  handleReducedCardKeyDown: (event: ReducedKeyEvent, onOpen: (anchor: HTMLElement) => void) => void;
  openReducedHeroCard: (anchor: HTMLElement, onOpen: (anchor: HTMLElement) => void) => void;
}
interface PopoverModule {
  HeroCardPopover: React.ComponentType<{ rect: { x: number; y: number; w: number; h: number }; label: string; onClose: () => void; children: React.ReactNode }>;
  handleHeroCardPopoverKeyDown: (event: { key: string }, onClose: () => void) => void;
  shouldCloseHeroCardPopoverOnPointerDown: (popover: Pick<HTMLElement, "contains">, target: EventTarget | null) => boolean;
  handleHeroCardPopoverRectChange: (previous: { x: number; y: number; w: number; h: number }, next: { x: number; y: number; w: number; h: number }, onClose: () => void) => void;
}

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith("./") || specifier.startsWith("../")) && !/\.(?:[cm]?js|ts|tsx|mts|cts|json)$/.test(specifier)) {
      try { return nextResolve(`${specifier}.ts`, context); } catch { /* Try Node's normal resolver. */ }
    }
    return nextResolve(specifier, context);
  },
});

async function loadTsx(relative: string, exportsList: string[], mocks: Record<string, unknown> = {}) {
  const path = fileURLToPath(new URL(relative, import.meta.url));
  const requireFromSource = createRequire(path);
  const source = readFileSync(path, "utf8").replace(/^import "\.\/[\w-]+\.css";\s*$/gm, "");
  const transformed = await transformWithOxc(source, path, { lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false } });
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_m, bindings: string, specifier: string) => {
      const props = bindings.split(",").map((binding) => binding.trim()).filter(Boolean).map((binding) => {
        const [imported, local] = binding.split(/\s+as\s+/);
        return local ? `${imported}: ${local}` : imported;
      }).join(", ");
      return `const { ${props} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/^import\s+([\w$]+)\s+from\s+["']([^"']+)["'];?\s*/gm,
      (_m, local: string, specifier: string) => `const ${local} = require(${JSON.stringify(specifier)});\n`)
    .replace(/\bexport\s+(function|const)\s+(\w+)/g, "$1 $2")
    + `\nmodule.exports = { ${exportsList.join(", ")} };`;
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} as Record<string, unknown> };
  wrapped(mod.exports, (specifier: string) => mocks[specifier] ?? requireFromSource(specifier), mod);
  return mod.exports;
}

const portraitStub = { HeroPortrait: () => React.createElement("span", { className: "hero-portrait" }) };
const ownLoadoutStub = { GsiSetupHint: () => null };
const iconResolverStub = { dotaIcon: () => null };
const statIconStub = { statIconUrl: () => null };
const heroCard = await loadTsx("../src/live/HeroCard.tsx", [
  "CompactHeroCards", "CompactHeroCardItem", "OwnHeroCard", "handleReducedCardKeyDown", "openReducedHeroCard",
], {
  "../deck/HeroPortrait": portraitStub,
  "../deck/OwnLoadout": ownLoadoutStub,
  "./dotaIconSet": iconResolverStub,
  "./statIcons/assets": statIconStub,
}) as unknown as HeroCardModule;
const popoverPath = new URL("../src/live/HeroCardPopover.tsx", import.meta.url);
const popoverModule = existsSync(fileURLToPath(popoverPath))
  ? await loadTsx("../src/live/HeroCardPopover.tsx", ["HeroCardPopover", "handleHeroCardPopoverKeyDown", "shouldCloseHeroCardPopoverOnPointerDown", "handleHeroCardPopoverRectChange"])
  : {};
const { HeroCardPopover, handleHeroCardPopoverKeyDown, shouldCloseHeroCardPopoverOnPointerDown, handleHeroCardPopoverRectChange } = popoverModule as unknown as PopoverModule;

const fixture = () => JSON.parse(readFileSync(new URL("../../../fixtures/own-fresh-at-boundary.json", import.meta.url), "utf8"));
const field = (value: unknown) => ({ value, availability: "fresh" });
const item = (slot: string, name: string | null, changes = {}) => ({ slot, name, cooldown: null, charges: null, can_cast: true, passive: false, ...changes });
const ability = (slot: number, name: string, changes = {}) =>
  ({ slot, name, level: 1, cooldown: 0, ultimate: false, can_cast: true, passive: false, active: true, ...changes });

function ownInputs() {
  const snapshotData = fixture();
  Object.assign(snapshotData.own.fields, {
    hero_id: field("npc_dota_hero_lion"), gold: field(12345), kills: field(4), deaths: field(2), assists: field(9),
    last_hits: field(87), denies: field(6), gpm: field(412), xpm: field(520),
    items: field([
      item("inventory0", "item_blink"), item("inventory1", null), item("inventory2", "item_magic_wand"),
      item("inventory3", "item_boots"), item("inventory4", null), item("inventory5", null),
      item("backpack0", "item_ward_observer"), item("backpack1", null), item("backpack2", null),
      item("teleport", "item_tpscroll"), item("neutral", "item_arcane_ring"),
    ]),
    abilities: field([
      ability(0, "lion_impale", { level: 3 }), ability(1, "lion_voodoo", { level: 2 }),
      ability(2, "lion_mana_drain", { level: 1 }), ability(3, "lion_finger_of_death", { level: 2, ultimate: true }),
    ]),
  });
  const snapshot = parseOwnSnapshot(snapshotData);
  assert.ok(snapshot);
  return {
    own: deriveOwnHeroViewModel(snapshot),
    loadout: deriveLoadoutViewModel(snapshot, false),
  };
}

const own = ownInputs();
const teamCard = allyHeroCard("A1", 1, "npc_dota_hero_axe", null, null);
const fullFit = cardFit({ w: 320, h: 170 });
assert.ok(fullFit);

function renderCompact(patch: Record<string, unknown> = {}) {
  return renderToStaticMarkup(React.createElement(heroCard.CompactHeroCards, {
    cards: [teamCard], locale: "en", label: "Allies", fieldCard: true, ...patch,
  }));
}

function renderOwnCard(patch: Record<string, unknown> = {}) {
  return renderToStaticMarkup(React.createElement(heroCard.OwnHeroCard, {
    locale: "en", ...own, slot: 0, stale: false, ageMs: 0, hasLatestResult: false,
    headingId: "own-card-heading", headingLabel: { title: "Live hero", latestResult: "Latest" },
    fieldCard: true, ...patch,
  }));
}

const textNodes = (html: string) => [...html.matchAll(/>([^<>]+)</g)].map(match => match[1]!.trim()).filter(Boolean);

test("fit absent and full keep CompactHeroCards and OwnHeroCard markup identical", () => {
  assert.equal(renderCompact({ fit: undefined }), renderCompact({ fit: fullFit }));
  assert.equal(renderOwnCard({ fit: undefined }), renderOwnCard({ fit: fullFit }));
  assert.doesNotMatch(renderCompact({ fit: fullFit }), /role="button"|data-card-form/);
  assert.doesNotMatch(renderOwnCard({ fit: fullFit }), /role="button"|data-card-form/);
});

test("the existing own-card renderer call stays unchanged for absent/full fit and receives reduced fit wiring", () => {
  const ownTeamCard = { ...teamCard, key: "own", side: "own" as const };
  const renderCounts: number[] = [];
  let receivedFit: unknown;
  let receivedOpen: unknown;
  const onOpenCard = () => {};
  const renderOwn = (...args: unknown[]) => {
    renderCounts.push(args.length);
    receivedFit = args[1];
    receivedOpen = args[2];
    return React.createElement("li", null, "own card");
  };
  const render = (fit?: unknown) => renderToStaticMarkup(React.createElement(heroCard.CompactHeroCards, {
    cards: [ownTeamCard], locale: "en", label: "Allies", fieldCard: true, fit, onOpenCard, renderOwn,
  }));
  const absent = render(undefined);
  const full = render(fullFit);
  assert.equal(absent, full);
  assert.deepEqual(renderCounts, [1, 1]);
  const row = cardFit({ w: 150, h: 93 });
  const reduced = render(row);
  assert.equal(reduced, absent);
  assert.deepEqual(renderCounts, [1, 1, 3]);
  assert.equal(receivedFit, row);
  assert.equal(receivedOpen, onOpenCard);
});

test("a 150 by 93 row fit hides economy, abilities and stats on the shared card", () => {
  const fit = cardFit({ w: 150, h: 93 });
  assert.deepEqual(fit, { form: "row", show: ["mana", "kda", "name", "items"], rank: 4 });
  const html = renderCompact({ fit });
  assert.match(html, /data-card-form="row"/);
  assert.match(html, /data-card-hide="econ abilities stats"/);
  assert.match(html, /tabindex="0"/);
  assert.match(html, /role="button"/);
  assert.match(html, /aria-haspopup="dialog"/);
  assert.match(html, /aria-label="Our team: Axe/);
  assert.match(html, /class="[^"]*lhc-field-card[^"]*is-unknown|class="[^"]*lhc-field-card[^"]*is-ally/);
  const fullText = textNodes(renderCompact({ fit: fullFit }));
  for (const text of textNodes(html)) assert.ok(fullText.includes(text), `reduced card added text that the full card does not show: ${text}`);
});

test("tile and portrait fits keep the original card root and hide only excluded sections", () => {
  const tileFit = cardFit({ w: 120, h: 98 });
  const portraitFit = cardFit({ w: 48, h: 52 });
  assert.equal(tileFit?.form, "tile");
  assert.equal(portraitFit?.form, "portrait");
  const tile = renderCompact({ fit: tileFit });
  const portrait = renderCompact({ cards: [allyHeroCard("A1", null, null, null, null)], fit: portraitFit });
  assert.match(tile, /data-card-form="tile"/);
  assert.match(tile, /data-card-hide="econ items abilities stats"/);
  assert.match(portrait, /data-card-form="portrait"/);
  assert.match(portrait, /data-card-hide="mana kda name econ items abilities stats"/);
  assert.match(portrait, /class="[^"]*is-unknown/);
  assert.equal((portrait.match(/<li\b/g) ?? []).length, 1, "reduction keeps one hero card, not a second card");
});

test("own reduced card stays highlighted and its You chip belongs to the economy section", () => {
  const fit = cardFit({ w: 150, h: 93 });
  const html = renderOwnCard({ fit, youLabel: "You" });
  assert.match(html, /class="[^"]*lhc-field-own[^"]*"/);
  assert.match(html, /data-card-form="row"/);
  assert.match(html, /data-card-hide="econ abilities stats"/);
  assert.match(html, /class="lhc-you-chip"/);
});

test("Enter and Space open the reduced card with its card element and prevent default", () => {
  assert.equal(typeof heroCard.handleReducedCardKeyDown, "function");
  for (const key of ["Enter", " "]) {
    const anchor = { focus() {} } as HTMLElement;
    let prevented = false;
    let opened: HTMLElement | null = null;
    heroCard.handleReducedCardKeyDown({ key, currentTarget: anchor, preventDefault: () => { prevented = true; } }, (element: HTMLElement) => { opened = element; });
    assert.equal(prevented, true, `${key} should not scroll the page`);
    assert.equal(opened, anchor);
  }
  const source = readFileSync(new URL("../src/live/HeroCard.tsx", import.meta.url), "utf8");
  assert.match(source, /onClick=\{reduced && onOpen \?/);
  assert.match(source, /onKeyDown=\{reduced && onOpen \?/);
});

test("the same card activation helper handles click, and ignored keys do nothing", () => {
  assert.equal(typeof heroCard.openReducedHeroCard, "function");
  assert.equal(typeof heroCard.handleReducedCardKeyDown, "function");
  const anchor = { focus() {} } as HTMLElement;
  let opened: HTMLElement | null = null;
  heroCard.openReducedHeroCard(anchor, (element: HTMLElement) => { opened = element; });
  assert.equal(opened, anchor);
  let prevented = false;
  heroCard.handleReducedCardKeyDown({ key: "Escape", currentTarget: anchor, preventDefault: () => { prevented = true; } }, () => assert.fail("ignored key opened the card"));
  assert.equal(prevented, false);
});

test("the popover renders an accessible dialog at the supplied rect", () => {
  assert.equal(typeof HeroCardPopover, "function");
  const html = renderToStaticMarkup(React.createElement(HeroCardPopover, {
    rect: { x: 12, y: 20, w: 320, h: 170 }, label: "Lina hero card", onClose() {},
  } as Parameters<typeof HeroCardPopover>[0], React.createElement("span", null, "full card")));
  assert.match(html, /role="dialog"/);
  assert.match(html, /aria-label="Lina hero card"/);
  assert.match(html, /left:12px/);
  assert.match(html, /top:20px/);
  assert.match(html, /width:320px/);
  assert.match(html, /height:170px/);
  assert.match(html, /tabindex="-1"/);
  assert.match(html, />full card</);
});

test("popover Escape and outside pointer-down close it while inside pointer-down stays open", () => {
  assert.equal(typeof handleHeroCardPopoverKeyDown, "function");
  assert.equal(typeof shouldCloseHeroCardPopoverOnPointerDown, "function");
  assert.equal(typeof handleHeroCardPopoverRectChange, "function");
  let closed = 0;
  handleHeroCardPopoverKeyDown({ key: "Escape" }, () => { closed++; });
  handleHeroCardPopoverKeyDown({ key: "Enter" }, () => { closed++; });
  assert.equal(closed, 1);
  handleHeroCardPopoverRectChange({ x: 4, y: 4, w: 320, h: 170 }, { x: 4, y: 4, w: 320, h: 170 }, () => { closed++; });
  assert.equal(closed, 1);
  handleHeroCardPopoverRectChange({ x: 4, y: 4, w: 320, h: 170 }, { x: 8, y: 4, w: 320, h: 170 }, () => { closed++; });
  assert.equal(closed, 2);
  const popover = { contains: (target: Node) => target === inside } as unknown as HTMLElement;
  const inside = {} as Node;
  const outside = {} as Node;
  assert.equal(shouldCloseHeroCardPopoverOnPointerDown(popover, inside), false);
  assert.equal(shouldCloseHeroCardPopoverOnPointerDown(popover, outside), true);
  assert.equal(shouldCloseHeroCardPopoverOnPointerDown(popover, null), true);
  const source = readFileSync(new URL("../src/live/HeroCardPopover.tsx", import.meta.url), "utf8");
  assert.match(source, /dialog\?\.focus\(\)/);
  assert.match(source, /document\.addEventListener\("keydown"/);
  assert.match(source, /document\.addEventListener\("pointerdown"/);
  assert.match(source, /previousFocus\.focus\(\)/);
});

test("reduced-form styles hide every excluded section and keep the 12 px text floor", () => {
  const css = readFileSync(new URL("../src/live/heroCard.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  for (const section of ["mana", "kda", "name", "econ", "items", "abilities", "stats"]) {
    const rule = new RegExp(String.raw`\[data-card-hide~="${section}"\][^{}]*\{[^{}]*display:\s*none`, "s");
    assert.match(css, rule, `${section} has a hide rule`);
  }
  for (const [, body] of css.matchAll(/([^{}]*\[data-card-form[^{}]*)\{([^{}]*)\}/gs)) {
    for (const [, size] of body.matchAll(/font-size:\s*([\d.]+)px/g)) assert.ok(Number(size) >= 12, `font-size ${size}px is below the floor`);
  }
  assert.match(css, /\.lhc-field-card\[data-card-form="tile"\][^{}]*\{[^{}]*grid-template-columns:\s*minmax\(0,\s*1fr\)/s);
  assert.match(css, /\.lhc-field-card\[data-card-form\]\s*\{[^}]*width:\s*100%[^}]*height:\s*100%/s);
  assert.match(css, /\.lhc-field-card\.lhc-field-own\.is-own-compact\[data-card-form\]\s*\{[^}]*height:\s*100%/s);
  assert.match(css, /\.lhc-field-card\[data-card-form="portrait"\]\s+\.lhc-bar\.is-hp\s*\{[^{}]*height:\s*3px/s);
  assert.match(css, /\.lhc-popover\s*\{[^}]*border:\s*1px solid var\(--line-strong\)/s);
  assert.match(css, /\.lhc-popover\s*\{[^}]*background:\s*var\(--surface\)/s);
});

test("portrait and tile media fill their portrait box while the portrait form stays inside the card", () => {
  const css = readFileSync(new URL("../src/live/heroCard.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.match(css, /\.lhc-field-card\[data-card-form="portrait"\]\s*\{[^}]*box-sizing:\s*border-box/s);
  assert.match(css, /\.lhc-field-card\[data-card-form="portrait"\]\s*\{[^}]*overflow:\s*hidden/s);
  assert.match(css, /\.lhc-field-card\[data-card-form="portrait"\]\s+\.lhc-pt\s*\{[^}]*inset:\s*0[^}]*width:\s*100%[^}]*height:\s*100%/s);
  assert.match(css, /\.lhc-field-card:is\(\[data-card-form="portrait"\],\s*\[data-card-form="tile"\]\)\s+\.lhc-pt\s*>\s*\.lhc-portrait\s*\{[^}]*position:\s*absolute[^}]*inset:\s*0[^}]*width:\s*100%[^}]*height:\s*100%/s);
  assert.match(css, /\.lhc-field-card:is\(\[data-card-form="portrait"\],\s*\[data-card-form="tile"\]\)\s+\.lhc-pt\s*>\s*\.lhc-portrait\s+img\s*\{[^}]*position:\s*absolute[^}]*inset:\s*0[^}]*width:\s*100%[^}]*height:\s*100%[^}]*object-fit:\s*cover[^}]*object-position:\s*center top/s);
  assert.doesNotMatch(css, /\.lhc-field-card:is\(\[data-card-form="portrait"\],\s*\[data-card-form="tile"\]\)[^{}]*\.lhc-portrait\s+img\s*\{[^}]*aspect-ratio:/s);
  assert.match(css, /\.lhc-field-card:is\(\[data-card-form="portrait"\],\s*\[data-card-form="tile"\]\)\s+\.lhc-pt\s*>\s*\.lhc-portrait\s*>\s*\.hero-portrait\s*\{[^}]*width:\s*100%[^}]*height:\s*100%[^}]*aspect-ratio:\s*auto/s);
  assert.match(css, /\.lhc-field-card\[data-card-form="portrait"\]\s+\.lhc-lv\s*\{[^}]*right:\s*0[^}]*bottom:\s*0/s);
});

test("row form caps the portrait and leaves spare card height empty", () => {
  const css = readFileSync(new URL("../src/live/heroCard.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.match(css, /\.lhc-field-card\[data-card-form="row"\]\s*\{[^}]*align-content:\s*start/s);
  assert.match(css, /\.lhc-field-card\[data-card-form="row"\]\s+\.lhc-pt\s*\{[^}]*max-width:\s*44px[^}]*max-height:\s*44px/s);
  assert.doesNotMatch(css, /\.lhc-field-card\[data-card-form="row"\]\s*\{[^}]*align-content:\s*stretch/s);
  assert.match(css, /\.lhc-field-card\[data-card-form="tile"\]\s+\.lhc-pt\s*\{[^}]*width:\s*100%[^}]*height:\s*auto[^}]*max-width:\s*100%[^}]*max-height:\s*100%[^}]*aspect-ratio:\s*1/s);
});

test("only centered full own cards override compact height-to-content sizing", () => {
  const css = readFileSync(new URL("../src/live/heroCard.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.match(css, /\.deck-field-team\s*>\s*\.lhc-list-field\s*>\s*\.lhc-field-card\.lhc-field-own\.is-own-compact:not\(\[data-card-form\]\)\s*\{[^}]*height:\s*100%[^}]*align-self:\s*stretch/s);
});

