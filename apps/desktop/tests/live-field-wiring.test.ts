import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithOxc } from "vite";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const requireFromApp = createRequire(import.meta.url);
const layout = await import("../src/live/liveFieldLayout.ts");
const phaseModel = await import("../src/live/idleBoardModel.ts");
const geometry = await import("../src/live/secondMonitorLayout.ts");

async function loadCenteredLiveField() {
  const path = fileURLToPath(new URL("../src/deck/Deck.tsx", import.meta.url));
  const source = readFileSync(path, "utf8")
    .replace(/^import "\.\/deck\.css";\s*$/gm, "")
    .replace(/function useFieldBox<T extends HTMLElement>\(\) \{[\s\S]*?\n\}/,
      "function useFieldBox() { return { ref: { current: null }, box: globalThis.__centeredFieldTestBox }; }");
  const transformed = await transformWithOxc(source, path, {
    lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false },
  });
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_match, bindings: string, specifier: string) => {
      const props = bindings.split(",").map(value => value.trim()).filter(Boolean).map(value => {
        const [imported, local] = value.split(/\s+as\s+/);
        return local ? `${imported}: ${local}` : imported;
      }).join(", ");
      return `const { ${props} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/\bexport\s+(function|const)\s+(\w+)/g, "$1 $2")
    + "\nmodule.exports = { CenteredLiveField };";
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} as Record<string, unknown> };
  wrapped(mod.exports, (specifier: string) => {
    if (specifier === "../live/idleBoardModel") return phaseModel;
    if (specifier === "../live/liveFieldLayout") return layout;
    if (specifier === "../live/secondMonitorLayout") return geometry;
    if (specifier === "./copy") return { deckCopy: () => ({ ownHero: "Own hero", latestResult: "Latest result" }) };
    if (specifier === "../live/secondMonitorCards") return {
      cardCopy: () => ({ radiant: "Radiant", dire: "Dire", you: "You" }),
      ownDraftSlot: () => null,
      ownHeroCard: () => ({ key: "own", slot: 0, side: "own" }),
    };
    if (specifier === "../live/SecondMonitorDeck") return {
      orderBySlot: (cards: { slot: number | null; key: string }[]) => [...cards].sort((a, b) => (a.slot ?? 99) - (b.slot ?? 99)),
    };
    if (specifier === "../live/HeroCard") return {
      OwnHeroCard: ({ own }: { own: { heroId: string | null } }) => React.createElement("li", { "data-testid": "live-hero-card-own", "data-hero": own.heroId ?? "unknown" }),
      CompactHeroCards: ({ cards, fieldDirection, renderOwn }: {
        cards: { key: string; slot: number | null; side: string }[]; fieldDirection?: string;
        renderOwn?: (card: { key: string; slot: number | null; side: string }) => React.ReactNode;
      }) => React.createElement("ul", { className: `lhc-list lhc-list-field lhc-list-field-${fieldDirection}` }, cards.map(card =>
        card.side === "own" && renderOwn
          ? React.createElement(React.Fragment, { key: card.key }, renderOwn(card))
          : React.createElement("li", { key: card.key, "data-testid": `live-hero-card-${card.key}` }))),
      PostGameFinalCards: () => React.createElement("ul", { "data-testid": "postgame-cards" }),
    };
    if (specifier === "../live/MinimapPanel") return { MinimapPanel: () => React.createElement("div", { "data-testid": "minimap" }) };
    if (specifier === "../live/IdleBoardContainer") return { IdleBoardContainer: () => React.createElement("div", { "data-testid": "idle-board" }) };
    if (specifier === "../draft/DraftDeckPanel") return { DraftDeckPanel: () => React.createElement("div", { "data-testid": "draft-deck" }) };
    if (specifier === "./DraftBarStrip") return { DraftBarStrip: () => React.createElement("div", { "data-testid": "draft-bar" }) };
    if (specifier === "../live/PostGameSummary") return { PostGameSummary: () => React.createElement("div", { "data-testid": "postgame-summary" }) };
    if (specifier === "../live/ScoreboardHeader") return { ScoreboardHeader: () => React.createElement("div", { "data-testid": "scoreboard" }) };
    if (specifier === "../overview/overviewClient") return { overviewClient: { matchHistory: async () => ({}) } };
    if (specifier === "../overview/overviewModel") return { parseMatchHistory: () => null };
    if (specifier === "../live/postGameSummaryModel") return {
      frozenRosterSlots: () => [],
      postGameSummaryModel: () => ({ heroHeader: { heroId: null }, frozenCards: [] }),
    };
    if (specifier === "../packs/recapModel") return { loadMatchRecap: async () => null };
    if (specifier === "../lab/labReportHook") return { isLabBundle: () => false, reportLabSnapshot: () => {} };
    if (specifier === "@tauri-apps/api/core") return { invoke: async () => null };
    if (specifier === "@tauri-apps/api/event") return { listen: async () => () => {} };
    if (specifier.startsWith(".") || specifier.startsWith("../")) return {};
    return requireFromApp(specifier);
  }, mod);
  return mod.exports.CenteredLiveField as React.ComponentType<Record<string, unknown>>;
}

const CenteredLiveField = await loadCenteredLiveField();

function renderField(box: { width: number; height: number }, phase: string) {
  (globalThis as typeof globalThis & { __centeredFieldTestBox?: { width: number; height: number } }).__centeredFieldTestBox = box;
  const cards = (prefix: string, count: number) => Array.from({ length: count }, (_, index) => ({
    key: `${prefix}-${index + 1}`, slot: index + 1, side: prefix === "ally" ? "ally" : "enemy",
  }));
  const html = renderToStaticMarkup(React.createElement(CenteredLiveField, {
    locale: "en", status: { session: { phase, session_epoch: 7 } }, snapshot: null, hostLost: false,
    steamStatus: null, matchEnded: false, state: { state: "ready" },
    own: { heroId: null, hpPercent: null, manaPercent: null, ageMs: null },
    loadout: { abilities: { stale: true, tiles: null, ageMs: null } }, stale: false,
    draftBar: {}, roster: { epoch: null, slots: Array(10).fill(null) }, ownTeam: "radiant", ownSlot: null,
    allyCards: cards("ally", 4), enemyCards: cards("enemy", 5), onOpenReplay: () => {},
  }));
  return html;
}

test("idle is selected before the ten-card size check", () => {
  const deck = read("../src/deck/Deck.tsx");
  const idle = deck.indexOf("liveFieldKind({ phase, hostLost, showPostGame, summaryClosed }) === \"idle\"");
  const tooSmall = deck.indexOf("layout.mode === \"too_small\"");
  assert.ok(idle >= 0 && tooSmall >= 0 && idle < tooSmall, "Idle Board branch must precede the too-small return");
  const html = renderField({ width: 300, height: 200 }, "none");
  assert.match(html, /data-layout="idle"/);
  assert.match(html, /data-testid="idle-board"/);
  assert.doesNotMatch(html, /Window too small/);
});

test("the live field uses the side arrangement and renders ten hero-card slots at 864 by 914", () => {
  const html = renderField({ width: 864, height: 914 }, "live");
  assert.match(html, /class="deck-centered-host"[^>]*data-layout="field"[^>]*data-arrangement="side"/);
  assert.equal((html.match(/data-testid="live-hero-card-[^"]+"/g) ?? []).length, 10);
});

test("the live field renders both team lists in row direction at 332 by 602", () => {
  const html = renderField({ width: 332, height: 602 }, "live");
  assert.match(html, /data-arrangement="rows"/);
  assert.equal((html.match(/lhc-list-field-row/g) ?? []).length, 2);
  assert.equal((html.match(/--field-card-w:63px;--field-card-h:101px/g) ?? []).length, 2);
});

test("post-game keeps the centeredLiveLayout path", () => {
  const deck = read("../src/deck/Deck.tsx");
  assert.match(deck, /postGameField[\s\S]*?centeredLiveLayout\(field\.box\)/);
  const centered = read("../src/live/secondMonitorLayout.ts");
  assert.match(centered, /export function centeredLiveLayout\(/);
});

test("draft chooses the draft centre and renders its centre content in the new field layout", () => {
  const deck = read("../src/deck/Deck.tsx");
  assert.match(deck, /liveFieldLayout\(\{ \.\.\.field\.box, centre: draft \? "draft" : "map" \}\)/);
  const html = renderField({ width: 864, height: 914 }, "draft");
  assert.match(html, /data-layout="field"/);
  assert.match(html, /data-testid="draft-deck"/);
});

test("reduced-card popover closes on layout, phase, roster, Escape or outside changes and restores its opener", () => {
  const deck = read("../src/deck/Deck.tsx");
  const popover = read("../src/live/HeroCardPopover.tsx");
  assert.match(deck, /useState<\{ key: string; anchor: Rect \} \| null>/);
  assert.match(deck, /getBoundingClientRect\(\)/);
  assert.match(deck, /popoverRect\(popoverToShow\.anchor, field\.box\)/);
  assert.match(deck, /HeroCardPopover[\s\S]*?cardFit\(POPOVER_SIZE\)/);
  assert.match(deck, /const layoutSignature =[\s\S]*?phase[\s\S]*?JSON\.stringify\(layout\)/);
  assert.match(deck, /activeCardKeys[\s\S]*?popover\.key/);
  assert.match(deck, /anchor\.focus\(\)/);
  assert.match(popover, /event\.key === "Escape"/);
  assert.match(popover, /shouldCloseHeroCardPopoverOnPointerDown/);
  assert.match(popover, /previousFocus\?\.isConnected\) previousFocus\.focus\(\)/);
});
