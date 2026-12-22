-- Kohbor P-HEALTH (MEASURE-001 to MEASURE-003): daily caps and a 12-month prune. A NEW migration; the applied
-- `measure_health` migration (live version 20261222080555) is not edited.
-- STATUS: written, NOT applied. Needs the owner's order. Never executed against any database (no local Postgres).
--
-- What it adds
--   * measure.limits         the one place that holds every cap and the retention number; owner-tunable (UPDATE one row).
--   * measure.daily_counters per UTC day counters keyed by installation_id or by the whole service. No IP is read or stored.
--   * measure.submit_health_event / submit_health_consent: like the applied functions but they return a status text
--     ('ok', 'consent_missing', 'cap_installation', 'cap_global') instead of raising, and count against the caps.
--   * measure.prune_health   deletes raw rows older than the retention number. Scheduled with pg_cron only when the
--     extension exists (the project already uses it for alpha-auto-invite); otherwise it stays unscheduled.
-- A delete request is never capped or blocked (measure.delete_health, unchanged). A revoke notice for an installation that
-- already has a consent row is never capped either: a player who turns the purpose off must always get through.
-- The cap numbers are conservative defaults for the invite-only alpha (at most 20 invitees): 20 installations x 50 events.
-- They are NOT owner-decided numbers.

create table measure.limits (
  key   text primary key,
  value int  not null check (value >= 1),
  note  text not null
);
insert into measure.limits (key, value, note) values
  ('install_events_per_day',  50,   'accepted events per installation per UTC day'),
  ('install_consent_per_day', 10,   'accepted consent changes per installation per UTC day (revoke of an existing consent is never capped)'),
  ('global_events_per_day',   1000, 'accepted events for the whole service per UTC day'),
  ('global_consent_per_day',  200,  'accepted consent changes for the whole service per UTC day'),
  ('retention_months',        12,   'raw rows older than this are deleted by measure.prune_health (CR 2.7 working number)');

create table measure.daily_counters (
  day   date not null,
  kind  text not null check (kind in ('event','consent')),
  scope text not null check (scope in ('install','global')),
  key   text not null,                       -- installation_id for scope install, '' for scope global
  n     int  not null check (n >= 0),
  primary key (day, kind, scope, key)
);

alter table measure.limits         enable row level security;
alter table measure.daily_counters enable row level security;
revoke all on measure.limits, measure.daily_counters from public, anon, authenticated;

-- Takes one slot for today, per installation first and then for the whole service. Fails closed when a limit row is missing.
create function measure.take_quota(p_kind text, p_id text) returns text
language plpgsql security definer set search_path = '' as $$
declare
  v_day  date := (now() at time zone 'utc')::date;
  v_inst int;
  v_glob int;
  v_got  int;
begin
  select value into v_inst from measure.limits
   where key = case p_kind when 'event' then 'install_events_per_day' else 'install_consent_per_day' end;
  select value into v_glob from measure.limits
   where key = case p_kind when 'event' then 'global_events_per_day' else 'global_consent_per_day' end;
  if v_inst is null or v_glob is null then
    return 'cap_global';
  end if;

  insert into measure.daily_counters as c (day, kind, scope, key, n)
  values (v_day, p_kind, 'install', p_id, 1)
  on conflict (day, kind, scope, key) do update set n = c.n + 1 where c.n < v_inst
  returning c.n into v_got;
  if v_got is null then
    return 'cap_installation';
  end if;

  v_got := null;
  insert into measure.daily_counters as c (day, kind, scope, key, n)
  values (v_day, p_kind, 'global', '', 1)
  on conflict (day, kind, scope, key) do update set n = c.n + 1 where c.n < v_glob
  returning c.n into v_got;
  if v_got is null then
    -- give the installation slot back: the request was refused as a whole
    update measure.daily_counters set n = n - 1
     where day = v_day and kind = p_kind and scope = 'install' and key = p_id and n > 0;
    return 'cap_global';
  end if;
  return 'ok';
end $$;

create function measure.submit_health_consent(p_id text, p_state text, p_version int) returns text
language plpgsql security definer set search_path = '' as $$
declare v_status text;
begin
  -- A revoke for an installation that already has a consent row is never capped.
  if not (p_state = 'revoked' and exists (select 1 from measure.health_consent where installation_id = p_id)) then
    v_status := measure.take_quota('consent', p_id);
    if v_status <> 'ok' then
      return v_status;
    end if;
  end if;
  insert into measure.health_consent (installation_id, state, consent_version)
  values (p_id, p_state, p_version)
  on conflict (installation_id) do update
    set state = excluded.state, consent_version = excluded.consent_version, updated_at = now();
  return 'ok';
end $$;

create function measure.submit_health_event(p_id text, p_event text, p_time timestamptz, p_version int, p_context jsonb, p_data jsonb) returns text
language plpgsql security definer set search_path = '' as $$
declare v_status text;
begin
  if not exists (select 1 from measure.health_consent c
                 where c.installation_id = p_id and c.state = 'granted' and c.consent_version = p_version) then
    return 'consent_missing';
  end if;
  v_status := measure.take_quota('event', p_id);
  if v_status <> 'ok' then
    return v_status;
  end if;
  insert into measure.health_events (installation_id, event, event_time, consent_version, context, data)
  values (p_id, p_event, p_time, p_version, p_context, p_data);
  return 'ok';
end $$;

-- Deletes raw rows older than measure.limits 'retention_months'. Aggregates are NOT built by this job: the CR's "then
-- aggregates only" is a separate, unbuilt step, so a pruned raw row is gone. Returns the number of rows removed per table.
create function measure.prune_health(p_now timestamptz default now()) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare
  v_months int;
  v_cut timestamptz;
  v_events bigint; v_reads bigint; v_consent bigint; v_counters bigint;
begin
  select value into v_months from measure.limits where key = 'retention_months';
  if v_months is null then
    raise exception 'retention_months missing';
  end if;
  v_cut := p_now - make_interval(months => v_months);
  delete from measure.health_events where received_at < v_cut;
  get diagnostics v_events = row_count;
  delete from measure.read_log where read_at < v_cut;
  get diagnostics v_reads = row_count;
  -- only revoked consent rows: a granted row is still in use, whatever its age
  delete from measure.health_consent where state = 'revoked' and updated_at < v_cut;
  get diagnostics v_consent = row_count;
  delete from measure.daily_counters where day < ((p_now at time zone 'utc')::date - 35);
  get diagnostics v_counters = row_count;
  return jsonb_build_object('health_events', v_events, 'read_log', v_reads, 'revoked_consent', v_consent, 'daily_counters', v_counters);
end $$;

revoke all on function measure.take_quota(text, text) from public, anon, authenticated;
revoke all on function measure.submit_health_consent(text, text, int) from public, anon, authenticated;
revoke all on function measure.submit_health_event(text, text, timestamptz, int, jsonb, jsonb) from public, anon, authenticated;
revoke all on function measure.prune_health(timestamptz) from public, anon, authenticated;
grant execute on function measure.take_quota(text, text) to service_role;
grant execute on function measure.submit_health_consent(text, text, int) to service_role;
grant execute on function measure.submit_health_event(text, text, timestamptz, int, jsonb, jsonb) to service_role;
grant execute on function measure.prune_health(timestamptz) to service_role;

-- Daily prune at 03:23 UTC, only if pg_cron is installed in this project; otherwise the function stays unscheduled and
-- must be run by hand (select measure.prune_health();). Re-running replaces only this job.
do $$
declare v_job bigint;
begin
  if exists (select 1 from pg_extension where extname = 'pg_cron') then
    for v_job in select j.jobid from cron.job j where j.jobname = 'measure-health-prune' loop
      perform cron.unschedule(v_job);
    end loop;
    perform cron.schedule('measure-health-prune', '23 3 * * *', 'select measure.prune_health()');
  else
    raise notice 'pg_cron not installed: measure.prune_health is not scheduled';
  end if;
end $$;
