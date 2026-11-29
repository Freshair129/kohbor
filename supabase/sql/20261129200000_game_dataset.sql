-- Kohbor game dataset (DEC-GAME-DATASET / DEC-GAME-ASSETS / DEC-GAME-PIPELINE-20261129).
-- Design: F:\kohbor-coord\design\game-data-pipeline-20261129\DATA-MODEL.md, with the schema review fixes.
-- Written only by the offline pipeline (service role / direct DB). Not exposed to anon or authenticated.

create extension if not exists btree_gist with schema extensions;

create schema if not exists game;
revoke all on schema game from public, anon, authenticated;
grant usage on schema game to service_role;

create type game.value_status as enum ('known','needs_check','derived','assumed','unknown');

-- Builds and runs -----------------------------------------------------------
create table game.game_builds (
  build_id    int primary key check (build_id > 0),
  patch_label text,                                   -- null = not established from the game files
  patch_confidence text not null default 'unknown' check (patch_confidence in ('known','inferred','unknown')),
  first_seen  timestamptz not null default now()
);

create table game.pipeline_runs (
  run_id      uuid primary key,
  build_id    int not null references game.game_builds,
  tool_commit text not null,
  started_at  timestamptz not null,
  finished_at timestamptz,
  state       text not null check (state in ('running','failed','review','accepted','published')),
  raw_prefix  text not null,
  check ((state = 'running') = (finished_at is null))
);
create unique index pipeline_runs_one_published on game.pipeline_runs (build_id) where state = 'published';

create table game.run_inputs (
  run_id      uuid not null references game.pipeline_runs on delete cascade,
  source_path text not null,
  sha256      text not null check (sha256 ~ '^[0-9a-f]{64}$'),
  size_bytes  bigint check (size_bytes >= 0),
  primary key (run_id, source_path)
);

-- Identities ----------------------------------------------------------------
create table game.entities (
  entity_type text not null check (entity_type in ('hero','ability','item','unit')),
  entity_key  text not null,
  primary key (entity_type, entity_key)
);

create table game.heroes (
  hero_id int primary key,
  name text not null unique,
  entity_type text not null default 'hero' check (entity_type = 'hero'),
  added_in_build int not null references game.game_builds,
  removed_in_build int references game.game_builds,
  check (removed_in_build is null or removed_in_build > added_in_build),
  foreign key (entity_type, name) references game.entities on update cascade
);
create table game.abilities (
  ability_id int primary key,
  name text not null unique,
  entity_type text not null default 'ability' check (entity_type = 'ability'),
  added_in_build int not null references game.game_builds,
  removed_in_build int references game.game_builds,
  check (removed_in_build is null or removed_in_build > added_in_build),
  foreign key (entity_type, name) references game.entities on update cascade
);
create table game.items (
  item_id int primary key,
  name text not null unique,
  entity_type text not null default 'item' check (entity_type = 'item'),
  added_in_build int not null references game.game_builds,
  removed_in_build int references game.game_builds,
  check (removed_in_build is null or removed_in_build > added_in_build),
  foreign key (entity_type, name) references game.entities on update cascade
);
create table game.units (
  unit_name text primary key,
  kind text not null check (kind in ('lane','neutral','summon','building','other')),
  entity_type text not null default 'unit' check (entity_type = 'unit'),
  added_in_build int not null references game.game_builds,
  removed_in_build int references game.game_builds,
  check (removed_in_build is null or removed_in_build > added_in_build),
  foreign key (entity_type, unit_name) references game.entities on update cascade
);
-- added_in_build = the first ingested build that contains the entity (not its real release).

-- Versioned values ----------------------------------------------------------
-- Every versioned table: [valid_from_build, valid_to_build) with build_range, a range check,
-- an exclusion constraint per key, run_id, status and "reason unless known".

create table game.unit_versions (
  unit_name text not null references game.units on update cascade,
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  hp int check (hp >= 0), mana int check (mana >= 0),
  armor numeric, magic_resist numeric,
  damage_min int, damage_max int, attack_rate numeric check (attack_rate > 0), attack_range int check (attack_range >= 0),
  move_speed int check (move_speed >= 0), vision_day int, vision_night int,
  bounty_gold_min int, bounty_gold_max int, bounty_xp int,
  attrs jsonb not null default '{}',
  field_status jsonb not null default '{}',             -- per-column status/reason where not 'known'
  run_id uuid not null references game.pipeline_runs on delete restrict,
  source_path text, status game.value_status not null, reason text,
  primary key (unit_name, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (damage_min is null or damage_max is null or damage_min <= damage_max),
  check (bounty_gold_min is null or bounty_gold_max is null or bounty_gold_min <= bounty_gold_max),
  check (status = 'known' or reason is not null),
  exclude using gist (unit_name with =, build_range with &&)
);

create table game.hero_versions (
  hero_id int not null references game.heroes,
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  primary_attr text check (primary_attr in ('str','agi','int','all')),
  base_str numeric, base_agi numeric, base_int numeric,
  gain_str numeric, gain_agi numeric, gain_int numeric,
  base_hp int, base_mana int, base_armor numeric, magic_resist numeric,
  damage_min int, damage_max int, attack_rate numeric check (attack_rate > 0), attack_range int,
  move_speed int check (move_speed >= 0), turn_rate numeric, vision_day int, vision_night int,
  attrs jsonb not null default '{}',
  field_status jsonb not null default '{}',
  run_id uuid not null references game.pipeline_runs on delete restrict,
  source_path text, status game.value_status not null, reason text,
  primary key (hero_id, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (damage_min is null or damage_max is null or damage_min <= damage_max),
  check (status = 'known' or reason is not null),
  exclude using gist (hero_id with =, build_range with &&)
);

create table game.item_versions (
  item_id int not null references game.items,
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  cost int check (cost >= 0), is_neutral boolean, neutral_tier smallint,
  attrs jsonb not null default '{}',
  field_status jsonb not null default '{}',
  run_id uuid not null references game.pipeline_runs on delete restrict,
  source_path text, status game.value_status not null, reason text,
  primary key (item_id, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  exclude using gist (item_id with =, build_range with &&)
);

create table game.ability_versions (
  ability_id int not null references game.abilities,
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  behavior text[], damage_type text check (damage_type in ('physical','magical','pure','hp_removal')),
  max_level smallint check (max_level > 0),
  attrs jsonb not null default '{}',
  field_status jsonb not null default '{}',
  run_id uuid not null references game.pipeline_runs on delete restrict,
  source_path text, status game.value_status not null, reason text,
  primary key (ability_id, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  exclude using gist (ability_id with =, build_range with &&)
);
-- Loader rule: any change in ability_values creates a new ability_versions row.
create table game.ability_values (
  ability_id int not null,
  valid_from_build int not null,
  key text not null,
  level smallint not null check (level >= 1),
  value numeric,
  status game.value_status not null, reason text,
  primary key (ability_id, valid_from_build, key, level),
  foreign key (ability_id, valid_from_build) references game.ability_versions on delete cascade,
  check (status = 'known' or reason is not null),
  check (value is not null or status in ('unknown','needs_check'))
);

-- Versioned relationships ---------------------------------------------------
create table game.hero_abilities (
  hero_id int not null references game.heroes,
  ability_id int not null references game.abilities,
  slot smallint not null check (slot >= 0),
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  attrs jsonb not null default '{}',                    -- talents, facets for now
  run_id uuid not null references game.pipeline_runs on delete restrict,
  primary key (hero_id, slot, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  exclude using gist (hero_id with =, slot with =, build_range with &&)
);
create index on game.hero_abilities (ability_id);

create table game.unit_abilities (
  unit_name text not null references game.units on update cascade,
  ability_id int not null references game.abilities,
  slot smallint not null check (slot >= 0),
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  attrs jsonb not null default '{}',
  run_id uuid not null references game.pipeline_runs on delete restrict,
  primary key (unit_name, slot, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  exclude using gist (unit_name with =, slot with =, build_range with &&)
);
create index on game.unit_abilities (ability_id);

-- Text and images -----------------------------------------------------------
create table game.texts (
  entity_type text not null,
  entity_key  text not null,
  field text not null,
  lang  text not null check (lang in ('th','en')),
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  body text,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  source_path text, status game.value_status not null, reason text,
  primary key (entity_type, entity_key, field, lang, valid_from_build),
  foreign key (entity_type, entity_key) references game.entities on update cascade,
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  check (body is not null or status <> 'known'),
  exclude using gist (entity_type with =, entity_key with =, field with =, lang with =, build_range with &&)
);

create table game.assets (
  sha256 text primary key check (sha256 ~ '^[0-9a-f]{64}$'),
  mime text not null check (mime in ('image/png','image/webp')),
  width int check (width > 0), height int check (height > 0),
  storage_path text not null unique
);

create table game.entity_assets (
  entity_type text not null,
  entity_key  text not null,
  kind text not null check (kind in ('portrait','portrait_landscape','icon','minimap')),
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  sha256 text references game.assets,                  -- null when status is unknown
  run_id uuid not null references game.pipeline_runs on delete restrict,
  source_path text, status game.value_status not null, reason text,
  primary key (entity_type, entity_key, kind, valid_from_build),
  foreign key (entity_type, entity_key) references game.entities on update cascade,
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  check (sha256 is not null or status <> 'known'),
  exclude using gist (entity_type with =, entity_key with =, kind with =, build_range with &&)
);
create index on game.entity_assets (sha256);

-- Rules, geometry, camps ----------------------------------------------------
create table game.rule_facts (
  rule_key text not null,
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  value jsonb,
  source text not null,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  status game.value_status not null, reason text,
  primary key (rule_key, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  exclude using gist (rule_key with =, build_range with &&)
);

create table game.lane_paths (
  lane text not null check (lane in ('top','mid','bot')),
  side text not null check (side in ('radiant','dire')),
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  route_length numeric check (route_length > 0),
  length_to_river numeric check (length_to_river > 0),
  observed_travel_s numeric check (observed_travel_s > 0),
  clash jsonb,
  polyline jsonb,
  source text,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  status game.value_status not null, reason text,
  primary key (lane, side, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  exclude using gist (lane with =, side with =, build_range with &&)
);

create table game.camp_ids (camp_id text primary key);     -- stable identity for FKs
create table game.camps (
  camp_id text not null references game.camp_ids,
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  zone text not null,
  size text not null check (size in ('small','medium','large','ancient','river')),
  x numeric not null, y numeric not null,
  source text not null,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  status game.value_status not null, reason text,
  primary key (camp_id, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  exclude using gist (camp_id with =, build_range with &&)
);

-- Creeps: growth, sources, tags --------------------------------------------
create table game.unit_growth_rules (
  rule_id bigint generated always as identity primary key,
  unit_name text references game.units on update cascade,
  applies_to text check (applies_to in ('lane_all','neutral_all')),
  stat text not null,
  every_s int not null check (every_s > 0),
  start_s int not null default 0 check (start_s >= 0),
  delta numeric not null,
  max_steps int check (max_steps > 0),
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  growth_key text generated always as (coalesce(unit_name, applies_to)) stored,
  source text not null,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  status game.value_status not null, reason text,
  check ((unit_name is null) <> (applies_to is null)),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (status = 'known' or reason is not null),
  exclude using gist (growth_key with =, stat with =, build_range with &&)
);
create index on game.unit_growth_rules (unit_name);

create table game.unit_sources (
  source_id bigint generated always as identity primary key,
  unit_name text not null references game.units on update cascade,
  source_type text not null check (source_type in ('lane_wave','neutral_camp','ability_summon','item_summon','objective_reward')),
  camp_id text references game.camp_ids,
  ability_id int references game.abilities,
  item_id int references game.items,
  objective text check (objective in ('tormentor','roshan')),
  count smallint check (count > 0),
  start_s int check (start_s >= 0), end_s int,
  every_nth_wave smallint check (every_nth_wave > 0),
  condition jsonb not null default '{}',
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  source text not null,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  status game.value_status not null, reason text,
  check (
    (source_type = 'lane_wave'        and num_nonnulls(camp_id, ability_id, item_id, objective) = 0) or
    (source_type = 'neutral_camp'     and camp_id    is not null and num_nonnulls(ability_id, item_id, objective) = 0) or
    (source_type = 'ability_summon'   and ability_id is not null and num_nonnulls(camp_id, item_id, objective) = 0) or
    (source_type = 'item_summon'      and item_id    is not null and num_nonnulls(camp_id, ability_id, objective) = 0) or
    (source_type = 'objective_reward' and objective  is not null and num_nonnulls(camp_id, ability_id, item_id) = 0)),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  check (end_s is null or start_s is null or end_s >= start_s),
  check (status = 'known' or reason is not null),
  unique nulls not distinct (unit_name, source_type, camp_id, ability_id, item_id, objective, condition, valid_from_build)
);
create index on game.unit_sources (unit_name);
create index on game.unit_sources (camp_id)    where camp_id is not null;
create index on game.unit_sources (ability_id) where ability_id is not null;
create index on game.unit_sources (item_id)    where item_id is not null;

create table game.unit_tags (
  unit_name text not null references game.units on update cascade,
  tag text not null check (tag ~ '^[a-z_]+$'),
  valid_from_build int not null references game.game_builds,
  valid_to_build int references game.game_builds,
  build_range int4range generated always as (int4range(valid_from_build, valid_to_build)) stored,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  primary key (unit_name, tag, valid_from_build),
  check (valid_to_build is null or valid_to_build > valid_from_build),
  exclude using gist (unit_name with =, tag with =, build_range with &&)
);

-- Conflicts (a log, not a relation) ----------------------------------------
create table game.value_conflicts (
  conflict_id bigint generated always as identity primary key,
  run_id uuid not null references game.pipeline_runs on delete restrict,
  table_name text not null,
  row_key jsonb not null,
  field text not null,
  candidates jsonb not null,                           -- [{source, value}, ...]
  resolution text, resolved_by text, resolved_at timestamptz,
  check (resolution is null or (resolved_by is not null and resolved_at is not null))
);

-- Cache -------------------------------------------------------------------
create materialized view game.mv_current_units as
  select u.unit_name, u.kind, v.valid_from_build, v.hp, v.mana, v.armor, v.magic_resist,
         v.damage_min, v.damage_max, v.attack_rate, v.attack_range, v.move_speed,
         v.vision_day, v.vision_night, v.bounty_gold_min, v.bounty_gold_max, v.bounty_xp,
         v.attrs, v.field_status, v.status, v.reason, v.run_id
  from game.units u
  join game.unit_versions v on v.unit_name = u.unit_name and v.valid_to_build is null
  where u.removed_in_build is null
with no data;
create unique index on game.mv_current_units (unit_name);

create or replace function game.unit_stats_at(p_unit text, p_build int, p_seconds int)
returns table (stat text, base numeric, steps int, value numeric)
language sql stable set search_path = '' as $$
  with v as (
    select * from game.unit_versions where unit_name = p_unit and build_range @> p_build
  ), base as (
    select s.stat, s.base from v, lateral (values
      ('hp', v.hp::numeric), ('mana', v.mana::numeric), ('armor', v.armor), ('magic_resist', v.magic_resist),
      ('damage_min', v.damage_min::numeric), ('damage_max', v.damage_max::numeric),
      ('move_speed', v.move_speed::numeric), ('bounty_gold_min', v.bounty_gold_min::numeric),
      ('bounty_gold_max', v.bounty_gold_max::numeric), ('bounty_xp', v.bounty_xp::numeric)) s(stat, base)
  ), g as (
    select r.stat,
           least(greatest(floor((p_seconds - r.start_s)::numeric / r.every_s)::int, 0), coalesce(r.max_steps, 2147483647)) as steps,
           r.delta
    from game.unit_growth_rules r
    join game.units u on u.unit_name = p_unit
    where r.build_range @> p_build
      and (r.unit_name = p_unit or r.applies_to = (case u.kind when 'lane' then 'lane_all' when 'neutral' then 'neutral_all' end))
  )
  select b.stat, b.base, coalesce(sum(g.steps), 0)::int,
         case when b.base is null then null else b.base + coalesce(sum(g.steps * g.delta), 0) end
  from base b left join g on g.stat = b.stat
  group by b.stat, b.base
$$;

create or replace function game.refresh_all() returns void
language plpgsql security definer set search_path = '' as $$
begin
  if exists (select 1 from pg_catalog.pg_matviews where schemaname = 'game' and matviewname = 'mv_current_units' and ispopulated) then
    refresh materialized view concurrently game.mv_current_units;
  else
    refresh materialized view game.mv_current_units;
  end if;
end $$;
revoke execute on function game.refresh_all() from public, anon, authenticated;
revoke execute on function game.unit_stats_at(text, int, int) from public, anon, authenticated;

-- Lock down ---------------------------------------------------------------
do $$ declare r record; begin
  for r in select tablename from pg_tables where schemaname = 'game' loop
    execute format('alter table game.%I enable row level security', r.tablename);
  end loop;
end $$;
revoke all on all tables in schema game from public, anon, authenticated;
revoke all on all sequences in schema game from public, anon, authenticated;
grant all on all tables in schema game to service_role;
grant all on all sequences in schema game to service_role;
grant execute on all functions in schema game to service_role;
alter default privileges for role postgres in schema game revoke all on tables from anon, authenticated;
alter default privileges for role postgres in schema game revoke all on functions from public, anon, authenticated;

-- Migration game_camp_zone_code (applied 2026-11-29): camps carry a display code zone-ordinal (e.g. R1-1).
alter table game.camps
  add column ordinal smallint not null check (ordinal > 0),
  add column code text generated always as (zone || '-' || ordinal) stored,
  add constraint camps_zone_ordinal_no_overlap exclude using gist (zone with =, ordinal with =, build_range with &&);
comment on column game.camps.camp_id is 'Stable internal camp id; never reused. Display code (zone-ordinal) may change when zones are redrawn.';
comment on column game.camps.code is 'Display code, e.g. R1-1: zone plus 1-based order of the camp inside its zone for that build.';

-- Migration game_lane_paths_attrs (applied 2026-11-29): replay observation and route method per lane path.
alter table game.lane_paths add column attrs jsonb not null default '{}';
