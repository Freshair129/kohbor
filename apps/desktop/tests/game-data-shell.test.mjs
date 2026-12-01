import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { GAME_DATA_COPY, JUNGLE_MAP_COPY } from "../src/copy.ts";

const source = path => readFileSync(new URL(path, import.meta.url), "utf8");

test("Game Data keeps one session snapshot and persists the last subview safely", () => {
  const page = source("../src/gamedata/GameDataPage.tsx");
  assert.match(page, /gameDataUnitIds\(RULES\)/);
  assert.match(page, /mergeGameData\(snapshot, RULES, NUMBERS \? \{ numbers: NUMBERS, text: datasetText \} : null\)/);
  assert.match(page, /invoke<string \| null>\("gamedata_text", \{ build: DATASET_BUILD \}\)/);
  assert.match(page, /invoke<GameDataSnapshot>\("game_data_snapshot", \{ unit_ids: UNIT_IDS \}\)/);
  assert.match(page, /let sessionSnapshot: Promise/);
  assert.match(page, /kohbor\.gamedata\.subnav\.v1/);
  assert.match(page, /try \{ window\.localStorage\.setItem/);
});

test("Game Data UI renders untrusted game strings as text and has explicit source states", () => {
  const ui = [
    "../src/gamedata/CreepCard.tsx",
    "../src/gamedata/CreepPanel.tsx",
    "../src/gamedata/JunglePage.tsx",
    "../src/gamedata/LanePage.tsx",
  ].map(source).join("\n");
  const page = source("../src/gamedata/GameDataPage.tsx") + source("../src/gamedata/GameSourceChip.tsx");
  assert.doesNotMatch(ui, /dangerouslySetInnerHTML/);
  assert.match(ui, /ability\.description/);
  // The dataset is primary: Game Data never shows the "no install" state (UI-025).
  for (const file of readdirSync(new URL("../src/gamedata/", import.meta.url)).filter(name => name.endsWith(".tsx"))) {
    assert.doesNotMatch(source(`../src/gamedata/${file}`), /text\.noInstall/, file);
  }
  assert.match(page, /text\.textMissing/);
  assert.match(page, /text\.buildMismatch/);
  assert.match(source("../src/gamedata/CreepPortrait.tsx"), /text\.noPortrait/);
  assert.match(ui, /text\.unknownReason/);
});

test("Analytics removes its Jungle tab and replay detail contains the schema-gated section", () => {
  const analytics = source("../src/analytics/AnalyticsPage.tsx");
  const detail = source("../src/replay/ReplayJungleSection.tsx");
  assert.doesNotMatch(analytics, /analytics-tab-jungle|JungleMapTab/);
  assert.match(detail, /replayJungleSectionVisible\(bundle\)/);
  assert.match(detail, /observedCampGold/);
  assert.match(detail, /ownJungleRoute/);
});

test("Game Data has one toolbar, shared time and a real tab list", () => {
  const page = source("../src/gamedata/GameDataPage.tsx");
  assert.doesNotMatch(page, /<h2>/);
  assert.match(page, /const \[timeSeconds, setTimeSeconds\] = useState/);
  assert.match(page, /role="toolbar"/);
  assert.match(page, /aria-controls="gamedata-subpage"/);
  assert.match(page, /tabIndex=\{subnav === id \? 0 : -1\}/);
  assert.match(page, /ArrowRight/);
  assert.equal((page.match(/role="tabpanel"/g) ?? []).length, 1);
  for (const file of ["JunglePage.tsx", "LanePage.tsx"]) {
    const ui = source(`../src/gamedata/${file}`);
    assert.doesNotMatch(ui, /useState\(600\)|useState\(0\)/, `${file} must not own the time`);
    assert.doesNotMatch(ui, /role="tabpanel" aria-label=\{(text|gameText)\.(jungle|lane)\}/, `${file} must not declare a second module tabpanel`);
  }
});

test("Game Data model files carry no Thai literals", () => {
  for (const file of ["gameDataModel.mjs", "gameDataViewModel.mjs"]) {
    assert.doesNotMatch(source(`../src/gamedata/${file}`), /[฀-๿]/, file);
  }
});

function sameShape(left, right, path) {
  assert.equal(typeof left, typeof right, path);
  if (left && typeof left === "object") {
    assert.deepEqual(Object.keys(left).sort(), Object.keys(right).sort(), path);
    for (const key of Object.keys(left)) sameShape(left[key], right[key], `${path}.${key}`);
  }
}

test("every Game Data copy key exists in Thai and English", () => {
  sameShape(GAME_DATA_COPY.th, GAME_DATA_COPY.en, "GAME_DATA_COPY");
  sameShape(JUNGLE_MAP_COPY.th, JUNGLE_MAP_COPY.en, "JUNGLE_MAP_COPY");
});

test("Lane wave strip is a tablist of eleven cards and the detail is its tabpanel", () => {
  const page = source("../src/gamedata/LanePage.tsx");
  const strip = source("../src/gamedata/WaveStrip.tsx");
  assert.match(page, /const WAVE_COUNT = 11;/);
  assert.match(strip, /role="tablist"/);
  assert.match(strip, /role="tab"/);
  assert.match(strip, /tabIndex=\{isSelected \? 0 : -1\}/);
  assert.match(strip, /ArrowRight[\s\S]*onShift\(1\)/);
  assert.match(page, /role="tabpanel" aria-labelledby=\{`gamedata-wave-\$\{selectedWave\}`\}/);
  assert.doesNotMatch(page, /LANE_TYPES\.map/, "the twelve stacked creep cards are gone");
  const css = source("../src/gamedata/gameData.css");
  assert.match(css, /\.gamedata-wave-strip \{[^}]*grid-template-columns: repeat\(11,/);
  assert.match(css, /\.gamedata-lane-page \{[^}]*overflow: hidden/);
});

test("Jungle has no floating tooltip and selection never edits the route", () => {
  const dir = new URL("../src/gamedata/", import.meta.url);
  for (const file of readdirSync(dir).filter(name => name.endsWith(".tsx"))) {
    assert.doesNotMatch(source(`../src/gamedata/${file}`), /role="tooltip"/, file);
  }
  const page = source("../src/gamedata/JunglePage.tsx");
  const map = source("../src/gamedata/JungleMap.tsx");
  assert.doesNotMatch(page, /jungleMap\.css/, "the shared replay map CSS is not used by Game Data");
  assert.match(page, /function selectCamp\(id: number\) \{\n    setSelectedCampId\(id\);/);
  assert.doesNotMatch(page.slice(page.indexOf("function selectCamp"), page.indexOf("function addCamp")), /setRouteIds/);
  assert.match(map, /if \(event\.shiftKey\) onAdd\(camp\.id\); else onSelect\(camp\.id\);/);
  assert.match(map, /tabIndex=\{tabStop === camp\.id \? 0 : -1\}/);
  assert.match(map, /nearestCampInDirection/);
  assert.match(source("../src/gamedata/JungleInspector.tsx"), /role="tablist"/);
  assert.doesNotMatch(source("../src/gamedata/CreepPanel.tsx"), /<small>\{id\}<\/small>|role="listitem"/);
});
