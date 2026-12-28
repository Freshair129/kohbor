-- NOT applied. Automatic invites: record the result of each link, count only mail that went out (or may
-- have gone out) against the daily cap, and stop trying a person after 3 refused mails (owner, A-18).
-- Needs no change in the alpha-auto-invite function: its existing calls report the results.

-- 'sent' and 'failed' are reported by the runner. Null means unknown: a link made before this migration, or
-- a run that ended before it could report. An unknown mail may have gone out.
alter table public.alpha_download_links
  add column mail_result text check (mail_result in ('sent', 'failed'));

-- Automatic links made before this time are ignored when deciding whether to try the person. "Back to queue"
-- on the admin page sets it to now. For people already in the queue every earlier link counts, so nobody whose
-- link still works is mailed again.
alter table public.alpha_waitlist
  add column auto_invite_from timestamptz not null default '-infinity';
alter table public.alpha_waitlist alter column auto_invite_from set default now();

-- May this waiting person get an automatic mail now?
-- No while a link of theirs is not revoked: its mail went out or may have gone out.
-- No after 3 failed mails. After the first failure wait 1 hour, after the second 24 hours, so that a bad day
-- at the mail service does not use up everyone's tries.
create function public.alpha_auto_invite_ready(p_user uuid, p_from timestamptz)
returns boolean
language sql
stable
security definer
set search_path = ''
as $$
  select coalesce(bool_and(l.revoked), true)
     and count(*) filter (where l.mail_result = 'failed') < 3
     and coalesce(max(l.created_at) filter (where l.mail_result = 'failed')
           + case when count(*) filter (where l.mail_result = 'failed') = 1
                  then interval '1 hour' else interval '24 hours' end <= now(), true)
    from public.alpha_download_links l
   where l.user_id = p_user and l.label = 'auto-invite' and l.created_at >= p_from;
$$;
revoke all on function public.alpha_auto_invite_ready(uuid, timestamptz) from public, anon, authenticated;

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
              and l.mail_result is distinct from 'failed'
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
       and public.alpha_auto_invite_ready(w.user_id, w.auto_invite_from)
     order by w.joined_at, w.user_id
     limit v_limit;
end;
$$;

-- Issue a personal link. No row when the person is no longer due, for example because an overlapping run took
-- them first; the row lock makes the second run wait and then see the first run's link.
create or replace function public.alpha_auto_issue_link(p_user uuid, p_link_hash text)
returns table (id bigint)
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_from timestamptz;
begin
  if p_user is null or p_link_hash is null or p_link_hash !~ '^[0-9a-f]{64}$' then
    raise exception 'bad_request' using errcode = '22023';
  end if;
  select w.auto_invite_from into v_from
    from public.alpha_waitlist w
   where w.user_id = p_user
     and w.invited_at is null
     and not exists (select 1 from public.alpha_admins a where a.user_id = w.user_id)
     for update of w;
  if not found or not public.alpha_auto_invite_ready(p_user, v_from) then return; end if;
  update public.alpha_download_links l
     set revoked = true
   where l.user_id = p_user and not l.revoked;
  return query
    insert into public.alpha_download_links (link_hash, label, user_id)
    values (p_link_hash, 'auto-invite', p_user)
    returning alpha_download_links.id;
end;
$$;

-- The runner calls this only when the mail for the link failed.
create or replace function public.alpha_auto_revoke_link(p_link_id bigint)
returns void
language plpgsql
security definer
set search_path = ''
as $$
begin
  update public.alpha_download_links l
     set revoked = true, mail_result = coalesce(l.mail_result, 'failed')
   where l.id = p_link_id and l.label = 'auto-invite';
end;
$$;

-- The runner calls this only after the mail went out, so the person's newest automatic link is 'sent' even
-- when an admin marked the person invited in the meantime.
create or replace function public.alpha_auto_set_invited(p_user uuid)
returns table (user_id uuid, invited_at timestamptz)
language plpgsql
security definer
set search_path = ''
as $$
begin
  update public.alpha_download_links l
     set mail_result = 'sent'
   where l.id = (select max(n.id) from public.alpha_download_links n
                  where n.user_id = p_user and n.label = 'auto-invite')
     and l.mail_result is null;
  return query
    update public.alpha_waitlist w
       set invited_at = now()
     where w.user_id = p_user
       and w.invited_at is null
       and not exists (select 1 from public.alpha_admins a where a.user_id = w.user_id)
    returning w.user_id, w.invited_at;
end;
$$;

-- The admin page's link list also returns the result, so that the page can count the cap as the batch does.
drop function public.alpha_admin_links(uuid);
create function public.alpha_admin_links(p_admin uuid)
returns table (id bigint, label text, revoked boolean, created_at timestamptz, downloads integer, last_used_at timestamptz, mail_result text)
language plpgsql
security definer
set search_path = ''
as $$
begin
  perform public.alpha_admin_check(p_admin);
  return query
    select l.id, l.label, l.revoked, l.created_at, l.downloads, l.last_used_at, l.mail_result
      from public.alpha_download_links l
     order by l.id;
end;
$$;
revoke all on function public.alpha_admin_links(uuid) from public, anon, authenticated;
grant execute on function public.alpha_admin_links(uuid) to service_role;

-- Mark people invited (p_invited true) or back in the queue (false). Returns the rows changed.
create or replace function public.alpha_admin_set_invited(p_admin uuid, p_users uuid[], p_invited boolean)
returns table (user_id uuid, invited_at timestamptz)
language plpgsql
security definer
set search_path = ''
as $$
begin
  perform public.alpha_admin_check(p_admin);
  if p_users is null or cardinality(p_users) = 0 or cardinality(p_users) > 500 then
    raise exception 'bad_request' using errcode = '22023';
  end if;
  return query
    update public.alpha_waitlist w
       set invited_at = case when p_invited then coalesce(w.invited_at, now()) end,
           auto_invite_from = case when p_invited then w.auto_invite_from else now() end
     where w.user_id = any (p_users)
    returning w.user_id, w.invited_at;
end;
$$;
