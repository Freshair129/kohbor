import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

// Structural guards for the Live Idle Board slice (DEC-LIVE-IDLE-BOARD-20261216). These read source text: they prove
// what the code is wired to do, not how it looks. Layout, scrolling and fonts need a native check (NOT_RUN).

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const deck = read("../src/deck/Deck.tsx");
const idleCss = read("../src/live/idleBoard.css").replace(/\/\*[\s\S]*?\*\//g, "");
const board = read("../src/live/IdleBoard.tsx");
const model = read("../src/live/idleBoardModel.ts");

test("Deck stops reopening the post-game summary when the phase is none", () => {
  // The old rule: canReopen = phase === "none" || (...). The host record still persists, but only an explicit click reopens it.
  assert.doesNotMatch(deck, /canReopen\s*=\s*phase\s*===\s*"none"/);
  assert.doesNotMatch(deck, /phase\s*===\s*"none"\s*&&\s*replayEpochMatches\s*\)/, "none no longer shows the summary by itself");
  assert.match(deck, /idleOpen/, "a deliberate open from the idle card is tracked");
});

test("Deck picks the layout from the pure selector and keeps the second-monitor branch first", () => {
  assert.match(deck, /liveFieldKind\(/);
  assert.match(deck, /import \{[^}]*liveFieldKind[^}]*\} from "\.\.\/live\/idleBoardModel"/);
  assert.match(deck, /import \{ IdleBoardContainer \} from "\.\.\/live\/IdleBoardContainer"/);
  const second = deck.indexOf("if (inMatch && secondMonitor) return");
  const centred = deck.indexOf("return <CenteredLiveField");
  assert.ok(second > 0 && centred > second, "second-monitor mode still returns before the centred field");
});

test("the ten-card field, draft column and post-game summary stay wired exactly as before", () => {
  for (const needle of [
    "<PostGameFinalCards cards={summary.frozenCards.filter(card => card.team === \"radiant\")}",
    "<PostGameFinalCards cards={summary.frozenCards.filter(card => card.team === \"dire\")}",
    "<CompactHeroCards cards={radiantCards}",
    "<CompactHeroCards cards={direCards}",
    "<DraftBarStrip frame={draftBar} locale={locale} />",
    "<DraftDeckPanel visible />",
    "<MinimapPanel locale={locale} layout=\"field\"",
    "<PostGameSummary summary={summary}",
    "data-draft-column=\"true\"",
  ]) assert.ok(deck.includes(needle), `unchanged: ${needle}`);
  assert.match(deck, /data-layout="too_small"/, "the window-too-small state is unchanged");
});

test("the idle board is mounted only through the idle branch, not inside the field regions", () => {
  const idleAt = deck.indexOf("<IdleBoardContainer");
  assert.ok(idleAt > 0);
  const fieldAt = deck.indexOf('data-draft-column="true"');
  assert.ok(fieldAt > 0 && fieldAt > idleAt, "idle branch returns before the field markup");
  assert.doesNotMatch(deck, /<PregameDashboard/, "the old pre-game dashboard is no longer rendered on Live");
});

test("idle board CSS never scrolls and keeps text at or above 12px", () => {
  assert.doesNotMatch(idleCss, /overflow(?:-y|-x)?:\s*(?:auto|scroll)/);
  for (const match of idleCss.matchAll(/font-size:\s*(\d+(?:\.\d+)?)px/g)) {
    assert.ok(Number(match[1]) >= 12, `font-size ${match[1]}px is below 12px`);
  }
  assert.match(idleCss, /\.idle-primary[^{]*\{[^}]*min-height:\s*44px/);
  assert.match(idleCss, /\.idle-primary:focus-visible/);
  assert.match(idleCss, /prefers-reduced-motion:\s*reduce/);
  assert.match(idleCss, /@media\s*\(max-width:\s*900px\)/);
  assert.match(idleCss, /\.idle-card-stale[^{]*\{[^}]*dashed/);
});

test("the slice adds no network, storage, timer or dependency", () => {
  for (const [name, source] of [["IdleBoard.tsx", board], ["idleBoardModel.ts", model]] as const) {
    assert.doesNotMatch(source, /\bfetch\(|XMLHttpRequest|localStorage|sessionStorage|setTimeout|setInterval|invoke\(/, name);
  }
  const pkg = JSON.parse(read("../package.json"));
  assert.deepEqual(Object.keys(pkg.dependencies).sort(), ["@tauri-apps/api", "react", "react-dom"]);
});

test("the headline never repeats header status: the board has no status chip row", () => {
  assert.doesNotMatch(board, /StartDotaBar|steam-service-chips|<Chip/);
});

test("Deck passes a closed summary to the layout selector", () => {
  assert.match(deck, /const summaryClosed = postGame !== null && postGame\.dismissed/);
  assert.match(deck, /liveFieldKind\(\{ phase, hostLost, showPostGame, summaryClosed \}\)/);
});
