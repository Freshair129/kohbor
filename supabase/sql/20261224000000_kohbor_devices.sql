-- Device and session list with last-seen and login location. NOT applied to any project.
-- Owner direction in chat, 2026-12-24: show where an account has tokens, when each was last online and its
-- state now; keep the IP to plan infrastructure. No device limit and nothing is revoked from here.
-- Before applying: the consent/terms text must say that the IP and country are stored (the measurement
-- consent draft still says Kohbor stores no IP), and a decision record must replace that statement.

create table public.kohbor_devices (
  session_id uuid primary key references auth.sessions (id) on delete cascade,
  user_id uuid not null references auth.users (id) on delete cascade,
  label text not null check (char_length(label) between 1 and 60),
  platform text not null check (platform in ('windows', 'web')),
  app_version text check (app_version ~ '^[0-9A-Za-z.+-]{1,32}$'),
  first_seen timestamptz not null default now(),
  last_seen timestamptz not null default now(),
  ip inet,
  country text check (country ~ '^[A-Z]{2}$')
);
create index kohbor_devices_user on public.kohbor_devices (user_id);
create index kohbor_devices_last_seen on public.kohbor_devices (last_seen);
alter table public.kohbor_devices enable row level security;
revoke all on public.kohbor_devices from anon, authenticated;

-- Heartbeat. The account and the session come from the verified token, never from the caller's arguments.
create function public.kohbor_device_seen(p_label text, p_platform text, p_app_version text default null)
returns void
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_user uuid := auth.uid();
  v_session uuid := nullif(auth.jwt() ->> 'session_id', '')::uuid;
  v_headers json := nullif(pg_catalog.current_setting('request.headers', true), '')::json;
  v_ip inet;
  v_country text;
begin
  if v_user is null or v_session is null
     or not exists (select 1 from auth.sessions s where s.id = v_session and s.user_id = v_user) then
    raise exception 'forbidden' using errcode = '42501';
  end if;
  -- cf-connecting-ip and cf-ipcountry are set by the platform edge. A missing or unreadable value is unknown.
  begin
    v_ip := nullif(v_headers ->> 'cf-connecting-ip', '')::inet;
  exception when invalid_text_representation then
    v_ip := null;
  end;
  v_country := pg_catalog.upper(v_headers ->> 'cf-ipcountry');
  if v_country is null or v_country !~ '^[A-Z]{2}$' or v_country in ('XX', 'T1') then
    v_country := null;
  end if;

  insert into public.kohbor_devices as d (session_id, user_id, label, platform, app_version, ip, country)
  values (v_session, v_user, p_label, p_platform, p_app_version, v_ip, v_country)
  on conflict (session_id) do update
    set label = excluded.label, platform = excluded.platform, app_version = excluded.app_version,
        ip = excluded.ip, country = excluded.country, last_seen = now();
end;
$$;
revoke all on function public.kohbor_device_seen(text, text, text) from public, anon;
grant execute on function public.kohbor_device_seen(text, text, text) to authenticated;

-- Working value: a device not seen for 90 days loses its stored label, IP and country. Run on a timer, so it
-- happens also when nobody sends a heartbeat.
create function public.kohbor_devices_prune()
returns integer
language plpgsql
security definer
set search_path = ''
as $$
declare n integer;
begin
  delete from public.kohbor_devices where last_seen < pg_catalog.now() - interval '90 days';
  get diagnostics n = row_count;
  return n;
end;
$$;
revoke all on function public.kohbor_devices_prune() from public, anon, authenticated;
grant execute on function public.kohbor_devices_prune() to service_role;

do $$
begin
  if exists (select 1 from pg_extension where extname = 'pg_cron') then
    perform cron.schedule('kohbor-devices-prune', '43 3 * * *', 'select public.kohbor_devices_prune()');
  else
    raise notice 'pg_cron not installed: public.kohbor_devices_prune is not scheduled';
  end if;
end $$;

-- The player switched sharing off: drop what this session reported. The session itself stays signed in.
create function public.kohbor_device_forget()
returns void
language sql
security definer
set search_path = ''
as $$
  delete from public.kohbor_devices
  where session_id = nullif(auth.jwt() ->> 'session_id', '')::uuid and user_id = auth.uid();
$$;
revoke all on function public.kohbor_device_forget() from public, anon;
grant execute on function public.kohbor_device_forget() to authenticated;

-- The caller's own list: every live session (a token exists), with what the device reported if it did.
create function public.kohbor_device_list()
returns table (
  is_current boolean, label text, platform text, app_version text,
  signed_in_at timestamptz, last_seen timestamptz, online boolean, ip inet, country text
)
language sql
stable
security definer
set search_path = ''
as $$
  select
    s.id = nullif(auth.jwt() ->> 'session_id', '')::uuid,
    d.label, d.platform, d.app_version,
    s.created_at,
    coalesce(d.last_seen, s.refreshed_at at time zone 'utc', s.created_at),
    coalesce(d.last_seen > now() - interval '5 minutes', false),
    d.ip, d.country
  from auth.sessions s
  left join public.kohbor_devices d on d.session_id = s.id
  where s.user_id = auth.uid() and (s.not_after is null or s.not_after > now())
  order by 6 desc;
$$;
revoke all on function public.kohbor_device_list() from public, anon;
grant execute on function public.kohbor_device_list() to authenticated;

-- Infrastructure planning: counts only, no account, no session, no IP. Admin side only.
create function public.kohbor_login_locations(p_days integer default 30)
returns table (country text, accounts bigint, devices bigint)
language sql
stable
security definer
set search_path = ''
as $$
  select d.country, count(distinct d.user_id), count(*)
  from public.kohbor_devices d
  where d.last_seen > now() - pg_catalog.make_interval(days => greatest(1, least(p_days, 90)))
  group by d.country
  order by 3 desc;
$$;
revoke all on function public.kohbor_login_locations(integer) from public, anon, authenticated;
grant execute on function public.kohbor_login_locations(integer) to service_role;
