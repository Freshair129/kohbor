// Kohbor game dataset adapter: pure functions that turn the dataset's numbers bundle (in git) and its
// text + images bundle (Tauri resources, optional) into the unit shape the Game Data pages render.
// Every value keeps its dataset status: known | needs_check | derived | assumed | unknown.

const UNIT_FIELDS = [
  "level", "hp", "mana", "armor", "magic_resist", "damage_min", "damage_max", "attack_rate", "attack_range",
  "move_speed", "vision_day", "vision_night", "bounty_gold_min", "bounty_gold_max", "bounty_xp",
];
const PREFIXES = ["npc_dota_neutral_", "npc_dota_"];

function finite(value) {
  return typeof value === "number" && Number.isFinite(value);
}

function record(value) {
  return value && typeof value === "object" && !Array.isArray(value) ? value : null;
}

export function datasetBuild(numbers) {
  return finite(numbers?.build) ? numbers.build : null;
}

/** The dataset's unit id for a rules or game id: exact, with an npc prefix added, or by alias. */
export function datasetUnitId(numbers, id) {
  const units = record(numbers?.units);
  if (!units || typeof id !== "string") return null;
  if (units[id]) return id;
  for (const prefix of PREFIXES) if (units[`${prefix}${id}`]) return `${prefix}${id}`;
  for (const [unitId, unit] of Object.entries(units)) {
    if (Array.isArray(unit?.aliases) && unit.aliases.includes(id)) return unitId;
  }
  return null;
}

function fieldStatus(field) {
  if (!record(field)) return { status: "unknown", reason: "NOT_IN_DATASET", source: null, alt: [] };
  return {
    status: typeof field.st === "string" ? field.st : "unknown",
    reason: typeof field.reason === "string" ? field.reason : null,
    source: typeof field.src === "string" ? field.src : null,
    alt: Array.isArray(field.alt) ? field.alt.map(alt => ({ value: alt?.v ?? null, source: alt?.src ?? null, note: alt?.note ?? null })) : [],
  };
}

function textValue(entry, locale) {
  const value = record(entry)?.[locale];
  return record(value) && value.st !== "unknown" && typeof value.v === "string" && value.v.trim() ? value.v : null;
}

function stripMarkup(value) {
  return value.replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]*>/g, "");
}

/** Substitutes %token% from the ability's numbers; an unresolved token shows the unknown dash. Markup becomes plain text. */
export function renderAbilityText(raw, values, unknown = "—") {
  if (typeof raw !== "string") return null;
  const substituted = raw.replace(/%([A-Za-z0-9_]+)%/g, (_, key) => {
    const numbers = record(values)?.[key]?.v;
    return Array.isArray(numbers) && numbers.length && numbers.every(finite) ? numbers.join(" / ") : unknown;
  }).replace(/%%/g, "%");
  return stripMarkup(substituted);
}

function abilityLabel(label) {
  if (typeof label !== "string") return null;
  const trimmed = label.trim().replace(/:$/, "");
  return trimmed.startsWith("%") ? `${trimmed.slice(1)} (%)` : trimmed;
}

/** One ability in the card shape: name, description, notes and per-level values, with text in the chosen locale. */
export function datasetAbility(numbers, text, abilityId, locale) {
  const numeric = record(numbers?.abilities?.[abilityId]);
  const words = record(text?.abilities?.[abilityId]);
  const values = record(numeric?.values) ?? {};
  const pick = entry => textValue(entry, locale) ?? textValue(entry, locale === "th" ? "en" : "th");
  const description = pick(words?.description);
  return {
    id: abilityId,
    name: pick(words?.name),
    description: description === null ? null : renderAbilityText(description, values),
    notes: (Array.isArray(words?.notes) ? words.notes : []).map(note => pick(note)).filter(note => note !== null).map(note => renderAbilityText(note, values)),
    values: Object.entries(values)
      .filter(([key]) => !key.startsWith("Ability"))
      .map(([key, value]) => ({
        key,
        label: abilityLabel(pick(words?.labels?.[key])),
        per_level: Array.isArray(value?.v) ? value.v.filter(finite) : [],
      })),
    text_locale: description === null ? null : textValue(words?.description, locale) ? locale : locale === "th" ? "en" : "th",
  };
}

/**
 * A unit from the dataset: values, per-field status, abilities (numbers) and, when the text bundle is present,
 * Thai and English names and ability text. `null` when the dataset has no such unit.
 */
export function datasetUnit(numbers, text, id, locale = "th") {
  const unitId = datasetUnitId(numbers, id);
  if (!unitId) return null;
  const unit = numbers.units[unitId];
  const fields = record(unit?.fields) ?? {};
  const values = {};
  const status = {};
  for (const key of UNIT_FIELDS) {
    const field = fields[key];
    values[key] = record(field) && finite(field.v) && field.st !== "unknown" ? field.v : null;
    status[key] = fieldStatus(field);
  }
  const words = record(text?.units?.[unitId]);
  const abilityIds = (Array.isArray(unit?.abilities) ? unit.abilities : [])
    .filter(abilityId => abilityId !== "neutral_upgrade" && record(numbers?.abilities?.[abilityId]));
  return {
    ...values,
    dataset_id: unitId,
    name_th: textValue(words?.name, "th"),
    name_en: textValue(words?.name, "en"),
    abilities: abilityIds.map(abilityId => datasetAbility(numbers, text, abilityId, locale)),
    abilities_by_locale: Object.fromEntries(["th", "en"].map(code => [code, abilityIds.map(abilityId => datasetAbility(numbers, text, abilityId, code))])),
    field_status: status,
  };
}

/** Relative image path of a unit's landscape portrait in the text + images bundle, or null. */
export function datasetPortraitPath(text, unitId) {
  const image = record(text?.images?.[unitId])?.portrait_landscape;
  return record(image) && image.st === "known" && typeof image.v === "string" ? image.v : null;
}

/**
 * Lane paths from the dataset in the rules-file shape used by laneWaveArrivalSeconds:
 * { top: { radiant, dire, clash }, ... } with length_to_river, observed_travel_s and a reason.
 */
export function datasetLanePaths(numbers) {
  const lanes = record(numbers?.lane_paths);
  if (!lanes) return null;
  const value = field => record(field) && finite(field.v) && field.st !== "unknown" ? field.v : null;
  const out = { reference_point: typeof lanes.reference_point === "string" ? lanes.reference_point : null };
  for (const lane of ["top", "mid", "bot"]) {
    const entry = record(lanes[lane]);
    if (!entry) continue;
    const sides = {};
    const clashes = [];
    for (const side of ["radiant", "dire"]) {
      const path = record(entry[side]) ?? {};
      const clash = value(path.clash_after_spawn_s);
      if (clash !== null) clashes.push(clash);
      sides[side] = {
        length_to_river: value(path.length_to_river),
        observed_travel_s: value(path.observed_travel_s),
        reason: typeof path.observed_travel_s?.reason === "string" ? path.observed_travel_s.reason.toLowerCase() : null,
        status: path.length_to_river?.st ?? null,
      };
    }
    out[lane] = { ...sides, clash: { observed_s: clashes.length ? Math.min(...clashes) : null, reason: clashes.length ? null : "not_sourced" } };
  }
  return out;
}

/** The rules file with its lane paths replaced by the dataset's, when the dataset has them. */
export function rulesWithDatasetLanePaths(rules, numbers) {
  const paths = datasetLanePaths(numbers);
  if (!paths || !rules?.lane) return rules;
  return { ...rules, lane: { ...rules.lane, paths: { ...(rules.lane.paths ?? {}), ...paths } } };
}
