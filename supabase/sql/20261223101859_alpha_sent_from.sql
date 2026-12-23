-- Which mailbox sent each invitation. Links sent before this have no sender on record.
alter table public.alpha_download_links add column sent_from text check (char_length(sent_from) <= 254);

-- Called after a mail has gone out, for that person's newest link that still works.
create function public.alpha_mark_sent_from(p_user uuid, p_from text)
returns void
language sql
security definer
set search_path = ''
as $$
  update public.alpha_download_links l
     set sent_from = p_from
   where l.id = (select max(n.id) from public.alpha_download_links n where n.user_id = p_user and not n.revoked);
$$;
revoke all on function public.alpha_mark_sent_from(uuid, text) from public, anon, authenticated;
grant execute on function public.alpha_mark_sent_from(uuid, text) to service_role;

-- The queue also returns the sender of the person's latest recorded mail.
drop function public.alpha_admin_queue(uuid);
create function public.alpha_admin_queue(p_admin uuid)
returns table (user_id uuid, queue_no bigint, email text, name text, joined_at timestamptz, invited_at timestamptz, downloads bigint, sent_from text, mailed boolean)
language plpgsql
security definer
set search_path = ''
as $$
begin
  perform public.alpha_admin_check(p_admin);
  return query
    select w.user_id,
           row_number() over (order by w.joined_at, w.user_id),
           u.email::text,
           coalesce(u.raw_user_meta_data->>'full_name', u.raw_user_meta_data->>'name'),
           w.joined_at,
           w.invited_at,
           coalesce((select sum(l.downloads) from public.alpha_download_links l where l.user_id = w.user_id), 0)::bigint,
           (select l.sent_from from public.alpha_download_links l
             where l.user_id = w.user_id and l.sent_from is not null order by l.id desc limit 1),
           exists (select 1 from public.alpha_download_links l where l.user_id = w.user_id)
      from public.alpha_waitlist w
      join auth.users u on u.id = w.user_id
     order by w.joined_at, w.user_id;
end;
$$;
revoke all on function public.alpha_admin_queue(uuid) from public, anon, authenticated;
grant execute on function public.alpha_admin_queue(uuid) to service_role;
