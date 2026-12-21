import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

interface Mirror {
  schema: string;
  tsFile: string;
  tsType: string;
}

const MIRRORS: readonly Mirror[] = [
  { schema: "audio-outcome.schema.json", tsFile: "../src/history.ts", tsType: "AudioOutcomeRecordV11" },
  { schema: "own-snapshot.schema.json", tsFile: "../src/types.ts", tsType: "OwnSnapshot" },
  { schema: "replay-bundle.schema.json", tsFile: "../src/replay/matchBundle.ts", tsType: "MatchBundle" },
  { schema: "runtime-status.schema.json", tsFile: "../src/types.ts", tsType: "RuntimeStatus" },
];

const UNCOVERED: readonly { schema: string; reason: string }[] = [
  { schema: "cloud-context.schema.json", reason: "No frontend type declares the cloud context envelope." },
  { schema: "entitlement-snapshot.schema.json", reason: "No frontend type declares the deferred entitlement snapshot." },
  { schema: "event-catalog.schema.json", reason: "Event-map renderer models are normalized views, not the catalog envelope." },
  { schema: "event.schema.json", reason: "The frontend consumes audio outcomes and has no generic event-envelope type." },
  { schema: "evidence.schema.json", reason: "Evidence receipts are test/governance artifacts, not frontend data types." },
  { schema: "game-data-manifest.schema.json", reason: "The native host reads the signed manifest; no renderer type declares it." },
  { schema: "live-frame.schema.json", reason: "The live UI composes read models and has no full live-frame envelope type." },
  { schema: "loadout.schema.json", reason: "PackLoadout is the nested payload and omits schema_version; PackLoadoutState is a different response." },
  { schema: "match-digest.schema.json", reason: "Analytics uses derived replay models, not the full match-digest envelope." },
  { schema: "media-install-request.schema.json", reason: "InstallRequestInput holds caller inputs; buildInstallRequest adds the contract fields and defaults." },
  { schema: "media-install-result.schema.json", reason: "InstallResult is normalized parser output; parseInstallResult validates then drops schema_version." },
  { schema: "media-manifest.schema.json", reason: "PackageSummary and MediaPackSummaryV1 are summary records, not the manifest envelope." },
  { schema: "news-feed.schema.json", reason: "No renderer type declares the updated_at/posts feed envelope." },
  { schema: "peer-abilities.schema.json", reason: "No frontend type declares the peer abilities consent/source-age envelope." },
  { schema: "peer-sample.schema.json", reason: "PeerVitals is a card projection, not the peer-sample wire object." },
  { schema: "peer-sync.schema.json", reason: "No frontend type declares the peer synchronization envelope." },
  { schema: "replay-engine.schema.json", reason: "The replay engine contract is host-side and has no frontend mirror." },
  { schema: "settings-patch.schema.json", reason: "The locale patch is built inline; no named type mirrors the complete request." },
  { schema: "user-settings.schema.json", reason: "UserSettingsView contains only revision and locale, not the full settings object." },
];

// There are no spelling differences in the selected mirrors: their JSON keys
// and TypeScript fields are all written in the same snake_case form.
const ALIASES: readonly { schema: string; schemaField: string; tsField: string; reason: string }[] = [];

// These are convenience values derived from replay-bundle contents for rendering.
const TS_ONLY: Readonly<Record<string, readonly { field: string; reason: string }[]>> = {
  "replay-bundle.schema.json": [
    { field: "patch", reason: "Derived from match metadata for the replay UI." },
    { field: "gameMode", reason: "Derived from match metadata for the replay UI." },
    { field: "durationS", reason: "Derived from match metadata for the replay UI." },
    { field: "calibration", reason: "Derived from manifest map data for map rendering." },
    { field: "mapSize", reason: "Derived from manifest map data for map rendering." },
    { field: "mapImage", reason: "Derived from manifest map data for map rendering." },
  ],
};

interface Drift {
  missingSchemaProperties: string[];
  optionalRequiredProperties: string[];
  extraTsFields: string[];
}

// No structural drift exists in the covered mirrors at this revision. If a
// known discrepancy is later recorded, its exact paths belong in this table;
// equality below makes either growth or an unreviewed fix fail the test.
const KNOWN_DRIFT: Readonly<Record<string, Drift>> = {};

interface TsField {
  optional: boolean;
}

interface TsShape {
  fields: Map<string, TsField>;
  parents: string[];
}

function topLevelFields(body: string): Map<string, TsField> {
  const fields = new Map<string, TsField>();
  let braces = 0;
  let brackets = 0;
  let parentheses = 0;
  let angles = 0;
  let mode: "code" | "line" | "block" | "single" | "double" | "template" = "code";
  let memberStart = 0;

  for (let index = 0; index <= body.length; index += 1) {
    const char = body[index];
    const atEnd = index === body.length;
    const separator = atEnd || ((char === "\n" || char === ";" || char === ",")
      && braces === 0 && brackets === 0 && parentheses === 0 && angles === 0);

    if (separator) {
      const member = body.slice(memberStart, index)
        .replace(/^(?:\s|\/\*[\s\S]*?\*\/|\/\/[^\n]*(?:\n|$))*/, "");
      const property = /^(?:readonly\s+)?([A-Za-z_$][\w$]*)(\?)?\s*:/.exec(member);
      if (property) fields.set(property[1]!, { optional: property[2] === "?" });
      memberStart = index + 1;
      if (atEnd) break;
      if (mode === "line") mode = "code";
    }

    const next = body[index + 1];
    if (mode === "line") continue;
    if (mode === "block") {
      if (char === "*" && next === "/") { mode = "code"; index += 1; }
      continue;
    }
    if (mode === "single" || mode === "double" || mode === "template") {
      if (char === "\\") { index += 1; continue; }
      if ((mode === "single" && char === "'") || (mode === "double" && char === '"')
        || (mode === "template" && char === "`")) mode = "code";
      continue;
    }

    if (char === "/" && next === "/") { mode = "line"; index += 1; continue; }
    if (char === "/" && next === "*") { mode = "block"; index += 1; continue; }
    if (char === "'") { mode = "single"; continue; }
    if (char === '"') { mode = "double"; continue; }
    if (char === "`") { mode = "template"; continue; }
    if (char === "{") braces += 1;
    if (char === "}") braces -= 1;
    if (char === "[") brackets += 1;
    if (char === "]") brackets -= 1;
    if (char === "(") parentheses += 1;
    if (char === ")") parentheses -= 1;
    if (char === "<") angles += 1;
    if (char === ">" && angles > 0) angles -= 1;
  }

  return fields;
}

function closingBrace(source: string, openIndex: number): number {
  let depth = 0;
  let mode: "code" | "line" | "block" | "single" | "double" | "template" = "code";

  for (let index = openIndex; index < source.length; index += 1) {
    const char = source[index]!;
    const next = source[index + 1];

    if (mode === "line") {
      if (char === "\n") mode = "code";
      continue;
    }
    if (mode === "block") {
      if (char === "*" && next === "/") { mode = "code"; index += 1; }
      continue;
    }
    if (mode === "single" || mode === "double" || mode === "template") {
      if (char === "\\") { index += 1; continue; }
      if ((mode === "single" && char === "'") || (mode === "double" && char === '"')
        || (mode === "template" && char === "`")) mode = "code";
      continue;
    }

    if (char === "/" && next === "/") { mode = "line"; index += 1; continue; }
    if (char === "/" && next === "*") { mode = "block"; index += 1; continue; }
    if (char === "'") { mode = "single"; continue; }
    if (char === '"') { mode = "double"; continue; }
    if (char === "`") { mode = "template"; continue; }
    if (char === "{") depth += 1;
    if (char === "}") {
      depth -= 1;
      if (depth === 0) return index;
    }
  }

  throw new Error("Unclosed TypeScript object type");
}

// This deliberately small parser reads only named interfaces and object type
// aliases. It records properties at the outer brace depth, ignores nested
// object members, and follows simple local interface `extends` clauses.
function parseTsShape(source: string, typeName: string, resolving = new Set<string>()): TsShape {
  assert.ok(!resolving.has(typeName), `cyclic TypeScript interface inheritance at ${typeName}`);
  const escapedName = typeName.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const interfaceMatch = new RegExp(
    `(?:^|\\n)\\s*(?:export\\s+)?interface\\s+${escapedName}\\b([^\\{]*)\\{`,
    "m",
  ).exec(source);
  const aliasMatch = interfaceMatch ? null : new RegExp(
    `(?:^|\\n)\\s*(?:export\\s+)?type\\s+${escapedName}\\b(?:\\s*<[^>\\n]*>)?\\s*=\\s*\\{`,
    "m",
  ).exec(source);
  const declaration = interfaceMatch ?? aliasMatch;
  assert.ok(declaration, `could not find TypeScript interface/type ${typeName}`);

  const openIndex = declaration.index + declaration[0].lastIndexOf("{");
  const closeIndex = closingBrace(source, openIndex);
  const body = source.slice(openIndex + 1, closeIndex);
  const fields = topLevelFields(body);

  const header = interfaceMatch?.[1] ?? "";
  const extendsText = /\bextends\s+(.+)$/.exec(header)?.[1];
  const parents = extendsText
    ? extendsText.split(",").map(parent => parent.trim().replace(/<.*$/, ""))
    : [];
  const nextResolving = new Set(resolving).add(typeName);
  for (const parent of parents) {
    for (const [name, field] of parseTsShape(source, parent, nextResolving).fields) fields.set(name, field);
  }
  return { fields, parents };
}

function schemaUrl(schema: string): URL {
  return new URL(`../../../contracts/${schema}`, import.meta.url);
}

test("frontend contract mirrors and uncovered schemas stay explicit", () => {
  const actualSchemas = readdirSync(new URL("../../../contracts/", import.meta.url))
    .filter(name => name.endsWith(".schema.json"))
    .sort();
  const declaredSchemas = [...MIRRORS.map(row => row.schema), ...UNCOVERED.map(row => row.schema)];

  assert.equal(new Set(declaredSchemas).size, declaredSchemas.length, "a schema must be listed exactly once");
  assert.deepEqual(declaredSchemas.sort(), actualSchemas);
  for (const row of UNCOVERED) assert.ok(row.reason.trim().length > 0, `${row.schema} needs an uncovered reason`);

  assert.ok(Object.keys(KNOWN_DRIFT).every(schema => MIRRORS.some(row => row.schema === schema)),
    "known drift must belong to a covered schema");
  assert.ok(Object.keys(TS_ONLY).every(schema => MIRRORS.some(row => row.schema === schema)),
    "TS_ONLY entries must belong to a covered schema");

  for (const mirror of MIRRORS) {
    const schema = JSON.parse(readFileSync(schemaUrl(mirror.schema), "utf8")) as {
      properties?: Record<string, unknown>;
      required?: string[];
    };
    assert.ok(schema.properties && typeof schema.properties === "object", `${mirror.schema} needs top-level properties`);
    const source = readFileSync(new URL(mirror.tsFile, import.meta.url), "utf8");
    const tsFields = parseTsShape(source, mirror.tsType).fields;
    const schemaFields = Object.keys(schema.properties);
    const requiredFields = new Set(schema.required ?? []);
    const aliases = ALIASES.filter(alias => alias.schema === mirror.schema);
    const schemaToTs = new Map(aliases.map(alias => [alias.schemaField, alias.tsField]));
    const tsToSchema = new Map(aliases.map(alias => [alias.tsField, alias.schemaField]));

    for (const alias of aliases) {
      assert.ok(schemaFields.includes(alias.schemaField), `${mirror.schema}: alias source ${alias.schemaField} must exist`);
      assert.ok(tsFields.has(alias.tsField), `${mirror.schema}: alias target ${alias.tsField} must exist`);
      assert.ok(alias.reason.trim().length > 0, `${mirror.schema}: aliases need a reason`);
    }

    const tsOnly = TS_ONLY[mirror.schema] ?? [];
    for (const item of tsOnly) {
      assert.ok(tsFields.has(item.field), `${mirror.schema}: TS_ONLY field ${item.field} must exist in ${mirror.tsType}`);
      assert.ok(!schemaFields.includes(item.field), `${mirror.schema}: TS_ONLY field ${item.field} cannot be a schema property`);
      assert.ok(item.reason.trim().length > 0, `${mirror.schema}: TS_ONLY field ${item.field} needs a reason`);
    }

    const missingSchemaProperties = schemaFields
      .filter(field => !tsFields.has(schemaToTs.get(field) ?? field))
      .sort();
    const optionalRequiredProperties = [...requiredFields]
      .filter(field => tsFields.get(schemaToTs.get(field) ?? field)?.optional)
      .sort();
    const extraTsFields = [...tsFields.keys()]
      .filter(field => !tsToSchema.has(field) && !schemaFields.includes(field) && !tsOnly.some(item => item.field === field))
      .sort();
    const actualDrift: Drift = { missingSchemaProperties, optionalRequiredProperties, extraTsFields };
    const noDrift: Drift = { missingSchemaProperties: [], optionalRequiredProperties: [], extraTsFields: [] };

    assert.deepEqual(actualDrift, KNOWN_DRIFT[mirror.schema] ?? noDrift, `${mirror.schema} (${mirror.tsType}) drift changed`);
  }
});
