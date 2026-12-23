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
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":1}') = 'ok';
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":1}') = 'cap_installation';
  assert (select count(*) from measure.read_usage_events('test')) = 2;
  assert public.measure_usage_delete(iid) = 2;
  assert public.measure_usage_event(iid, 'app_run', now(), 1, ctx, '{"minutes":1}') = 'consent_missing', 'after delete';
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
