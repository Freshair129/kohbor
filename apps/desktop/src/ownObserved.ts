// @ts-ignore Explicit extensions support Node's TypeScript loader.
import type { Field, FieldAvailability, OwnObserved } from "./types.ts";

// Bounds mirror contracts/own-snapshot.schema.json 2.3.0 ($defs.observed) and kohbor-gsi/src/observed.rs.
type Check = (value: unknown) => boolean;
const states: readonly FieldAvailability[] = ["fresh", "stale", "unknown", "invalid", "unsupported"];
const object = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === "object" && !Array.isArray(value);
const closed = (input: Record<string, unknown>, keys: readonly string[]) => Object.keys(input).length === keys.length && keys.every(key => Object.hasOwn(input, key));
const int = (min: number, max: number): Check => value => typeof value === "number" && Number.isSafeInteger(value) && value >= min && value <= max;
const nullableInt = (min: number, max: number): Check => value => value === null || int(min, max)(value);
const bool: Check = value => typeof value === "boolean";
const text = (max: number): Check => value => typeof value === "string" && value.length >= 1 && value.length <= max && /^[\x20-\x7e]+$/.test(value);
const oneOf = (...values: string[]): Check => value => typeof value === "string" && values.includes(value);

const buff: Check = value => object(value) && closed(value, ["modifier", "stack_count"])
  && typeof value.modifier === "string" && /^[a-z0-9_]{1,96}$/.test(value.modifier) && int(0, 1000000)(value.stack_count);
const victim: Check = value => object(value) && closed(value, ["victim_id", "count"]) && int(0, 64)(value.victim_id) && int(0, 10000)(value.count);
const abilityExtras: Check = value => object(value)
  && closed(value, ["slot", "max_cooldown", "charges", "max_charges", "charge_cooldown"]) && int(0, 7)(value.slot)
  && nullableInt(0, 100000)(value.max_cooldown) && nullableInt(0, 1000)(value.charges)
  && nullableInt(0, 1000)(value.max_charges) && nullableInt(0, 100000)(value.charge_cooldown);
const itemExtras: Check = value => object(value)
  && closed(value, ["key", "empty", "item_level", "purchaser", "max_cooldown"])
  && typeof value.key === "string" && /^(slot|stash|teleport|neutral|preserved_neutral)[0-9]{1,3}$/.test(value.key)
  && typeof value.empty === "boolean" && nullableInt(0, 100)(value.item_level)
  && nullableInt(0, 64)(value.purchaser) && nullableInt(0, 100000)(value.max_cooldown);
const list = (max: number, each: Check): Check => value => Array.isArray(value) && value.length <= max && value.every(each);

const SPEC: Record<string, Record<string, Check>> = {
  provider: { name: text(32), version: int(0, 10000000), timestamp: int(0, 4102444800) },
  hero: {
    id: int(0, 1000), xp: int(0, 10000000), xpos: int(-50000, 50000), ypos: int(-50000, 50000),
    mana: int(0, 1000000), max_mana: int(0, 1000000), health_percent: int(0, 100),
    buyback_cost: int(0, 1000000), buyback_cooldown: int(0, 100000), attributes_level: int(0, 30), facet: int(0, 20),
    aghanims_scepter: bool, aghanims_shard: bool, breaked: bool, disarmed: bool, has_debuff: bool, hexed: bool,
    magic_immune: bool, muted: bool, silenced: bool, smoked: bool, stunned: bool,
    permanent_buffs: list(32, buff),
  },
  player: {
    player_slot: int(0, 64), team_slot: int(0, 64), commands_issued: int(0, 100000000),
    gold_reliable: int(0, 10000000), gold_unreliable: int(0, 10000000), gold_from_creep_kills: int(0, 10000000),
    gold_from_hero_kills: int(0, 10000000), gold_from_income: int(0, 10000000), gold_from_shared: int(0, 10000000),
    gold_from_summon_kills: int(0, 10000000), kill_list: list(16, victim),
  },
  map: {
    game_time: int(-86400, 86400), name: text(64), paused: bool,
    win_team: oneOf("none", "radiant", "dire"), ward_purchase_cooldown: int(0, 3600),
  },
};
const TOP = ["provider", "hero", "player", "map", "abilities", "items"] as const;

function wrapped(input: unknown, check: Check, snapshot: FieldAvailability): Field<unknown> | null {
  if (!object(input) || !closed(input, ["value", "availability"])) return null;
  const availability = input.availability;
  if (typeof availability !== "string" || !(states as readonly string[]).includes(availability)) return null;
  const withValue = availability === "fresh" || availability === "stale";
  if (withValue ? !check(input.value) : input.value !== null) return null;
  const snapshotHasValue = snapshot === "fresh" || snapshot === "stale";
  // A value is never fresher than its snapshot, and a snapshot without freshness carries no values.
  if (withValue && (!snapshotHasValue || availability !== snapshot)) return null;
  return { value: input.value, availability: availability as FieldAvailability };
}

function group(input: unknown, spec: Record<string, Check>, snapshot: FieldAvailability, extra: readonly string[] = []): Record<string, unknown> | null {
  if (!object(input) || !closed(input, [...Object.keys(spec), ...extra])) return null;
  const out: Record<string, unknown> = {};
  for (const [name, check] of Object.entries(spec)) {
    const parsed = wrapped(input[name], check, snapshot);
    if (!parsed) return null;
    out[name] = parsed;
  }
  return out;
}

/** Validate the 2.3.0 `observed` block at the renderer boundary. `undefined` (absent) and `null` mean unknown; `false` means malformed. */
export function parseObserved(input: unknown, snapshot: FieldAvailability): OwnObserved | null | false | undefined {
  if (input === undefined) return undefined;
  if (input === null) return null;
  if (!object(input) || !closed(input, TOP)) return false;
  const parts: Record<string, unknown> = {};
  for (const name of ["provider", "hero", "player", "map"] as const) {
    const spec = SPEC[name]!;
    const parsed = group(input[name], spec, snapshot, name === "hero" ? ["talents"] : []);
    if (!parsed) return false;
    parts[name] = parsed;
  }
  const heroRaw = (input.hero as Record<string, unknown>).talents;
  if (!Array.isArray(heroRaw) || heroRaw.length !== 8) return false;
  const talents = heroRaw.map(talent => wrapped(talent, bool, snapshot));
  if (talents.some(talent => talent === null)) return false;
  (parts.hero as Record<string, unknown>).talents = talents;
  const abilities = wrapped(input.abilities, list(8, abilityExtras), snapshot);
  const items = wrapped(input.items, list(40, itemExtras), snapshot);
  if (!abilities || !items) return false;
  return { ...parts, abilities, items } as unknown as OwnObserved;
}
