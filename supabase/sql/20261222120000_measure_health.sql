-- Kohbor P-HEALTH product-health measurement (MEASURE-001 to MEASURE-003; DEC-MEASURE-HEALTH-20261221).
-- STATUS: written, NOT applied to the live project. The owner's order is needed to apply it (the decision does not
-- authorise a Supabase change). Field list and bounds: docs/data/measure-health-events.json.
--
-- Separate schema, separate from the audit log and the account tables; no account id, no Steam id, no join key to
-- the account (MEASURE-003). No column holds an IP address, and the functions below never see one: the hosting
-- provider keeps the request IP in its own logs, which Kohbor cannot switch off (SECURITY-PRIVACY, P-HEALTH row).
-- Written only through the Edge Function `measure-health` (service role). Not exposed to anon or authenticated.

create schema if not exists measure;
revoke all on schema measure from public, anon, authenticated;
grant usage on schema measure to service_role;

-- True when the object has exactly the given keys and no other.
create function measure.has_exact_keys(p jsonb, keys text[]) returns boolean
language sql immutable as $$
  select jsonb_typeof(p) = 'object'
     and (select coalesce(array_agg(k order by k), '{}') from jsonb_object_keys(p) as t(k)) = (select array_agg(k order by k) from unnest(keys) as u(k))
$$;

-- Latest consent state per installation (CR 2.3: purpose, state, consent_version, time).
create table measure.health_consent (
  installation_id text primary key check (installation_id ~ '^[0-9a-f]{32}$'),
  purpose         text not null default 'P-HEALTH' check (purpose = 'P-HEALTH'),
  state           text not null check (state in ('granted','revoked')),
  consent_version int  not null check (consent_version >= 1),
  updated_at      timestamptz not null default now()
);

create table measure.health_events (
  id              bigint generated always as identity primary key,
  installation_id text not null check (installation_id ~ '^[0-9a-f]{32}$'),
  event           text not null check (event in ('crash','failure','perf_session')),
  event_time      timestamptz not null,
  consent_version int  not null check (consent_version >= 1),
  context         jsonb not null,
  data            jsonb not null,
  received_at     timestamptz not null default now(),
  check (measure.has_exact_keys(context, array['app_version','windows_build','channel','gpu_vendor','gpu_tier','ram_bucket','screen_bucket'])),
  check (case event
           when 'crash'        then measure.has_exact_keys(data, array['module','code'])
           when 'failure'      then measure.has_exact_keys(data, array['area','reason'])
           when 'perf_session' then measure.has_exact_keys(data, array['cpu_pct','ram_mb','frame_ms','detect_ms'])
         end)
);
create index health_events_installation on measure.health_events (installation_id);
create index health_events_time on measure.health_events (event_time);

-- Every read by a person is logged (CR 2.8). The log has no row content.
create table measure.read_log (
  id      bigint generated always as identity primary key,
  reader  text not null check (length(reader) between 1 and 64),
  purpose text not null default 'P-HEALTH',
  rows_returned int not null,
  read_at timestamptz not null default now()
);

alter table measure.health_consent enable row level security;
alter table measure.health_events  enable row level security;
alter table measure.read_log       enable row level security;
revoke all on all tables in schema measure from public, anon, authenticated;
revoke all on all sequences in schema measure from public, anon, authenticated;

-- Records the latest consent state. Called by the Edge Function after its own closed-list validation.
create function measure.record_health_consent(p_id text, p_state text, p_version int) returns void
language plpgsql security definer set search_path = '' as $$
begin
  insert into measure.health_consent (installation_id, state, consent_version)
  values (p_id, p_state, p_version)
  on conflict (installation_id) do update
    set state = excluded.state, consent_version = excluded.consent_version, updated_at = now();
end $$;

-- Stores one event, only while the latest consent for that installation is granted at the same version.
create function measure.ingest_health_event(p_id text, p_event text, p_time timestamptz, p_version int, p_context jsonb, p_data jsonb) returns void
language plpgsql security definer set search_path = '' as $$
begin
  if not exists (select 1 from measure.health_consent c
                 where c.installation_id = p_id and c.state = 'granted' and c.consent_version = p_version) then
    raise exception 'consent_missing' using errcode = 'P0001';
  end if;
  insert into measure.health_events (installation_id, event, event_time, consent_version, context, data)
  values (p_id, p_event, p_time, p_version, p_context, p_data);
end $$;

-- Delete revoke: removes this installation's rows for P-HEALTH, consent record included (CR 2.6).
-- Aggregates already built and the provider's backups are not covered (stated to the player).
create function measure.delete_health(p_id text) returns int
language plpgsql security definer set search_path = '' as $$
declare n int;
begin
  delete from measure.health_events where installation_id = p_id;
  get diagnostics n = row_count;
  delete from measure.health_consent where installation_id = p_id;
  return n;
end $$;

-- The only read path for people: owner and the named deputy, through the service role. Logs every read.
create function measure.read_health_events(p_reader text, p_since timestamptz default now() - interval '30 days', p_limit int default 1000)
returns setof measure.health_events
language plpgsql security definer set search_path = '' as $$
declare lim int := least(greatest(p_limit, 1), 5000); n int;
begin
  select count(*) into n from (select 1 from measure.health_events where event_time >= p_since limit lim) s;
  insert into measure.read_log (reader, rows_returned) values (p_reader, n);
  return query select * from measure.health_events where event_time >= p_since order by id desc limit lim;
end $$;

revoke all on function measure.has_exact_keys(jsonb, text[]) from public, anon, authenticated;
revoke all on function measure.record_health_consent(text, text, int) from public, anon, authenticated;
revoke all on function measure.ingest_health_event(text, text, timestamptz, int, jsonb, jsonb) from public, anon, authenticated;
revoke all on function measure.delete_health(text) from public, anon, authenticated;
revoke all on function measure.read_health_events(text, timestamptz, int) from public, anon, authenticated;
grant execute on function measure.has_exact_keys(jsonb, text[]) to service_role;
grant execute on function measure.record_health_consent(text, text, int) to service_role;
grant execute on function measure.ingest_health_event(text, text, timestamptz, int, jsonb, jsonb) to service_role;
grant execute on function measure.delete_health(text) to service_role;
grant execute on function measure.read_health_events(text, timestamptz, int) to service_role;
