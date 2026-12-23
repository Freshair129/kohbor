-- Run against an EMPTY throwaway Postgres only: it creates a stand-in for Supabase's auth schema.
-- psql -v ON_ERROR_STOP=1 -f supabase/sql/tests/kohbor_devices.test.sql   (from the repository root)
create role anon; create role authenticated; create role service_role;
create schema auth;
create table auth.users (id uuid primary key);
create table auth.sessions (id uuid primary key, user_id uuid not null references auth.users (id) on delete cascade,
  created_at timestamptz not null default now(), refreshed_at timestamp, not_after timestamptz, user_agent text, ip inet);
create function auth.jwt() returns jsonb language sql stable as
  $$ select coalesce(nullif(current_setting('request.jwt.claims', true), ''), '{}')::jsonb $$;
create function auth.uid() returns uuid language sql stable as $$ select (auth.jwt() ->> 'sub')::uuid $$;
grant usage on schema auth to authenticated, anon, service_role;

\i supabase/sql/20261224000000_kohbor_devices.sql

insert into auth.users values ('00000000-0000-0000-0000-00000000000a'), ('00000000-0000-0000-0000-00000000000b');
insert into auth.sessions (id, user_id) values
  ('10000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-00000000000a'),
  ('10000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a'),
  ('10000000-0000-0000-0000-000000000003', '00000000-0000-0000-0000-00000000000b');

set role authenticated;
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","session_id":"10000000-0000-0000-0000-000000000001"}', false);
select set_config('request.headers', '{"cf-connecting-ip":"203.0.113.7","cf-ipcountry":"th"}', false);
select public.kohbor_device_seen('Gaming PC', 'windows', '0.4.0-alpha.9');
do $$ begin
  assert (select count(*) from public.kohbor_device_list()) = 2, 'own sessions only, including the silent one';
  assert (select online and is_current and country = 'TH' and ip = '203.0.113.7' from public.kohbor_device_list() where label = 'Gaming PC'), 'reported device';
  assert (select not online and country is null and not is_current from public.kohbor_device_list() where label is null), 'silent session';
end $$;

-- An unreadable address or an anonymous country code is stored as unknown.
select set_config('request.headers', '{"cf-connecting-ip":"nonsense","cf-ipcountry":"XX"}', false);
select public.kohbor_device_seen('Gaming PC', 'windows', null);
do $$ begin
  assert (select ip is null and country is null from public.kohbor_device_list() where is_current), 'unknown values';
end $$;

-- Another account's session id in the token is refused.
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","session_id":"10000000-0000-0000-0000-000000000003"}', false);
do $$ begin
  begin perform public.kohbor_device_seen('x', 'windows'); assert false, 'must refuse';
  exception when insufficient_privilege then null; end;
  begin perform * from public.kohbor_devices; assert false, 'table must be closed';
  exception when insufficient_privilege then null; end;
  begin perform * from public.kohbor_login_locations(); assert false, 'admin only';
  exception when insufficient_privilege then null; end;
end $$;

reset role;
set role anon;
do $$ begin
  begin perform * from public.kohbor_device_list(); assert false, 'anon refused';
  exception when insufficient_privilege then null; end;
end $$;
reset role;

set role service_role;
do $$ begin assert (select sum(devices) from public.kohbor_login_locations()) = 1, 'aggregate'; end $$;
reset role;

-- The timer removes a device not seen for 90 days; a heartbeat does not.
update public.kohbor_devices set last_seen = now() - interval '91 days';
set role service_role;
do $$ begin assert public.kohbor_devices_prune() = 1, 'pruned'; end $$;
reset role;
set role authenticated;
select set_config('request.jwt.claims', '{"sub":"00000000-0000-0000-0000-00000000000a","session_id":"10000000-0000-0000-0000-000000000001"}', false);
select public.kohbor_device_seen('Gaming PC', 'windows', null);
do $$ begin
  begin perform public.kohbor_devices_prune(); assert false, 'prune is not for users';
  exception when insufficient_privilege then null; end;
end $$;
reset role;

-- Switching sharing off drops this session's row only.
set role authenticated;
select public.kohbor_device_forget();
do $$ begin assert (select count(*) from public.kohbor_device_list() where label is not null) = 0, 'forgotten'; end $$;
select public.kohbor_device_seen('Gaming PC', 'windows', null);
reset role;

-- Signing out removes the session and its stored row.
delete from auth.sessions where id = '10000000-0000-0000-0000-000000000001';
do $$ begin assert (select count(*) from public.kohbor_devices) = 0, 'cascade'; end $$;
select 'kohbor_devices: all checks passed' as result;
