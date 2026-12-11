# Kohbor game dataset — data model (Supabase Postgres + Storage)

Status: lead draft, 2026-11-29. Owner asked for a flexible, queryable model with clear PK/FK and caching. Follows DEC-GAME-DATASET / DEC-GAME-ASSETS / DEC-GAME-PIPELINE-20261129 and DESIGN.md in this folder. Nothing is applied to Supabase yet.

## 1. Principles

1. **Identity is separate from version.** A hero, ability, item or unit keeps one identity row forever. What changes per patch lives in version rows.
2. **Store changes, not copies (SCD type 2).** A version row is valid for a build range `[valid_from_build, valid_to_build)`; `valid_to_build` is NULL while current. A patch that changes one ability adds one row, not a copy of the whole game.
3. **Relationships are versioned too.** Which abilities a hero has is itself versioned (abilities get swapped, reworked, moved to facets). So hero ↔ ability is a junction table with its own build range, not an FK column on the hero.
4. **Typed columns for what is queried; JSONB for the long tail.** Common stats are real columns (indexable, comparable). Rare keys go to `attrs jsonb` with a GIN index, so a new Valve key never needs a migration.
5. **Every value row carries provenance and status:** `run_id` FK, `source_path`, `status` (`known | needs_check | derived | assumed | unknown`), `reason` when not `known`. Unknown is NULL plus a reason, never 0.
6. **The app never queries the DB.** The pipeline builds the curated bundle from cached views; the app reads the bundle offline (installer + optional download).

## 2. Keys

| Entity | PK | Why |
|---|---|---|
| `game_builds` | `build_id int` (Valve build number, e.g. 6997) | Monotonic, what the game reports; patch label (`7.42`, `7.42a`) is an attribute, since one label can span builds |
| `heroes` | `hero_id int` (Valve `HeroID`) | Stable across patches; also `name text unique` (`npc_dota_hero_axe`) as the natural key used in game files |
| `abilities` | `ability_id int` (from `npc_ability_ids.txt`) | Stable; `name text unique` (`axe_berserkers_call`) |
| `items` | `item_id int` (Valve item `ID`) | Stable; `name text unique` |
| `units` (creeps, summons, buildings) | `unit_name text` (`npc_dota_neutral_kobold`) | Valve gives units no numeric id; the name is the stable key |
| `pipeline_runs` | `run_id uuid` | One per ELT run |
| `assets` | `sha256 text` | Content-addressed: same image across builds is stored once |

Answer to the owner's question: **yes, `hero_id` as PK is right** — but abilities do not hang off the hero as FKs that change. The hero identity stays fixed; `hero_versions` holds per-build stats; `hero_abilities` links hero to ability per build range; `ability_versions` holds the ability's own per-build values. A rework of one skill touches only `ability_versions` (and `hero_abilities` if the skill is swapped).

## 3. Tables (DDL sketch)

```sql
create type value_status as enum ('known','needs_check','derived','assumed','unknown');

-- Builds and runs
create table game_builds (
  build_id     int primary key,
  patch_label  text not null,            -- '7.42', '7.42a'
  first_seen   timestamptz not null
);
create table pipeline_runs (
  run_id       uuid primary key default gen_random_uuid(),
  build_id     int not null references game_builds,
  tool_commit  text not null,
  started_at   timestamptz not null,
  finished_at  timestamptz,
  state        text not null check (state in ('running','failed','review','accepted','published')),
  raw_prefix   text not null              -- Storage path: raw/<build>/<run_id>/
);
create table run_inputs (                 -- every file read, with its hash
  run_id       uuid references pipeline_runs on delete cascade,
  source_path  text,                      -- path inside the VPK
  sha256       text not null,
  primary key (run_id, source_path)
);

-- Identities (never deleted; removed_in_build marks removal)
create table heroes    (hero_id int primary key, name text unique not null, added_in_build int references game_builds, removed_in_build int references game_builds);
create table abilities (ability_id int primary key, name text unique not null, added_in_build int references game_builds, removed_in_build int references game_builds);
create table items     (item_id int primary key, name text unique not null, added_in_build int references game_builds, removed_in_build int references game_builds);
create table units     (unit_name text primary key, kind text not null check (kind in ('lane','neutral','summon','building','other')), added_in_build int references game_builds, removed_in_build int references game_builds);

-- Shared provenance columns (repeated in each *_versions table):
--   valid_from_build int not null references game_builds,
--   valid_to_build   int references game_builds,          -- NULL = current
--   run_id uuid not null references pipeline_runs,
--   source_path text, status value_status not null, reason text,
--   check (valid_to_build is null or valid_to_build > valid_from_build)

create table unit_versions (
  unit_name text not null references units,
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  hp int, mana int, armor numeric, magic_resist numeric,
  damage_min int, damage_max int, attack_rate numeric, attack_range int,
  move_speed int, vision_day int, vision_night int,
  bounty_gold_min int, bounty_gold_max int, bounty_xp int,
  attrs jsonb not null default '{}',
  run_id uuid not null references pipeline_runs, source_path text,
  status value_status not null, reason text,
  primary key (unit_name, valid_from_build)
);
-- hero_versions, item_versions: same shape with their own typed columns.

create table ability_versions (
  ability_id int not null references abilities,
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  behavior text[], damage_type text, max_level int,
  attrs jsonb not null default '{}',
  run_id uuid not null references pipeline_runs, source_path text,
  status value_status not null, reason text,
  primary key (ability_id, valid_from_build)
);
create table ability_values (             -- one row per key per level: "radius" level 3 = 300
  ability_id int not null, valid_from_build int not null,
  key text not null, level smallint not null, value numeric,
  status value_status not null, reason text,
  primary key (ability_id, valid_from_build, key, level),
  foreign key (ability_id, valid_from_build) references ability_versions on delete cascade
);

-- Versioned relationships
create table hero_abilities (
  hero_id int not null references heroes, ability_id int not null references abilities,
  slot smallint not null,                 -- 0..5, talents/facets use attrs
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  run_id uuid not null references pipeline_runs,
  primary key (hero_id, slot, valid_from_build)
);
create table unit_abilities (             -- creeps and neutrals
  unit_name text not null references units, ability_id int not null references abilities,
  slot smallint not null,
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  run_id uuid not null references pipeline_runs,
  primary key (unit_name, slot, valid_from_build)
);

-- Text (game text; exported to the bundle, never to git)
create table texts (
  entity_type text not null check (entity_type in ('hero','ability','item','unit')),
  entity_key  text not null,              -- the identity's name
  field text not null,                    -- name, description, lore, note_0 ...
  lang  text not null,                    -- 'th', 'en'
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  body text not null,
  run_id uuid not null references pipeline_runs,
  primary key (entity_type, entity_key, field, lang, valid_from_build)
);

-- Images: bytes in Storage, rows here
create table assets (sha256 text primary key, mime text not null, width int, height int, storage_path text not null);
create table entity_assets (
  entity_type text not null, entity_key text not null,
  kind text not null,                     -- portrait, icon, minimap
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  sha256 text not null references assets,
  run_id uuid not null references pipeline_runs,
  primary key (entity_type, entity_key, kind, valid_from_build)
);

-- Rules and geometry not in unit files (lane schedule, neutral growth, lane paths)
create table rule_facts (
  rule_key text not null,                 -- 'lane.wave_every_s', 'neutral.upgrade_every_s'
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  value jsonb not null,
  source text not null, status value_status not null, reason text,
  primary key (rule_key, valid_from_build)
);
create table lane_paths (
  lane text not null check (lane in ('top','mid','bot')), side text not null check (side in ('radiant','dire')),
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  length_to_river numeric, observed_travel_s numeric,
  polyline jsonb, source text, status value_status not null, reason text,
  run_id uuid not null references pipeline_runs,
  primary key (lane, side, valid_from_build)
);

-- Where sources disagree (kept, never silently resolved)
create table value_conflicts (
  conflict_id bigserial primary key,
  table_name text not null, row_key jsonb not null, field text not null,
  values jsonb not null,                  -- [{source, value}, ...]
  resolution text, resolved_by text, resolved_at timestamptz
);
```

**Integrity.** Overlapping ranges for one key are blocked with an exclusion constraint (`btree_gist`): `exclude using gist (unit_name with =, int4range(valid_from_build, coalesce(valid_to_build, 2147483647)) with &&)`, one per versioned table. The loader closes the old row (`valid_to_build = new build`) and inserts the new one in one transaction, and only when a value actually changed.

## 3b. Creeps: time growth, wave composition, summoned and reward units

A creep's identity is its `unit_name`. Three different things change around it, and each gets its own table instead of new unit rows:

1. **Patch changes** (Valve edits the unit's base stats) → a new `unit_versions` row (§3).
2. **In-game time growth** (lane or neutral creeps gaining stats every N seconds) → *rules*, not rows per wave. Stats at time t are computed: base from `unit_versions` + growth steps.
3. **Which units appear where** (a wave, a camp, a summon, an objective reward) → `unit_sources`.

Upgraded forms that the game files define as separate units (super/mega lane creeps, `..._upgraded`, `..._mega`) are separate `units` rows; the condition that swaps them in (barracks destroyed) lives in the source row.

```sql
create table camps (                       -- neutral camps (from rules.json camp list / map entities)
  camp_id text primary key, zone text, size text check (size in ('small','medium','large','ancient','river')),
  x numeric, y numeric, source text not null
);

create table unit_growth_rules (           -- "every 450 s, +30 HP, up to 30 steps"
  rule_id bigserial primary key,
  unit_name text references units,         -- NULL = applies to a whole group (see applies_to)
  applies_to text check (applies_to in ('lane_all','neutral_all')),
  stat text not null,                      -- 'hp', 'armor', 'damage', 'bounty_gold', 'bounty_xp' ...
  every_s int not null, start_s int not null default 0,
  delta numeric not null, max_steps int,
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  source text not null, status value_status not null, reason text,
  check ((unit_name is null) <> (applies_to is null))
);

create table unit_sources (                -- where and when a unit appears
  source_id bigserial primary key,
  unit_name text not null references units,
  source_type text not null check (source_type in ('lane_wave','neutral_camp','ability_summon','item_summon','objective_reward')),
  -- exactly one owner, as a real FK (no free-text references):
  camp_id text references camps,           -- neutral camp
  ability_id int references abilities,     -- summoned by an ability
  item_id int references items,            -- summoned by an item (e.g. a reward item)
  objective text,                          -- 'tormentor', 'roshan' when no item/ability sits in between
  count smallint, start_s int, end_s int,  -- e.g. siege every Nth wave from start_s
  every_nth_wave smallint,
  condition jsonb not null default '{}',   -- {"barracks_destroyed":"melee"} for super creeps
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  source text not null, status value_status not null, reason text,
  check (num_nonnulls(camp_id, ability_id, item_id, objective) <= 1)
);

create table unit_tags (                   -- free classification, many-to-many
  unit_name text references units, tag text not null,   -- 'lane','flagbearer','siege','summon','reward'
  valid_from_build int not null references game_builds, valid_to_build int references game_builds,
  primary key (unit_name, tag, valid_from_build)
);
```

- **"The melee creep in wave 3 at 10:30"** = `unit_sources` (which units wave 3 has at that time) → `unit_versions` (base stats) + `unit_growth_rules` (steps passed by 10:30). A SQL function `unit_stats_at(unit_name, build, seconds)` does it, and `mv_lane_waves` caches the result for every wave of the current build.
- **A reward creep summoned with an item** = a `units` row (its own `unit_name` from the game files) + a `unit_sources` row with `source_type='item_summon'` and `item_id` FK to that item; the item's own row can say where it comes from (`objective_reward`). The ability or item that summons it keeps the summon's level-based values in `ability_values`.
- **Tags are for filtering, not for meaning.** Anything with rules (when, how many, under what condition) is a `unit_sources` or `unit_growth_rules` row, so it can be computed and checked.

## 4. Indexes

- Every `*_versions`: the PK covers "this entity's history"; add a partial index `where valid_to_build is null` for "current".
- `attrs`: `gin (attrs jsonb_path_ops)`.
- `hero_abilities (ability_id)` and `unit_abilities (ability_id)` for "who has this skill".
- `texts (lang, entity_type)`, plus `pg_trgm` GIN on `body` only if search is needed later (Thai/English name search for the voice assistant alias table).

## 5. Caching (instead of temp tables)

Temp tables live for one session, so they don't help a dataset that changes once per patch. Use **materialized views**, refreshed by the pipeline after a run is accepted (cost is trivial at one refresh per build):

| View | Contents | Used by |
|---|---|---|
| `mv_current_units`, `mv_current_heroes`, `mv_current_abilities` | Latest version of every entity, flattened (stats + ability list + th/en names + asset paths) | Bundle export, website |
| `mv_entity_at_build` | One row per (build, entity) for each published build (`game_builds` × ranges joined once) | "As of 7.41c" queries without range logic |
| `mv_build_diff` | Field-level changes between consecutive builds | Review step before signing; patch-notes page |
| `mv_lane_waves` | Wave composition, gold, XP per wave number for the current build | Lane page bundle |

Query "unit X as of build B" without the view:
`select * from unit_versions where unit_name = $1 and valid_from_build <= $2 and (valid_to_build is null or valid_to_build > $2)` — one index hit.

The **curated bundle** is exported from these views as JSON (+ images by sha256) to Storage: `datasets/<build>/<run_id>/bundle.json`, plus `datasets/index.json`. The app ships one bundle in the installer and may download a newer one (D4 consent).

## 6. Storage layout (Supabase Storage)

| Bucket | Visibility | Contents |
|---|---|---|
| `game-raw` | private | `raw/<build>/<run_id>/…` unchanged extracts + `manifest.json` (hashes) |
| `game-data` | public read | `datasets/index.json`, `datasets/<build>/<run_id>/bundle.json`, `assets/<sha256>.webp` |

Writes only from the pipeline with the service key on the owner's machine; RLS denies client writes. Check the free-tier storage quota before the first upload.

## 7. Flexibility notes

- New Valve keys → `attrs` first; promote to a typed column (with a backfill) only when something queries it.
- New entity kinds (facets, neutral items, runes) → their own identity + versions table, same pattern.
- Patch labels like `7.42a` are attributes of builds, so a hotfix without a label change still gets its own build row.
- Hero ID reuse never happens in Dota, but the identity row keeps `removed_in_build` instead of deleting, so history stays joinable.

## 8. Open

1. Whether the website needs live queries (then expose `mv_current_*` via PostgREST read-only) or only static bundle files.
2. Facets and talents: `attrs` on `hero_abilities` for now, or their own tables once a page needs them.
3. Storage quota check before upload.
