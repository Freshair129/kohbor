-- Run against an EMPTY throwaway Postgres 17 only, from the repository root. The stand-in extensions must be
-- installed first: copy supabase/sql/tests/stub_extensions/* to $(pg_config --sharedir)/extension/
-- psql -v ON_ERROR_STOP=1 -f supabase/sql/tests/alpha_auto_invite.test.sql
create role anon; create role authenticated; create role service_role;
grant usage on schema public to anon, authenticated, service_role;
create schema auth; create schema vault; create schema extensions;
create extension pgcrypto schema extensions;
create table auth.users (id uuid primary key, email text, raw_user_meta_data jsonb);
create table vault.secrets (name text, secret text);
create view vault.decrypted_secrets as select name, secret as decrypted_secret from vault.secrets;
create function vault.create_secret(text, text, text) returns void language sql as $$ insert into vault.secrets values ($2, $1) $$;

\i supabase/sql/20261126102344_alpha_waitlist.sql
\i supabase/sql/20261126133502_alpha_admin.sql
\i supabase/sql/20261126140813_alpha_invite_mail.sql
\i supabase/sql/20261129120000_alpha_auto_invite.sql
\i supabase/sql/20261223101859_alpha_sent_from.sql

create function pg_temp.u(x text) returns uuid language sql as $$ select ('00000000-0000-0000-0000-00000000000' || x)::uuid $$;
insert into auth.users (id, email) select pg_temp.u(x), x || '@example.test' from unnest(array['a','b','c','d','e']) x;
insert into public.alpha_waitlist (user_id, joined_at)
  select pg_temp.u(x), now() - interval '10 days' + n * interval '1 minute' from unnest(array['a','b','c','d']) with ordinality t (x, n);
insert into public.alpha_admins (user_id) values (pg_temp.u('d'));
update public.alpha_auto_invite set enabled = true, daily_cap = 3;
-- Before the migration: c's old link still works, b's was revoked.
insert into public.alpha_download_links (link_hash, label, user_id, created_at)
  values (repeat('9', 64), 'auto-invite', pg_temp.u('c'), now() - interval '2 days');
insert into public.alpha_download_links (link_hash, label, user_id, created_at, revoked)
  values (repeat('8', 64), 'auto-invite', pg_temp.u('b'), now() - interval '2 days', true);

\i supabase/sql/20261228000000_alpha_auto_invite_results.sql

create function pg_temp.due() returns text language sql as
  $$ select coalesce(string_agg(right(user_id::text, 1), '' order by n), '') from public.alpha_auto_invite_batch() with ordinality t (user_id, email, name, n) $$;
create sequence pg_temp.s;
create function pg_temp.issue(x text) returns bigint language sql as
  $$ select id from public.alpha_auto_issue_link(pg_temp.u(x), lpad(nextval('pg_temp.s')::text, 64, '0')) $$;
-- Let time pass for everything recorded so far.
create function pg_temp.pass(i interval) returns void language sql as $$
  update public.alpha_download_links set created_at = created_at - i;
  update public.alpha_waitlist set auto_invite_from = auto_invite_from - i;
$$;

do $$
declare l bigint;
begin
  assert pg_temp.due() = 'ab', 'queue order, no admin, a working old link holds: ' || pg_temp.due();
  perform public.alpha_admin_set_invited(pg_temp.u('d'), array[pg_temp.u('c')], false);
  assert pg_temp.due() = 'abc', 'put back by an admin: ' || pg_temp.due();

  -- A refused mail does not use the cap; the person waits 1 hour, then 24 hours, then is left out.
  l := pg_temp.issue('a'); perform public.alpha_auto_revoke_link(l);
  assert (select revoked and mail_result = 'failed' from public.alpha_download_links where id = l), 'failure recorded';
  assert pg_temp.due() = 'bc', 'waits after the first failure: ' || pg_temp.due();
  assert (select mail_result = 'failed' from public.alpha_admin_links(pg_temp.u('d')) k where k.id = l), 'the admin list shows the result';
  assert pg_temp.issue('a') is null, 'no link while waiting';
  perform pg_temp.pass('59 minutes'); assert pg_temp.due() = 'bc', '59 minutes';
  perform pg_temp.pass('2 minutes'); assert pg_temp.due() = 'abc', 'second try after 1 hour';
  l := pg_temp.issue('a'); perform public.alpha_auto_revoke_link(l);
  perform pg_temp.pass('2 hours'); assert pg_temp.due() = 'bc', 'waits longer after the second failure';
  perform pg_temp.pass('23 hours'); assert pg_temp.due() = 'abc', 'third try after 24 hours';
  l := pg_temp.issue('a'); perform public.alpha_auto_revoke_link(l);
  perform pg_temp.pass('90 days'); assert pg_temp.due() = 'bc', 'left out after 3 failures';
  assert pg_temp.issue('a') is null, 'no fourth link';

  -- "Back to queue" gives new tries.
  perform public.alpha_admin_set_invited(pg_temp.u('d'), array[pg_temp.u('a')], false);
  assert pg_temp.due() = 'abc', 'back to queue: ' || pg_temp.due();

  -- A sent mail uses the cap and marks the person.
  l := pg_temp.issue('b');
  assert pg_temp.due() = 'ac', 'no second mail while the result is unknown';
  assert pg_temp.issue('b') is null, 'an overlapping run gets no link';
  assert (select count(*) from public.alpha_auto_set_invited(pg_temp.u('b'))) = 1, 'marked';
  assert (select count(*) from public.alpha_auto_set_invited(pg_temp.u('b'))) = 0, 'a repeated mark is harmless';
  assert (select mail_result = 'sent' and not revoked from public.alpha_download_links where id = l), 'sent recorded';
  perform public.alpha_auto_revoke_link(l);
  assert (select mail_result from public.alpha_download_links where id = l) = 'sent', 'a result is not overwritten';

  -- An unknown result uses the cap too, and that person gets no other mail however long it takes.
  l := pg_temp.issue('c');
  update public.alpha_auto_invite set daily_cap = 2;
  assert pg_temp.due() = '', 'cap of 2 used by one sent and one unknown: ' || pg_temp.due();
  update public.alpha_auto_invite set daily_cap = 3;
  assert pg_temp.due() = 'a', 'one place left';
  perform pg_temp.pass('30 days');
  assert pg_temp.due() = 'a', 'the unknown person is still held';

  -- The mail went out while an admin marked the person: the result is still recorded.
  perform public.alpha_admin_set_invited(pg_temp.u('d'), array[pg_temp.u('c')], true);
  perform public.alpha_auto_set_invited(pg_temp.u('c'));
  assert (select mail_result from public.alpha_download_links where id = l) = 'sent', 'sent after an admin mark';

  -- Putting an invited person back in the queue mails them again, as before.
  perform public.alpha_admin_set_invited(pg_temp.u('d'), array[pg_temp.u('c')], false);
  assert pg_temp.due() = 'ac', 'invited person put back: ' || pg_temp.due();

  -- A new person can be tried at once; switching off stops everything.
  insert into public.alpha_waitlist (user_id) values (pg_temp.u('e'));
  assert pg_temp.due() = 'ace', 'new person';
  update public.alpha_auto_invite set enabled = false;
  assert pg_temp.due() = '', 'off';
end $$;

-- The runner's role can call its functions; clients cannot.
do $$
declare f text;
begin
  foreach f in array array['alpha_auto_invite_batch()', 'alpha_auto_issue_link(uuid,text)', 'alpha_auto_revoke_link(bigint)',
                           'alpha_auto_set_invited(uuid)', 'alpha_admin_set_invited(uuid,uuid[],boolean)', 'alpha_admin_links(uuid)'] loop
    assert has_function_privilege('service_role', 'public.' || f, 'execute'), f;
    assert not has_function_privilege('anon', 'public.' || f, 'execute') and not has_function_privilege('authenticated', 'public.' || f, 'execute'), f;
  end loop;
  assert not has_function_privilege('anon', 'public.alpha_auto_invite_ready(uuid,timestamptz)', 'execute')
     and not has_function_privilege('authenticated', 'public.alpha_auto_invite_ready(uuid,timestamptz)', 'execute'), 'ready';
end $$;
set role service_role;
select count(*) from public.alpha_auto_invite_batch();
reset role;
select 'alpha_auto_invite.test.sql passed' as result;
