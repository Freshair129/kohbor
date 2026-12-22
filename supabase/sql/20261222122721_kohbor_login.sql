-- Kohbor account sign-in. Applied 2026-12-22 on the owner's order.
-- The desktop app signs in with an account name and password; accounts are created by Google sign-up only.
-- Apply this and enable the Before User Created hook BEFORE turning the email provider on.

create table public.kohbor_login (
  user_id uuid primary key references auth.users (id) on delete cascade,
  login_name text not null unique
    check (login_name ~ '^[a-z0-9_]{3,20}$' and login_name not in ('admin', 'kohbor', 'support')),
  created_at timestamptz not null default now()
);
alter table public.kohbor_login enable row level security;
revoke all on public.kohbor_login from anon, authenticated;

-- Throttle state. Only keyed hashes of the name and the client address; no plain value.
create table public.kohbor_login_attempts (
  id bigint generated always as identity primary key,
  kind text not null check (kind in ('login', 'check')),
  name_hash text not null,
  ip_hash text not null,
  ok boolean not null default false,
  at timestamptz not null default now()
);
create index kohbor_login_attempts_name on public.kohbor_login_attempts (kind, name_hash, at);
create index kohbor_login_attempts_ip on public.kohbor_login_attempts (kind, ip_hash, at);
alter table public.kohbor_login_attempts enable row level security;
revoke all on public.kohbor_login_attempts from anon, authenticated;

-- Count the attempt before the password is checked, so parallel requests cannot all slip past the limit.
-- Returns the attempt id, or null when refused. Refused requests are not recorded, so a block ends by itself.
create function public.kohbor_login_begin(p_name_hash text, p_ip_hash text)
returns bigint
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_id bigint;
  v_known boolean;
begin
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtext('kohbor_login:' || p_name_hash));
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtext('kohbor_login_ip:' || p_ip_hash));
  delete from public.kohbor_login_attempts
    where (not ok and at < now() - interval '1 day') or at < now() - interval '90 days';
  -- 30 attempts of any outcome per 15 minutes for one name from one address.
  if (select count(*) from public.kohbor_login_attempts
        where kind = 'login' and name_hash = p_name_hash and ip_hash = p_ip_hash
          and at > now() - interval '15 minutes') >= 30 then
    return null;
  end if;
  -- 5 failures per 15 minutes for one name from one address.
  if (select count(*) from public.kohbor_login_attempts
        where kind = 'login' and not ok and name_hash = p_name_hash and ip_hash = p_ip_hash
          and at > now() - interval '15 minutes') >= 5 then
    return null;
  end if;
  -- 30 failures per 15 minutes from one address.
  if (select count(*) from public.kohbor_login_attempts
        where kind = 'login' and not ok and ip_hash = p_ip_hash and at > now() - interval '15 minutes') >= 30 then
    return null;
  end if;
  -- 20 failures per hour for one name, unless this address has signed in to that name before.
  v_known := exists (select 1 from public.kohbor_login_attempts
                       where kind = 'login' and ok and name_hash = p_name_hash and ip_hash = p_ip_hash);
  if not v_known and (select count(*) from public.kohbor_login_attempts
        where kind = 'login' and not ok and name_hash = p_name_hash and at > now() - interval '1 hour') >= 20 then
    return null;
  end if;
  insert into public.kohbor_login_attempts (kind, name_hash, ip_hash) values ('login', p_name_hash, p_ip_hash)
    returning id into v_id;
  return v_id;
end;
$$;

-- Name-availability checks: 20 per hour per signed-in account.
create function public.kohbor_name_check_begin(p_user_hash text)
returns boolean
language plpgsql
security definer
set search_path = ''
as $$
begin
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtext('kohbor_check:' || p_user_hash));
  if (select count(*) from public.kohbor_login_attempts
        where kind = 'check' and name_hash = p_user_hash and at > now() - interval '1 hour') >= 20 then
    return false;
  end if;
  insert into public.kohbor_login_attempts (kind, name_hash, ip_hash) values ('check', p_user_hash, '');
  return true;
end;
$$;

revoke all on function public.kohbor_login_begin(text, text) from public, anon, authenticated;
revoke all on function public.kohbor_name_check_begin(text) from public, anon, authenticated;
grant execute on function public.kohbor_login_begin(text, text) to service_role;
grant execute on function public.kohbor_name_check_begin(text) to service_role;

-- Before User Created hook: only Google may create an account.
create function public.kohbor_before_user_created(event jsonb)
returns jsonb
language plpgsql
set search_path = ''
as $$
begin
  if coalesce(event -> 'user' -> 'app_metadata' ->> 'provider', '') = 'google' then
    return '{}'::jsonb;
  end if;
  return jsonb_build_object('error', jsonb_build_object('http_code', 403, 'message', 'Sign up with Google on the Kohbor website.'));
end;
$$;

revoke all on function public.kohbor_before_user_created(jsonb) from public, anon, authenticated;
grant usage on schema public to supabase_auth_admin;
grant execute on function public.kohbor_before_user_created(jsonb) to supabase_auth_admin;
