-- One row per successful use of a personal download link, so the dashboard can count downloads by day.
-- Earlier downloads are only a counter on the link and cannot be split by day.
create table public.alpha_download_events (
  id bigint generated always as identity primary key,
  link_id bigint not null references public.alpha_download_links (id) on delete cascade,
  user_id uuid references auth.users (id) on delete set null,
  at timestamptz not null default now()
);
create index alpha_download_events_at_idx on public.alpha_download_events (at);
alter table public.alpha_download_events enable row level security;
revoke all on public.alpha_download_events from anon, authenticated;

create or replace function public.use_alpha_download_link(p_link_hash text)
returns table (id bigint)
language sql
security definer
set search_path = ''
as $$
  with used as (
    update public.alpha_download_links l
       set downloads = l.downloads + 1, last_used_at = now()
     where l.link_hash = p_link_hash and not l.revoked
    returning l.id, l.user_id
  ), logged as (
    insert into public.alpha_download_events (link_id, user_id)
    select u.id, u.user_id from used u
  )
  select u.id from used u;
$$;

create function public.alpha_admin_download_stats(p_admin uuid, p_since timestamptz)
returns table (events jsonb, first_download timestamptz)
language plpgsql
security definer
set search_path = ''
as $$
begin
  perform public.alpha_admin_check(p_admin);
  return query
    select
      coalesce((select jsonb_agg(jsonb_build_object('at', e.at) order by e.at)
                  from public.alpha_download_events e where e.at >= p_since), '[]'::jsonb),
      (select min(e.at) from public.alpha_download_events e);
end;
$$;
revoke all on function public.alpha_admin_download_stats(uuid, timestamptz) from public, anon, authenticated;
grant execute on function public.alpha_admin_download_stats(uuid, timestamptz) to service_role;
