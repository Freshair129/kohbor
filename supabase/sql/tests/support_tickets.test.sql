-- Run against an EMPTY throwaway Postgres only: it creates a stand-in for Supabase's auth schema.
-- psql -v ON_ERROR_STOP=1 -f supabase/sql/tests/support_tickets.test.sql   (from the repository root)
create role anon; create role authenticated; create role service_role;
grant usage on schema public to anon, authenticated, service_role;
create schema auth;
create table auth.users (id uuid primary key, email text, raw_user_meta_data jsonb);
grant usage on schema auth to authenticated, anon, service_role;

\i supabase/sql/20261126102344_alpha_waitlist.sql
\i supabase/sql/20261126133502_alpha_admin.sql
\i supabase/sql/20261224020000_support_tickets.sql

-- a, b: invited. c: in the queue only. d: admin.
insert into auth.users (id, email)
  select ('00000000-0000-0000-0000-00000000000' || x)::uuid, x || '@example.test' from unnest(array['a','b','c','d']) x;
insert into public.alpha_waitlist (user_id, invited_at) values
  ('00000000-0000-0000-0000-00000000000a', now()), ('00000000-0000-0000-0000-00000000000b', now()),
  ('00000000-0000-0000-0000-00000000000c', null);
insert into public.alpha_admins (user_id) values ('00000000-0000-0000-0000-00000000000d');

create function pg_temp.mk(p_user text, p_ref text, p_sha text default 'a', p_type text default 'bug') returns jsonb
language sql as $$
  select public.support_create(('00000000-0000-0000-0000-00000000000' || p_user)::uuid, 1, p_ref, repeat(p_sha, 64), p_type,
    'audio', 'No alert', '<script>alert(1)</script>', '0.4.0-alpha.9', 'en', '{"commit":"unknown"}')
$$;

set role service_role;
do $$
declare a uuid := '00000000-0000-0000-0000-00000000000a'; b uuid := '00000000-0000-0000-0000-00000000000b';
  d uuid := '00000000-0000-0000-0000-00000000000d'; r jsonb; no text; path text; m uuid := gen_random_uuid();
begin
  assert public.support_allowed(a) and public.support_allowed(d), 'invited and admin';
  assert not public.support_allowed('00000000-0000-0000-0000-00000000000c'), 'not invited';

  r := pg_temp.mk('a', 'KBR-AAAAAA');
  assert r ->> 'status' = 'ok' and (r ->> 'created')::boolean and r ->> 'ticket_no' = 'KBT-0001', r::text;
  no := r ->> 'ticket_no';
  r := pg_temp.mk('a', 'KBR-AAAAAA');
  assert not (r ->> 'created')::boolean and r ->> 'ticket_no' = no, 'retry';
  assert pg_temp.mk('a', 'KBR-AAAAAA', 'b') ->> 'status' = 'conflict', 'other content';

  -- another account sees nothing, exactly like a missing number
  assert public.support_get(b, no) = public.support_get(b, 'KBT-9999'), 'same answer';
  assert public.support_get(b, no) ->> 'status' = 'not_found';
  assert public.support_reply(b, no, m, 'x', false) ->> 'status' = 'not_found';
  assert public.support_delete(b, no) ->> 'status' = 'not_found';
  assert public.support_attach_reserve(b, no, 1, 'image/png', 9, repeat('c', 64)) ->> 'status' = 'not_found';
  assert public.support_list(b) -> 'tickets' = '[]'::jsonb;

  -- attachments
  r := public.support_attach_reserve(a, no, 1, 'image/png', 9, repeat('c', 64));
  path := r ->> 'path';
  assert (r ->> 'reserved')::boolean and path ~ '^[0-9]+/[0-9a-f-]{36}\.png$', r::text;
  r := public.support_attach_reserve(a, no, 1, 'image/png', 9, repeat('c', 64));
  assert r ->> 'path' = path and not (r ->> 'reserved')::boolean, 'idempotent';
  assert public.support_attach_reserve(a, no, 1, 'image/png', 9, repeat('e', 64)) ->> 'status' = 'conflict';
  assert not (r ->> 'confirmed')::boolean;
  assert public.support_attach_confirm(path);
  assert (public.support_attach_reserve(a, no, 1, 'image/png', 9, repeat('c', 64)) ->> 'confirmed')::boolean, 'confirmed';
  assert not public.support_attach_confirm('no/such.png');
  assert public.support_list(a) #>> '{tickets,0,report_ref}' = 'KBR-AAAAAA';

  -- admin: transitions and rules
  assert public.support_admin_update(d, no, '{"status":"in_progress"}') ->> 'reason' = 'bad_transition';
  assert public.support_admin_update(d, no, '{"status":"triaged","domain":null}') ->> 'reason' = 'need_domain';
  assert public.support_admin_update(d, no, '{"status":"closed"}') ->> 'reason' = 'need_close_reason';
  assert public.support_admin_update(d, no, '{"status":"closed","close_reason":"fixed"}') ->> 'reason' = 'need_fixed_in';
  assert public.support_admin_update(d, no, '{"status":"closed","close_reason":"declined"}') ->> 'reason' = 'need_public_reply';
  assert public.support_admin_update(d, no, '{"close_reason":"answered"}') ->> 'reason' = 'not_closed';
  assert public.support_admin_update(d, no, jsonb_build_object('assignee', a)) ->> 'reason' = 'bad_assignee';
  assert public.support_admin_update(d, no, '{"status":"waiting_reporter"}') ->> 'status' = 'ok';
  assert public.support_admin_update(d, no, '{"status":"closed","close_reason":"no_reply"}') ->> 'reason' = 'too_early';
  assert public.support_admin_update(d, no, jsonb_build_object('severity', 'S2', 'priority', 'P1', 'assignee', d, 'restricted', true)) ->> 'status' = 'ok';
  assert public.support_admin_reply(d, no, 'secret note', 'internal') ->> 'status' = 'ok';
  assert public.support_admin_reply(d, no, 'which device?', 'public') ->> 'status' = 'ok';

  -- the reporter never receives internal notes or admin fields
  assert (public.support_list(a) #>> '{tickets,0,unread}')::boolean, 'unread';
  r := public.support_get(a, no);
  assert r::text !~ 'secret note|severity|priority|assignee|restricted|duplicate_of|domain', r::text;
  assert jsonb_array_length(r -> 'messages') = 1 and r #>> '{messages,0,author}' = 'staff';
  assert not (r #>> '{ticket,unread}')::boolean and (r #>> '{ticket,image_count}')::int = 1;

  -- a reply ends the wait; a resend is stored once
  assert public.support_reply(a, no, m, 'the headset', false) ->> 'status' = 'ok';
  assert public.support_reply(a, no, m, 'the headset', false) ->> 'status' = 'ok', 'resend';
  assert public.support_reply(a, no, m, 'other', false) ->> 'status' = 'conflict';
  assert public.support_get(a, no) #>> '{ticket,status}' = 'triaged';
  assert public.support_reply(a, no, gen_random_uuid(), 'again', true) ->> 'status' = 'conflict', 'reopen of an open ticket';

  -- close, reopen
  assert public.support_admin_update(d, no, '{"status":"closed","close_reason":"fixed","fixed_in":"0.4.0-alpha.10"}') ->> 'status' = 'ok';
  assert public.support_reply(a, no, gen_random_uuid(), 'x', false) ->> 'status' = 'conflict', 'closed';
  assert public.support_admin_update(d, no, '{"status":"new"}') ->> 'reason' = 'bad_transition', 'admin does not reopen';
  assert public.support_reply(a, no, gen_random_uuid(), 'still broken', true) ->> 'status' = 'ok';
  r := public.support_get(a, no);
  assert r #>> '{ticket,status}' = 'new' and r #> '{ticket,close_reason}' = 'null' and r #> '{ticket,fixed_in}' = 'null';

  -- suggestion has no severity; duplicate needs a real other ticket
  r := pg_temp.mk('a', 'KBR-BBBBBB', 'a', 'suggestion');
  assert public.support_admin_update(d, r ->> 'ticket_no', '{"severity":"S3"}') ->> 'reason' = 'no_severity';
  assert public.support_admin_update(d, r ->> 'ticket_no', jsonb_build_object('status', 'closed', 'close_reason', 'duplicate', 'duplicate_of', r ->> 'ticket_no')) ->> 'reason' = 'bad_duplicate';
  assert public.support_admin_update(d, r ->> 'ticket_no', jsonb_build_object('status', 'closed', 'close_reason', 'duplicate', 'duplicate_of', no)) ->> 'status' = 'ok';
  assert public.support_admin_get(d, r ->> 'ticket_no') #>> '{ticket,duplicate_of}' = no;

  r := public.support_admin_get(d, no);
  assert r #>> '{ticket,reporter_email}' = 'a@example.test' and r::text ~ 'secret note' and jsonb_array_length(r -> 'events') > 3;
  assert public.support_admin_image(d, no, 1) ->> 'path' = path;
  assert public.support_admin_image(d, no, 2) ->> 'status' = 'not_found';
  assert jsonb_array_length(public.support_admin_list(d, null, null, null, null, false) -> 'tickets') = 2;
  assert jsonb_array_length(public.support_admin_list(d, 'new', 'events-audio', 'bug', 'S2', false) -> 'tickets') = 1;

  -- non-admins are refused
  begin perform public.support_admin_list(a, null, null, null, null, false); assert false, 'not admin';
  exception when insufficient_privilege then null; end;
  begin perform public.support_admin_get(a, no); assert false, 'not admin';
  exception when insufficient_privilege then null; end;

  -- delete removes every child row and records the object
  r := public.support_delete(a, no);
  assert r -> 'paths' = jsonb_build_array(path), r::text;
  assert public.support_orphans_list(10) = jsonb_build_array(path);
  perform public.support_orphans_done(array[path]);
  assert public.support_orphans_list(10) = '[]'::jsonb;
  assert public.support_get(a, no) ->> 'status' = 'not_found';
  -- a queued copy of the deleted ticket is refused, same or other content
  assert pg_temp.mk('a', 'KBR-AAAAAA') = '{"status":"deleted"}', 'tombstone';
  assert pg_temp.mk('a', 'KBR-AAAAAA', 'f') ->> 'status' = 'deleted';
  perform public.support_orphan_add('q/q.png');
  perform public.support_orphan_add('q/q.png');
  assert public.support_orphans_list(10) = '["q/q.png"]';
  perform public.support_orphans_done(array['q/q.png']);
  -- an admin delete leaves one too
  r := pg_temp.mk('a', 'KBR-HHHHHH');
  assert public.support_admin_delete(d, r ->> 'ticket_no') ->> 'status' = 'ok';
  assert pg_temp.mk('a', 'KBR-HHHHHH') ->> 'status' = 'deleted';
end $$;

-- the two extra tickets above must not count against the quota checks below
reset role;
update support.daily_counters set n = n - 1 where kind = 'ticket' and key in ('', '00000000-0000-0000-0000-00000000000a');
set role service_role;

-- quotas: a has used 2 of 5 today; deleting gave nothing back
do $$
declare a uuid := '00000000-0000-0000-0000-00000000000a'; r jsonb;
begin
  for i in 1..3 loop
    assert pg_temp.mk('a', 'KBR-CCCCC' || i) ->> 'status' = 'ok';
  end loop;
  r := pg_temp.mk('a', 'KBR-DDDDDD');
  assert r ->> 'status' = 'limit', r::text;
  r := public.support_list(a);
  for i in 1..17 loop
    assert public.support_reply(a, r #>> '{tickets,0,ticket_no}', gen_random_uuid(), 'more', false) ->> 'status' in ('ok', 'conflict');
  end loop;
end $$;
do $$
declare a uuid := '00000000-0000-0000-0000-00000000000a'; no text; i int := 0; s text;
begin
  no := public.support_list(a) #>> '{tickets,0,ticket_no}';
  loop
    s := public.support_reply(a, no, gen_random_uuid(), 'more', false) ->> 'status';
    exit when s <> 'ok';
    i := i + 1; assert i <= 20, 'message cap';
  end loop;
  assert s = 'limit', s;
end $$;
reset role;

update support.limits set value = 2 where key = 'open_tickets_per_user';
set role service_role;
do $$ begin
  assert pg_temp.mk('b', 'KBR-EEEEE1') ->> 'status' = 'ok';
  assert pg_temp.mk('b', 'KBR-EEEEE2') ->> 'status' = 'ok';
  assert pg_temp.mk('b', 'KBR-EEEEE3') ->> 'status' = 'limit', 'open cap';
end $$;
reset role;
update support.limits set value = 20 where key = 'open_tickets_per_user';
update support.limits set value = 1 where key = 'tickets_per_day';
set role service_role;
do $$ begin assert pg_temp.mk('b', 'KBR-EEEEE4') ->> 'status' = 'limit', 'service cap'; end $$;
reset role;

-- reopen counts against the open-ticket limit: b closes one of two, then the limit drops to 1
update support.limits set value = 100 where key = 'tickets_per_day';
set role service_role;
do $$
declare b uuid := '00000000-0000-0000-0000-00000000000b'; no text;
begin
  no := public.support_list(b) #>> '{tickets,0,ticket_no}';
  assert public.support_admin_update('00000000-0000-0000-0000-00000000000d', no, '{"status":"closed","close_reason":"answered"}') ->> 'status' = 'ok';
end $$;
reset role;
update support.limits set value = 1 where key = 'open_tickets_per_user';
set role service_role;
do $$
declare b uuid := '00000000-0000-0000-0000-00000000000b'; no text;
begin
  select t ->> 'ticket_no' into no from jsonb_array_elements(public.support_list(b) -> 'tickets') t where t ->> 'status' = 'closed';
  assert public.support_reply(b, no, gen_random_uuid(), 'again', true) ->> 'status' = 'limit', 'reopen over the cap';
  assert public.support_get(b, no) #>> '{ticket,status}' = 'closed';
end $$;
reset role;
update support.limits set value = 20 where key = 'open_tickets_per_user';
set role service_role;
do $$
declare b uuid := '00000000-0000-0000-0000-00000000000b'; no text;
begin
  select t ->> 'ticket_no' into no from jsonb_array_elements(public.support_list(b) -> 'tickets') t where t ->> 'status' = 'closed';
  assert public.support_reply(b, no, gen_random_uuid(), 'again', true) ->> 'status' = 'ok';
end $$;
reset role;

-- clients reach nothing
set role authenticated;
do $$ begin
  begin perform public.support_list('00000000-0000-0000-0000-00000000000a'); assert false, 'users refused';
  exception when insufficient_privilege then null; end;
  begin perform * from support.tickets; assert false, 'table closed';
  exception when insufficient_privilege then null; end;
end $$;
reset role;
set role anon;
do $$ begin
  begin perform public.support_prune(); assert false, 'anon refused';
  exception when insufficient_privilege then null; end;
  begin perform public.support_admin_list('00000000-0000-0000-0000-00000000000d', null, null, null, null, false); assert false, 'anon refused';
  exception when insufficient_privilege then null; end;
end $$;
reset role;
do $$ begin
  assert (select bool_and(relrowsecurity) from pg_class c join pg_namespace n on n.oid = c.relnamespace
           where n.nspname = 'support' and c.relkind = 'r'), 'RLS on every table';
  assert not exists (select 1 from pg_policies where schemaname = 'support'), 'no policy';
  assert (select count(*) from support.read_log where action = 'image') = 1, 'image read logged';
  assert (select count(*) from support.read_log where action = 'get') = 2, 'ticket reads logged';
end $$;

-- reopen window, then retention: 90 days drops diagnostics and images, 180 days the ticket
set role service_role;
do $$ begin
  perform public.support_admin_update('00000000-0000-0000-0000-00000000000d',
    public.support_list('00000000-0000-0000-0000-00000000000b') #>> '{tickets,0,ticket_no}', '{"status":"closed","close_reason":"answered"}');
  assert public.support_attach_reserve('00000000-0000-0000-0000-00000000000b', 'KBT-0099', 1, 'image/png', 9, repeat('c', 64)) ->> 'status' = 'not_found';
end $$;
reset role;
update support.tickets set closed_at = now() - interval '31 days' where reporter_id = '00000000-0000-0000-0000-00000000000b' and status = 'closed';
insert into support.attachments (ticket_id, position, object_path, mime, bytes, sha256)
  select id, 1, 'x/y.png', 'image/png', 9, repeat('c', 64) from support.tickets
   where reporter_id = '00000000-0000-0000-0000-00000000000b' and status = 'closed';
do $$
declare no text := (select ticket_no from support.tickets where reporter_id = '00000000-0000-0000-0000-00000000000b' and status = 'closed'); r jsonb;
begin
  assert support.add_reply('00000000-0000-0000-0000-00000000000b', no, gen_random_uuid(), 'x', true) ->> 'status' = 'too_late';
  r := support.prune(now() + interval '1 day');
  assert (r ->> 'tickets')::int = 0 and (r ->> 'attachments')::int = 0, 'too early to prune';
  r := support.prune(now() + interval '60 days');
  assert (r ->> 'tickets')::int = 0 and (r ->> 'attachments')::int = 1 and (r ->> 'diagnostics')::int >= 1, r::text;
  assert exists (select 1 from support.orphans where object_path = 'x/y.png');
  r := support.prune(now() + interval '150 days');
  assert (r ->> 'tickets')::int >= 1, r::text;
  assert exists (select 1 from support.tickets where status <> 'closed'), 'open tickets stay';
end $$;

-- account deletion cascades; the object path is kept for removal
insert into support.attachments (ticket_id, position, object_path, mime, bytes, sha256)
  select id, 1, 'z/z.png', 'image/png', 9, repeat('c', 64) from support.tickets where reporter_id = '00000000-0000-0000-0000-00000000000a' limit 1;
delete from auth.users where id = '00000000-0000-0000-0000-00000000000a';
do $$ begin
  assert not exists (select 1 from support.tickets where reporter_id = '00000000-0000-0000-0000-00000000000a');
  assert exists (select 1 from support.orphans where object_path = 'z/z.png');
end $$;
set role service_role;
do $$ begin
  assert (public.support_admin_delete_user('00000000-0000-0000-0000-00000000000d', '00000000-0000-0000-0000-00000000000b') ->> 'deleted')::int >= 1;
end $$;
reset role;
-- account deletion takes the tombstones along
do $$ begin
  assert not exists (select 1 from support.tombstones where reporter_id = '00000000-0000-0000-0000-00000000000a'), 'gone with the account';
  assert exists (select 1 from support.tombstones where reporter_id = '00000000-0000-0000-0000-00000000000b'), 'delete_user keeps them';
end $$;
do $$ begin
  perform support.prune(now() + interval '11 months');
  assert exists (select 1 from support.tombstones);
  perform support.prune(now() + interval '13 months');
  assert not exists (select 1 from support.tombstones), 'expired';
end $$;

-- sweep: bucket objects without a row, older than an hour (stand-in for storage.objects)
create schema storage;
create table storage.objects (bucket_id text, name text, created_at timestamptz not null default now());
set role service_role;
do $$ begin assert pg_temp.mk('d', 'KBR-SSSSSS') ->> 'status' = 'ok'; end $$;
reset role;
delete from support.orphans;
insert into support.attachments (ticket_id, position, object_path, mime, bytes, sha256)
  select id, 1, 'kept.png', 'image/png', 9, repeat('c', 64) from support.tickets where report_ref = 'KBR-SSSSSS';
insert into storage.objects values
  ('support-attachments', 'kept.png', now() - interval '2 hours'), ('support-attachments', 'lost.png', now() - interval '2 hours'),
  ('support-attachments', 'uploading.png', now()), ('other-bucket', 'theirs.png', now() - interval '2 hours');
set role service_role;
do $$ begin
  assert (public.support_prune() ->> 'swept')::int = 1;
  assert public.support_orphans_list(10) = '["lost.png"]', public.support_orphans_list(10)::text;
end $$;
reset role;
select 'support_tickets: all checks passed' as result;
