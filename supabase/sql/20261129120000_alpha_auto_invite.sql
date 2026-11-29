-- Automatic alpha invites. The Vault token is generated in the database and never returned.
create schema if not exists extensions;
create extension if not exists pg_net with schema extensions;
create extension if not exists pg_cron with schema pg_catalog;
grant usage on schema cron to postgres;
grant all privileges on all tables in schema cron to postgres;

create table if not exists public.alpha_auto_invite (
  singleton boolean primary key default true check (singleton),
  enabled boolean not null default false,
  daily_cap integer not null default 20 check (daily_cap between 1 and 400),
  updated_at timestamptz not null default now(),
  last_run_at timestamptz,
  last_sent integer check (last_sent is null or last_sent >= 0),
  last_failed integer check (last_failed is null or last_failed >= 0),
  last_error text check (last_error is null or last_error ~ '^[a-z0-9_]{1,64}$')
);
alter table public.alpha_auto_invite enable row level security;
revoke all on public.alpha_auto_invite from public, anon, authenticated;
insert into public.alpha_auto_invite (singleton) values (true) on conflict (singleton) do nothing;

-- Admin-facing functions also verify the signed-in user against alpha_admins.
create or replace function public.alpha_admin_get_auto_invite(p_admin uuid)
returns table (
  enabled boolean,
  daily_cap integer,
  updated_at timestamptz,
  last_run_at timestamptz,
  last_sent integer,
  last_failed integer,
  last_error text
)
language plpgsql
security definer
set search_path = ''
as $$
begin
  perform public.alpha_admin_check(p_admin);
  return query
    select s.enabled, s.daily_cap, s.updated_at, s.last_run_at, s.last_sent, s.last_failed, s.last_error
      from public.alpha_auto_invite s
     where s.singleton;
end;
$$;

create or replace function public.alpha_admin_set_auto_invite(p_admin uuid, p_enabled boolean, p_daily_cap integer)
returns table (
  enabled boolean,
  daily_cap integer,
  updated_at timestamptz,
  last_run_at timestamptz,
  last_sent integer,
  last_failed integer,
  last_error text
)
language plpgsql
security definer
set search_path = ''
as $$
begin
  perform public.alpha_admin_check(p_admin);
  if p_enabled is null or p_daily_cap is null or p_daily_cap < 1 or p_daily_cap > 400 then
    raise exception 'bad_request' using errcode = '22023';
  end if;
  insert into public.alpha_auto_invite as s (singleton, enabled, daily_cap, updated_at)
  values (true, p_enabled, p_daily_cap, now())
  on conflict (singleton) do update
    set enabled = excluded.enabled,
        daily_cap = excluded.daily_cap,
        updated_at = now();
  return query
    select s.enabled, s.daily_cap, s.updated_at, s.last_run_at, s.last_sent, s.last_failed, s.last_error
      from public.alpha_auto_invite s
     where s.singleton;
end;
$$;

-- The scheduled Edge Function authenticates with this Vault-held, fixed-length random token.
do $$
begin
  if not exists (select 1 from vault.secrets s where s.name = 'alpha_auto_invite_token') then
    perform vault.create_secret(
      encode(extensions.gen_random_bytes(32), 'hex'),
      'alpha_auto_invite_token',
      'Cron credential for the alpha-auto-invite Edge Function'
    );
  end if;
end;
$$;

create or replace function public.alpha_auto_invite_check_token(p_token text)
returns boolean
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_secret text;
  v_token_bytes bytea;
  v_secret_bytes bytea;
  v_diff integer := 0;
  i integer;
begin
  if p_token is null or length(p_token) <> 64 then return false; end if;
  select s.decrypted_secret into v_secret
    from vault.decrypted_secrets s
   where s.name = 'alpha_auto_invite_token';
  if v_secret is null then return false; end if;
  v_token_bytes := convert_to(p_token, 'UTF8');
  v_secret_bytes := convert_to(v_secret, 'UTF8');
  if length(v_token_bytes) <> length(v_secret_bytes) then return false; end if;
  for i in 0..length(v_secret_bytes) - 1 loop
    v_diff := v_diff | (get_byte(v_token_bytes, i) # get_byte(v_secret_bytes, i));
  end loop;
  return v_diff = 0;
end;
$$;

-- The returned batch is in queue order and cannot exceed the remaining rolling 24-hour cap.
create or replace function public.alpha_auto_invite_batch()
returns table (user_id uuid, email text, name text)
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_limit integer;
begin
  select greatest(s.daily_cap::bigint - (
           select count(*)
             from public.alpha_download_links l
            where l.label = 'auto-invite'
              and l.created_at >= now() - interval '24 hours'
         ), 0)::integer
    into v_limit
    from public.alpha_auto_invite s
   where s.singleton and s.enabled;
  if not found or v_limit <= 0 then return; end if;

  return query
    select w.user_id,
           u.email::text,
           coalesce(u.raw_user_meta_data->>'full_name', u.raw_user_meta_data->>'name')
      from public.alpha_waitlist w
      join auth.users u on u.id = w.user_id
     where w.invited_at is null
       and u.email is not null
       and not exists (select 1 from public.alpha_admins a where a.user_id = w.user_id)
     order by w.joined_at, w.user_id
     limit v_limit;
end;
$$;

-- Issue a personal link and label it so the rolling daily-cap count can find every attempt.
create or replace function public.alpha_auto_issue_link(p_user uuid, p_link_hash text)
returns table (id bigint)
language plpgsql
security definer
set search_path = ''
as $$
begin
  if p_user is null or p_link_hash is null or p_link_hash !~ '^[0-9a-f]{64}$' then
    raise exception 'bad_request' using errcode = '22023';
  end if;
  if not exists (
    select 1
      from public.alpha_waitlist w
     where w.user_id = p_user
       and w.invited_at is null
       and not exists (select 1 from public.alpha_admins a where a.user_id = w.user_id)
  ) then
    return;
  end if;
  update public.alpha_download_links l
     set revoked = true
   where l.user_id = p_user and not l.revoked;
  return query
    insert into public.alpha_download_links (link_hash, label, user_id)
    values (p_link_hash, 'auto-invite', p_user)
    returning alpha_download_links.id;
end;
$$;

-- Revoke only a link created by the automatic path.
create or replace function public.alpha_auto_revoke_link(p_link_id bigint)
returns void
language plpgsql
security definer
set search_path = ''
as $$
begin
  update public.alpha_download_links l
     set revoked = true
   where l.id = p_link_id and l.label = 'auto-invite';
end;
$$;

create or replace function public.alpha_auto_set_invited(p_user uuid)
returns table (user_id uuid, invited_at timestamptz)
language plpgsql
security definer
set search_path = ''
as $$
begin
  return query
    update public.alpha_waitlist w
       set invited_at = now()
     where w.user_id = p_user
       and w.invited_at is null
       and not exists (select 1 from public.alpha_admins a where a.user_id = w.user_id)
    returning w.user_id, w.invited_at;
end;
$$;

create or replace function public.alpha_auto_record_run(p_sent integer, p_failed integer, p_error text)
returns void
language plpgsql
security definer
set search_path = ''
as $$
begin
  if p_sent is null or p_failed is null or p_sent < 0 or p_failed < 0
     or (p_error is not null and p_error !~ '^[a-z0-9_]{1,64}$') then
    raise exception 'bad_request' using errcode = '22023';
  end if;
  update public.alpha_auto_invite s
     set last_run_at = now(),
         last_sent = p_sent,
         last_failed = p_failed,
         last_error = p_error,
         updated_at = now()
   where s.singleton;
end;
$$;

revoke all on function public.alpha_admin_get_auto_invite(uuid) from public, anon, authenticated;
revoke all on function public.alpha_admin_set_auto_invite(uuid, boolean, integer) from public, anon, authenticated;
revoke all on function public.alpha_auto_invite_check_token(text) from public, anon, authenticated;
revoke all on function public.alpha_auto_invite_batch() from public, anon, authenticated;
revoke all on function public.alpha_auto_issue_link(uuid, text) from public, anon, authenticated;
revoke all on function public.alpha_auto_revoke_link(bigint) from public, anon, authenticated;
revoke all on function public.alpha_auto_set_invited(uuid) from public, anon, authenticated;
revoke all on function public.alpha_auto_record_run(integer, integer, text) from public, anon, authenticated;
grant execute on function public.alpha_admin_get_auto_invite(uuid) to service_role;
grant execute on function public.alpha_admin_set_auto_invite(uuid, boolean, integer) to service_role;
grant execute on function public.alpha_auto_invite_check_token(text) to service_role;
grant execute on function public.alpha_auto_invite_batch() to service_role;
grant execute on function public.alpha_auto_issue_link(uuid, text) to service_role;
grant execute on function public.alpha_auto_revoke_link(bigint) to service_role;
grant execute on function public.alpha_auto_set_invited(uuid) to service_role;
grant execute on function public.alpha_auto_record_run(integer, integer, text) to service_role;

-- Re-running the migration replaces the named job without changing any other cron jobs.
do $$
declare
  v_job_id bigint;
begin
  for v_job_id in select j.jobid from cron.job j where j.jobname = 'alpha-auto-invite' loop
    perform cron.unschedule(v_job_id);
  end loop;
end;
$$;

select cron.schedule(
  'alpha-auto-invite',
  '7 * * * *',
  $job$
    select net.http_post(
      url := 'https://wmmvawvfnwdfzxvumlfc.supabase.co/functions/v1/alpha-auto-invite',
      headers := jsonb_build_object(
        'Content-Type', 'application/json',
        'x-auto-invite-token', (select s.decrypted_secret from vault.decrypted_secrets s where s.name = 'alpha_auto_invite_token')
      ),
      body := '{}'::jsonb
    );
  $job$
);
