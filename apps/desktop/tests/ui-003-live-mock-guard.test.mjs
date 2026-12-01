// UI-003: production starts with no fixture roster, inventory or hero. Source-level guard that the
// Live mock (src/live/mock.ts) and the dev harness (src/mock/**) are unreachable in a production
// bundle: they are never in the static import graph of the production entry, every dynamic import
// of them sits at a known site behind the import.meta.env.DEV gate, and the modules themselves
// refuse to load outside development. Source/synthetic evidence only; not a bundle inspection.
import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const APP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SRC = path.join(APP, "src");
const rel = file => path.relative(APP, file).split(path.sep).join("/");
const read = file => readFileSync(file, "utf8");

const LIVE_MOCK = "src/live/mock.ts";
const isMockModule = file => file === LIVE_MOCK || file.startsWith("src/mock/");

const EXTENSIONS = ["", ".ts", ".tsx", ".mjs", ".js", "/index.ts", "/index.tsx"];
function resolve(fromFile, specifier) {
  if (!specifier.startsWith(".")) return null; // packages are outside the app's mock surface
  const base = path.resolve(path.dirname(fromFile), specifier.split("?")[0]);
  for (const ext of EXTENSIONS) {
    const candidate = base + ext;
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  throw new Error(`unresolved import ${specifier} in ${rel(fromFile)}`);
}

const stripComments = source => source
  .replace(/\/\*[\s\S]*?\*\//g, "")
  .replace(/(^|[^:"'`\\])\/\/.*$/gm, "$1");

/** Static value imports and re-exports (type-only ones are erased by the compiler). */
function staticImports(source) {
  const out = [];
  const fromClause = /(?:^|[;\n])\s*(import|export)\s+(type\s+)?(?:[\w*{}\s,$]+?\s+from\s+)?["']([^"']+)["']/g;
  for (const match of source.matchAll(fromClause)) {
    if (match[2]) continue;
    out.push(match[3]);
  }
  return out;
}

/** Dynamic import(...) calls with a literal specifier, with their source offset. */
function dynamicImports(source) {
  return [...source.matchAll(/\bimport\(\s*["']([^"']+)["']\s*\)/g)].map(m => ({ specifier: m[1], index: m.index }));
}

/**
 * Production-reachable graph from the entry. Static edges are always followed; dynamic edges are
 * followed too (a lazy chunk ships in the bundle), except edges into a mock module, which are
 * returned separately so their guards can be checked.
 */
function productionGraph(entry) {
  const reachable = new Set();
  const staticMockEdges = [];
  const dynamicMockEdges = [];
  const queue = [entry];
  while (queue.length) {
    const file = queue.pop();
    if (reachable.has(file)) continue;
    reachable.add(file);
    if (!/\.(tsx?|mjs|js)$/.test(file)) continue;
    const source = stripComments(read(file));
    for (const specifier of staticImports(source)) {
      const target = resolve(file, specifier);
      if (!target) continue;
      if (isMockModule(rel(target))) staticMockEdges.push(`${rel(file)} -> ${rel(target)}`);
      queue.push(target);
    }
    for (const { specifier, index } of dynamicImports(source)) {
      const target = resolve(file, specifier);
      if (!target) continue;
      if (isMockModule(rel(target))) dynamicMockEdges.push({ from: rel(file), to: rel(target), source, index });
      else queue.push(target);
    }
  }
  return { reachable, staticMockEdges, dynamicMockEdges };
}

const entryScript = read(path.join(APP, "index.html")).match(/<script[^>]+src="\/([^"]+)"/)[1];
const graph = productionGraph(path.join(APP, entryScript));

test("UI-003 production entry is index.html -> src/main.tsx", () => {
  assert.equal(entryScript, "src/main.tsx");
  assert.ok(graph.reachable.size > 50, "the import graph walk found the application");
});

test("UI-003 no production module statically imports the Live mock or the dev harness", () => {
  assert.deepEqual(graph.staticMockEdges, []);
  const mockFiles = [...graph.reachable].map(rel).filter(isMockModule);
  assert.deepEqual(mockFiles, [], "mock modules reachable without a dynamic, guarded import");
});

test("UI-003 every dynamic import of a mock module is a known DEV-gated site", () => {
  const sites = graph.dynamicMockEdges.map(edge => `${edge.from} -> ${edge.to}`).sort();
  // A new site must be added here deliberately, with its guard checked below.
  assert.deepEqual([...new Set(sites)], [
    "src/live/MinimapPanel.tsx -> src/live/mock.ts",
    "src/live/events.ts -> src/live/mock.ts",
    "src/live/useCaptureConfig.ts -> src/live/mock.ts",
    "src/live/useMinimap.ts -> src/live/mock.ts",
    "src/main.tsx -> src/mock/harness.tsx",
  ]);
  for (const edge of graph.dynamicMockEdges) {
    if (edge.to === LIVE_MOCK) {
      assert.match(edge.source, /import \{ liveMockRequested \} from "\.\/mockMode"/, edge.from);
      const before = edge.source.slice(0, edge.index);
      assert.match(before, /liveMockRequested\(\)/, `${edge.from}: Live mock import precedes its liveMockRequested() gate`);
    } else {
      const statement = edge.source.slice(Math.max(0, edge.index - 200), edge.index);
      assert.match(statement, /import\.meta\.env\.DEV && mockHarnessRequested\s*\?\s*await\s*$/,`${edge.from}: harness import is DEV-gated`);
    }
  }
});

test("UI-003 the Live mock gate is false outside development", () => {
  const mockMode = stripComments(read(path.join(SRC, "live/mockMode.ts")));
  const body = mockMode.match(/export function liveMockRequested\(\): boolean \{\s*([^\n]+)/);
  assert.ok(body, "liveMockRequested exists");
  assert.match(body[1], /^if \(!import\.meta\.env\.DEV\b[^)]*\) return false;$/, "first statement returns false outside DEV");
});

test("UI-003 the Live mock module refuses to load in a production build", () => {
  const mock = stripComments(read(path.join(SRC, "live/mock.ts")));
  const guard = mock.indexOf('if (!import.meta.env.DEV) throw new Error(');
  const firstExport = mock.search(/^export\s/m);
  assert.ok(guard >= 0, "top-level DEV guard present");
  assert.ok(firstExport > guard, "guard runs before any export is defined");
  const beforeGuard = mock.slice(0, guard);
  assert.doesNotMatch(beforeGuard.replace(/^import[^\n]*\n/gm, ""), /\S/, "only imports precede the guard");
});

test("UI-003 the draft fixture commands install only with the DEV harness", () => {
  // src/draft/draftMock.ts is statically bundled; its fixtures are reachable only through this call.
  const main = stripComments(read(path.join(SRC, "main.tsx")));
  const calls = [...main.matchAll(/installDraftMockCommands\(\)/g)];
  assert.equal(calls.length, 1);
  assert.match(main, /if \(mockHarness\) installDraftMockCommands\(\);/);
  assert.match(main, /const mockHarness = import\.meta\.env\.DEV && mockHarnessRequested/);
});
