-- Run against an EMPTY throwaway Postgres only, from the repository root.
create role anon; create role authenticated; create role service_role;
grant usage on schema public to anon, authenticated, service_role;
\i supabase/sql/20261222120000_measure_health.sql
\i supabase/sql/20261222150000_measure_health_caps_prune.sql
\i supabase/sql/20261224010000_measure_usage.sql
update measure.limits set value = 2 where key = 'usage_install_events_per_day';

set role service_role;
do $$
declare iid text := repeat('a', 32); ctx jsonb := '{"app_version":"0.4.0","channel":"alpha"}';
begin
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":1}') = 'consent_missing';
  assert public.measure_usage_consent(iid, 'granted', 1) = 'ok';
  assert public.measure_usage_event(iid, 'app_run', now(), 2, ctx, '{"minutes":1}') = 'consent_missing', 'version';
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":1}') = 'ok';
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":1}') = 'ok', 'resend';
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":2}') = 'ok', 'resend took no quota';
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":3}') = 'cap_installation';
  assert (select count(*) from measure.read_usage_events('test')) = 2;
  assert public.measure_usage_delete(iid) = 2;
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":1}') = 'consent_missing', 'after delete';
end $$;
reset role;

-- A key outside the list is refused by the table itself.
do $$ begin
  begin
    insert into measure.usage_events (installation_id, event, event_time, consent_version, context, data)
    values (repeat('c', 32), 'active_day', now(), 1, '{"app_version":"0.4.0","channel":"alpha"}', '{"day":"2026-12-24","note":"x"}');
    assert false, 'extra key refused';
  exception when check_violation then null; end;
end $$;

-- Old installations toggling today do not use up the cap for new ones.
insert into measure.usage_consent (installation_id, state, consent_version, created_at)
  select lpad(to_hex(g), 32, '0'), 'granted', 1, now() - interval '2 days' from generate_series(1, 200) g;
set role service_role;
do $$ begin
  assert public.measure_usage_consent(repeat('d', 32), 'granted', 1) = 'ok', 'old rows do not count';
end $$;
reset role;
insert into measure.usage_consent (installation_id, state, consent_version)
  select lpad(to_hex(g), 32, '0'), 'granted', 1 from generate_series(1000, 1198) g;
set role service_role;
do $$ begin
  assert public.measure_usage_consent(repeat('e', 32), 'granted', 1) = 'cap_global', '200 new today';
  assert public.measure_usage_consent(repeat('d', 32), 'revoked', 1) = 'ok', 'existing passes at the cap';
end $$;
reset role;
set role anon;
do $$ begin
  begin perform public.measure_usage_consent(repeat('b', 32), 'granted', 1); assert false, 'anon refused';
  exception when insufficient_privilege then null; end;
end $$;
reset role;
do $$ begin assert (select purpose from measure.read_log order by id desc limit 1) = 'P-USAGE', 'read is logged'; end $$;
select 'measure_usage: all checks passed' as result;
