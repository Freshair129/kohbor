-- Kohbor P-USAGE measurement. NOT applied to any project. Field list and bounds: docs/data/measure-usage-events.json.
-- Owner direction in chat 2026-12-24 (implement). No decision record yet: apply only after one and after the terms text.
-- Same pattern as P-HEALTH: schema `measure`, no account id, no Steam id, no IP column, service_role only.
-- Needs the measure_health migrations (schema measure, measure.has_exact_keys, measure.limits, measure.read_log).

create table measure.usage_consent (
  installation_id text primary key check (installation_id ~ '^[0-9a-f]{32}$'),
  state           text not null check (state in ('granted','revoked')),
  consent_version int  not null check (consent_version >= 1),
  created_at      timestamptz not null default now(),
  updated_at      timestamptz not null default now()
);

create table measure.usage_events (
  id              bigint generated always as identity primary key,
  installation_id text not null check (installation_id ~ '^[0-9a-f]{32}$'),
  event           text not null check (event in ('active_day','app_run','first_run','page_day','module_day','ai_usage_day')),
  event_time      timestamptz not null,
  consent_version int  not null check (consent_version >= 1),
  context         jsonb not null check (measure.has_exact_keys(context, array['app_version','channel'])),
  data            jsonb not null check (pg_column_size(data) <= 8192),
  received_at     timestamptz not null default now(),
  -- Second layer behind the function's own validation: exactly the listed keys per event.
  check (case event
           when 'active_day'   then measure.has_exact_keys(data, array['day'])
           when 'first_run'    then measure.has_exact_keys(data, array['day'])
           when 'app_run'      then measure.has_exact_keys(data, array['minutes'])
           when 'page_day'     then measure.has_exact_keys(data, array['day','page','seconds','controls'])
           when 'module_day'   then measure.has_exact_keys(data, array['day','modules'])
           when 'ai_usage_day' then measure.has_exact_keys(data, array['day','surface','route','provider','model','actions',
             'calls','calls_failed','calls_cancelled','input_tokens','output_tokens','cache_read_tokens','cache_write_tokens',
             'reasoning_tokens','cost_nano_usd','cost_complete','digest_tokens_est','history_tokens_est','tool_calls',
             'duration_ms','first_byte_ms_median','prompt_version'])
         end)
);
-- The app resends the same bytes when an answer is lost; that must not count twice.
create unique index usage_events_once on measure.usage_events (installation_id, event, event_time, md5(data::text));
create index usage_events_installation on measure.usage_events (installation_id);
create index usage_events_time on measure.usage_events (event, event_time);

-- Events accepted per UTC day, per installation ('' is the whole service).
create table measure.usage_counters (day date not null, key text not null, n int not null, primary key (day, key));

alter table measure.usage_consent  enable row level security;
alter table measure.usage_events   enable row level security;
alter table measure.usage_counters enable row level security;
revoke all on measure.usage_consent, measure.usage_events, measure.usage_counters from public, anon, authenticated;

-- Working values, not owner-decided. Sized for some hundreds of installations (owner's estimate, 2026-12-24).
insert into measure.limits (key, value, note) values
  ('usage_install_events_per_day', 100,  'accepted P-USAGE events per installation per UTC day'),
  ('usage_global_events_per_day',  10000, 'accepted P-USAGE events for the whole service per UTC day'),
  ('usage_new_installs_per_day',   500,  'installations first seen per UTC day');

create function measure.submit_usage_consent(p_id text, p_state text, p_version int) returns text
language plpgsql security definer set search_path = '' as $$
declare v_new int;
begin
  select value into v_new from measure.limits where key = 'usage_new_installs_per_day';
  -- An existing installation always passes. Only installations first seen today count against the cap.
  if not exists (select 1 from measure.usage_consent where installation_id = p_id)
     and (select count(*) from measure.usage_consent where created_at >= date_trunc('day', now(), 'UTC')) >= coalesce(v_new, 0) then
    return 'cap_global';
  end if;
  insert into measure.usage_consent (installation_id, state, consent_version) values (p_id, p_state, p_version)
  on conflict (installation_id) do update
    set state = excluded.state, consent_version = excluded.consent_version, updated_at = now();
  return 'ok';
end $$;

create function measure.submit_usage_event(p_id text, p_event text, p_time timestamptz, p_version int, p_context jsonb, p_data jsonb) returns text
language plpgsql security definer set search_path = '' as $$
declare
  v_day date := (now() at time zone 'utc')::date;
  v_inst int; v_glob int; v_got int;
begin
  if not exists (select 1 from measure.usage_consent c
                 where c.installation_id = p_id and c.state = 'granted' and c.consent_version = p_version) then
    return 'consent_missing';
  end if;
  -- A resend of a stored event is answered as stored and takes no quota.
  if exists (select 1 from measure.usage_events e
             where e.installation_id = p_id and e.event = p_event and e.event_time = p_time
               and md5(e.data::text) = md5(p_data::text)) then
    return 'ok';
  end if;
  select value into v_inst from measure.limits where key = 'usage_install_events_per_day';
  select value into v_glob from measure.limits where key = 'usage_global_events_per_day';
  if v_inst is null or v_glob is null then return 'cap_global'; end if;

  insert into measure.usage_counters as c (day, key, n) values (v_day, p_id, 1)
  on conflict (day, key) do update set n = c.n + 1 where c.n < v_inst
  returning c.n into v_got;
  if v_got is null then return 'cap_installation'; end if;
  v_got := null;
  insert into measure.usage_counters as c (day, key, n) values (v_day, '', 1)
  on conflict (day, key) do update set n = c.n + 1 where c.n < v_glob
  returning c.n into v_got;
  if v_got is null then
    update measure.usage_counters set n = n - 1 where day = v_day and key = p_id;
    return 'cap_global';
  end if;

  insert into measure.usage_events (installation_id, event, event_time, consent_version, context, data)
  values (p_id, p_event, p_time, p_version, p_context, p_data)
  on conflict (installation_id, event, event_time, md5(data::text)) do nothing;
  return 'ok';
end $$;

create function measure.delete_usage(p_id text) returns int
language plpgsql security definer set search_path = '' as $$
declare n int;
begin
  delete from measure.usage_events where installation_id = p_id;
  get diagnostics n = row_count;
  delete from measure.usage_consent where installation_id = p_id;
  delete from measure.usage_counters where key = p_id;
  return n;
end $$;

-- The only read path for people; every read is logged.
create function measure.read_usage_events(p_reader text, p_since timestamptz default now() - interval '30 days', p_limit int default 1000)
returns setof measure.usage_events
language plpgsql security definer set search_path = '' as $$
declare lim int := least(greatest(p_limit, 1), 5000); n int;
begin
  select count(*) into n from (select 1 from measure.usage_events where event_time >= p_since limit lim) s;
  insert into measure.read_log (reader, purpose, rows_returned) values (p_reader, 'P-USAGE', n);
  return query select * from measure.usage_events where event_time >= p_since order by id desc limit lim;
end $$;

-- What a dashboard reads: totals counted here over every row, so no row limit can cut them short. One JSON array of
-- {day, metric, dim, installs, total}; no installation id leaves. Reads are logged like the raw read.
create function measure.usage_daily(p_reader text, p_days int default 30) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare v jsonb;
begin
  with e as (
    select installation_id as i, event, data as d,
           case when event = 'app_run' then to_char(event_time at time zone 'utc', 'YYYY-MM-DD') else data ->> 'day' end as day
    from measure.usage_events
    where event_time >= now() - make_interval(days => greatest(1, least(p_days, 366)))
  ), t(day, metric, dim, installs, total) as (
    select day, event, '', count(distinct i), count(distinct i)::numeric from e where event in ('active_day','first_run') group by day, event
    union all
    select day, 'run_minutes', '', count(distinct i), sum((d ->> 'minutes')::numeric) from e where event = 'app_run' group by day
    union all
    select day, 'page_seconds', d ->> 'page', count(distinct i), sum((d ->> 'seconds')::numeric) from e where event = 'page_day' group by day, d ->> 'page'
    union all
    select day, 'module_' || m.value, m.key, count(distinct i), count(distinct i)::numeric
    from e cross join lateral jsonb_each_text(d -> 'modules') m where event = 'module_day' group by day, m.value, m.key
    union all
    -- A sum of unknowns stays null: unknown is not zero.
    select day, 'ai_' || k.name, d ->> 'provider', count(distinct i), sum((d ->> k.name)::numeric)
    from e cross join (values ('actions'), ('calls'), ('calls_failed'), ('input_tokens'), ('output_tokens'), ('cost_nano_usd')) k(name)
    where event = 'ai_usage_day' group by day, k.name, d ->> 'provider'
  )
  select coalesce(jsonb_agg(to_jsonb(t) order by t.day, t.metric, t.dim), '[]'::jsonb) into v from t;
  insert into measure.read_log (reader, purpose, rows_returned) values (p_reader, 'P-USAGE', jsonb_array_length(v));
  return v;
end $$;

create function measure.prune_usage(p_now timestamptz default now()) returns void
language plpgsql security definer set search_path = '' as $$
declare v_months int;
begin
  select value into v_months from measure.limits where key = 'retention_months';
  if v_months is null then raise exception 'retention_months missing'; end if;
  delete from measure.usage_events where received_at < p_now - make_interval(months => v_months);
  delete from measure.usage_consent where state = 'revoked' and updated_at < p_now - make_interval(months => v_months);
  delete from measure.usage_counters where day < ((p_now at time zone 'utc')::date - 35);
end $$;

-- Wrappers in `public` so the Edge Function reaches `measure` without exposing the schema.
create function public.measure_usage_event(p_id text, p_event text, p_time timestamptz, p_version int, p_context jsonb, p_data jsonb) returns text
language sql security invoker set search_path = '' as $$ select measure.submit_usage_event(p_id, p_event, p_time, p_version, p_context, p_data) $$;
create function public.measure_usage_consent(p_id text, p_state text, p_version int) returns text
language sql security invoker set search_path = '' as $$ select measure.submit_usage_consent(p_id, p_state, p_version) $$;
create function public.measure_usage_delete(p_id text) returns int
language sql security invoker set search_path = '' as $$ select measure.delete_usage(p_id) $$;
create function public.measure_usage_daily(p_reader text, p_days int default 30) returns jsonb
language sql security invoker set search_path = '' as $$ select measure.usage_daily(p_reader, p_days) $$;

do $$
declare f text;
begin
  foreach f in array array[
    'measure.submit_usage_consent(text, text, int)', 'measure.submit_usage_event(text, text, timestamptz, int, jsonb, jsonb)',
    'measure.delete_usage(text)', 'measure.read_usage_events(text, timestamptz, int)', 'measure.prune_usage(timestamptz)',
    'public.measure_usage_event(text, text, timestamptz, int, jsonb, jsonb)', 'public.measure_usage_consent(text, text, int)',
    'public.measure_usage_delete(text)', 'measure.usage_daily(text, int)', 'public.measure_usage_daily(text, int)'] loop
    execute format('revoke all on function %s from public, anon, authenticated', f);
    execute format('grant execute on function %s to service_role', f);
  end loop;
  if exists (select 1 from pg_extension where extname = 'pg_cron') then
    perform cron.schedule('measure-usage-prune', '33 3 * * *', 'select measure.prune_usage()');
  else
    raise notice 'pg_cron not installed: measure.prune_usage is not scheduled';
  end if;
end $$;
