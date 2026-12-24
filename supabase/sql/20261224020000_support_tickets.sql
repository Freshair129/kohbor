-- Kohbor P-SUPPORT stage B1: support tickets. NOT applied to any project.
-- Contract: coord design/tickets-20261224/B1-API.md; data model: TICKET-SYSTEM-DESIGN.md sections 4, 6, 7, 8, 12 (draft).
-- Apply only on the owner's order. Needs the alpha_waitlist and alpha_admin migrations.
-- Schema `support` is closed to the Data API: RLS on with no policy and no client grant. The Edge Functions
-- support-ticket, support-admin and support-prune call `public.support_*` wrappers with the service role only.
-- No column holds an IP address or a P-HEALTH installation_id.

create schema if not exists support;
revoke all on schema support from public, anon, authenticated;
grant usage on schema support to service_role;

create table support.domains (            -- docs/domains/README.md
  id text primary key, active boolean not null default true);
create table support.areas (              -- form choices and default route; domain null = waits for triage
  id text primary key, domain_id text references support.domains (id), active boolean not null default true);
insert into support.domains (id) values
  ('events-audio'), ('packs'), ('account'), ('banner-lab'), ('governance'), ('commerce'), ('online-services'),
  ('host-core'), ('vision-risk'), ('ui-overlay'), ('local-voice'), ('release-ops');
insert into support.areas (id, domain_id) values
  ('display', 'ui-overlay'), ('audio', 'events-audio'), ('dota_connection', 'host-core'), ('detection', 'vision-risk'),
  ('packs', 'packs'), ('pack_content', 'banner-lab'), ('voice', 'local-voice'), ('account', 'account'),
  ('install_update', 'release-ops'), ('online', 'online-services'), ('store', 'commerce'), ('website', null), ('unsure', null);

create table support.tickets (
  id bigint generated always as identity primary key,
  ticket_no text generated always as ('KBT-' || lpad(id::text, greatest(4, length(id::text)), '0')) stored unique,
  reporter_id     uuid not null references auth.users (id) on delete cascade,
  consent_version int not null check (consent_version >= 1),
  report_ref      text not null check (report_ref ~ '^KBR-[0-9A-HJKMNP-TV-Z]{6}$'),
  content_sha256  text not null check (content_sha256 ~ '^[0-9a-f]{64}$'),
  type            text not null check (type in ('bug','suggestion','help')),
  area_id         text not null references support.areas (id),
  title           text not null check (char_length(btrim(title)) between 3 and 120),
  body            text not null check (char_length(btrim(body)) between 10 and 4000),
  app_version     text not null check (char_length(app_version) <= 40),
  locale          text not null check (locale in ('th','en')),
  status          text not null default 'new' check (status in ('new','triaged','in_progress','waiting_reporter','fix_ready','closed')),
  close_reason    text check (close_reason in ('fixed','answered','declined','duplicate','cannot_reproduce','no_reply')),
  severity        text check (severity in ('S1','S2','S3','S4')),
  priority        text check (priority in ('P0','P1','P2','P3')),
  domain_id       text references support.domains (id),
  assignee_id     uuid references auth.users (id) on delete set null,
  restricted      boolean not null default false,        -- security or personal data
  duplicate_of    bigint references support.tickets (id) on delete set null,
  fixed_in        text check (char_length(fixed_in) <= 40),
  created_at timestamptz not null default now(), updated_at timestamptz not null default now(),
  closed_at timestamptz, reporter_seen_at timestamptz,
  unique (reporter_id, report_ref),
  check ((status = 'closed') = (close_reason is not null)),
  check ((status = 'closed') = (closed_at is not null)),
  check (status in ('new','closed') or domain_id is not null),
  check (severity is null or type <> 'suggestion'),
  -- `is not distinct from`: with `=` a null close_reason would let the check pass.
  check (duplicate_of is null or (duplicate_of <> id and close_reason is not distinct from 'duplicate')));
create index on support.tickets (status, domain_id, created_at);
create index on support.tickets (duplicate_of);
create index on support.tickets (closed_at) where closed_at is not null;

create table support.diagnostics (        -- its own table so it can be deleted before the ticket
  ticket_id bigint primary key references support.tickets (id) on delete cascade,
  data jsonb not null check (jsonb_typeof(data) = 'object' and octet_length(data::text) <= 8192));

create table support.messages (
  id bigint generated always as identity primary key,
  ticket_id   bigint not null references support.tickets (id) on delete cascade,
  message_ref uuid not null,              -- a resend is not stored twice
  author_kind text not null check (author_kind in ('reporter','staff')),
  author_id   uuid references auth.users (id) on delete set null,
  visibility  text not null default 'public' check (visibility in ('public','internal')),
  body        text not null check (char_length(btrim(body)) between 1 and 4000),
  created_at  timestamptz not null default now(),
  unique (ticket_id, message_ref),
  check (author_kind = 'staff' or visibility = 'public'));

create table support.events (             -- change history, no content
  id bigint generated always as identity primary key,
  actor_id  uuid references auth.users (id) on delete set null,
  ticket_id bigint not null references support.tickets (id) on delete cascade,
  kind      text not null check (kind in ('status','domain','severity','priority','assignee','restricted')),
  from_value text, to_value text, at timestamptz not null default now());
create index on support.events (ticket_id, at);

create table support.attachments (
  id bigint generated always as identity primary key,
  ticket_id bigint not null references support.tickets (id) on delete cascade,
  position smallint not null check (position between 1 and 3),
  object_path text not null unique,
  mime text not null check (mime in ('image/png','image/jpeg')),
  bytes int not null check (bytes between 1 and 2097152),
  sha256 text not null check (sha256 ~ '^[0-9a-f]{64}$'),
  created_at timestamptz not null default now(),
  confirmed_at timestamptz,               -- set once the object is known to be in the bucket
  unique (ticket_id, position));

-- What is left of a ticket the reporter or an admin deleted: no content, only enough to refuse a queued copy.
create table support.tombstones (
  reporter_id uuid not null references auth.users (id) on delete cascade,
  report_ref  text not null,
  deleted_at  timestamptz not null default now(),
  primary key (reporter_id, report_ref));

-- Storage objects whose row is gone. support-prune (or a delete action) removes the object, then the line.
create table support.orphans (
  object_path text primary key, created_at timestamptz not null default now());

create table support.read_log (           -- which admin opened what, when
  id bigint generated always as identity primary key, reader_id uuid not null,
  ticket_id bigint, action text not null, at timestamptz not null default now());

create table support.limits (key text primary key, value int not null check (value >= 1), note text not null);
insert into support.limits (key, value, note) values
  ('tickets_per_user_day', 5, 'new tickets per account per UTC day'),
  ('messages_per_user_day', 20, 'reporter replies and reopens per account per UTC day'),
  ('open_tickets_per_user', 20, 'tickets not closed, per account'),
  ('tickets_per_day', 100, 'new tickets for the whole service per UTC day'),
  ('reopen_days', 30, 'a closed ticket can be reopened for this long'),
  ('no_reply_days', 14, 'wait before a ticket can be closed as no_reply'),
  ('ticket_retention_days', 180, 'after close: ticket, messages, events'),
  ('attachment_retention_days', 90, 'after close: diagnostics and images'),
  ('read_log_months', 12, 'admin read log'),
  ('tombstone_months', 12, 'deleted ticket references');

-- Deleting a ticket does not give the day's quota back.
create table support.daily_counters (
  day date not null, kind text not null check (kind in ('ticket','message')), key text not null, n int not null,
  primary key (day, kind, key));

alter table support.domains        enable row level security;
alter table support.areas          enable row level security;
alter table support.tickets        enable row level security;
alter table support.diagnostics    enable row level security;
alter table support.messages       enable row level security;
alter table support.events         enable row level security;
alter table support.attachments    enable row level security;
alter table support.orphans        enable row level security;
alter table support.tombstones     enable row level security;
alter table support.read_log       enable row level security;
alter table support.limits         enable row level security;
alter table support.daily_counters enable row level security;
revoke all on all tables in schema support from public, anon, authenticated;
revoke all on all sequences in schema support from public, anon, authenticated;

-- Prune, delete and account deletion (cascade) all pass here.
create function support.record_orphan() returns trigger
language plpgsql security definer set search_path = '' as $$
begin
  insert into support.orphans (object_path) values (old.object_path) on conflict (object_path) do nothing;
  return old;
end $$;
create trigger attachments_orphan after delete on support.attachments
  for each row execute function support.record_orphan();

create function support.limit_of(p_key text) returns int
language plpgsql stable security definer set search_path = '' as $$
declare v int;
begin
  select value into v from support.limits where key = p_key;
  if v is null then raise exception 'limit % missing', p_key; end if;
  return v;
end $$;

create function support.take_quota(p_kind text, p_key text, p_max int) returns boolean
language plpgsql security definer set search_path = '' as $$
declare v int;
begin
  insert into support.daily_counters as c (day, kind, key, n)
  values ((now() at time zone 'utc')::date, p_kind, p_key, 1)
  on conflict (day, kind, key) do update set n = c.n + 1 where c.n < p_max
  returning c.n into v;
  return v is not null;
end $$;

---------------------------------------------------------------------------------------------- reporter side
-- p_user always comes from a token the Edge Function verified. A ticket of another account answers like a
-- missing one.

create function support.allowed(p_user uuid) returns boolean
language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.alpha_waitlist w where w.user_id = p_user and w.invited_at is not null)
      or exists (select 1 from public.alpha_admins a where a.user_id = p_user)
$$;

-- The only ticket fields a reporter ever receives.
create function support.summary(t support.tickets) returns jsonb
language sql stable security definer set search_path = '' as $$
  select jsonb_build_object(
    'ticket_no', t.ticket_no, 'report_ref', t.report_ref, 'type', t.type, 'area', t.area_id, 'title', t.title, 'status', t.status,
    'close_reason', t.close_reason, 'fixed_in', t.fixed_in,
    'image_count', (select count(*) from support.attachments a where a.ticket_id = t.id),
    'unread', exists (select 1 from support.messages m where m.ticket_id = t.id and m.author_kind = 'staff'
                      and m.visibility = 'public' and m.created_at > coalesce(t.reporter_seen_at, '-infinity')),
    'created_at', t.created_at, 'updated_at', t.updated_at)
$$;

create function support.create_ticket(p_user uuid, p_consent int, p_ref text, p_sha text, p_type text, p_area text,
  p_title text, p_body text, p_app_version text, p_locale text, p_diagnostics jsonb) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare
  t support.tickets;
  v_domain text;
begin
  -- One create at a time per account: the retry check and the open-ticket cap cannot race.
  perform pg_advisory_xact_lock(hashtextextended('support:' || p_user::text, 0));
  select * into t from support.tickets where reporter_id = p_user and report_ref = p_ref;
  if found then
    if t.content_sha256 = p_sha then
      return jsonb_build_object('status', 'ok', 'ticket_no', t.ticket_no, 'created', false);
    end if;
    return jsonb_build_object('status', 'conflict');
  end if;
  if exists (select 1 from support.tombstones where reporter_id = p_user and report_ref = p_ref) then
    return jsonb_build_object('status', 'deleted');
  end if;
  select domain_id into v_domain from support.areas where id = p_area and active;
  if not found then return jsonb_build_object('status', 'bad_request'); end if;
  if (select count(*) from support.tickets where reporter_id = p_user and status <> 'closed')
       >= support.limit_of('open_tickets_per_user') then
    return jsonb_build_object('status', 'limit');
  end if;
  if not support.take_quota('ticket', p_user::text, support.limit_of('tickets_per_user_day')) then
    return jsonb_build_object('status', 'limit');
  end if;
  if not support.take_quota('ticket', '', support.limit_of('tickets_per_day')) then
    update support.daily_counters set n = n - 1
     where day = (now() at time zone 'utc')::date and kind = 'ticket' and key = p_user::text;
    return jsonb_build_object('status', 'limit');
  end if;
  insert into support.tickets (reporter_id, consent_version, report_ref, content_sha256, type, area_id, domain_id,
    title, body, app_version, locale)
  values (p_user, p_consent, p_ref, p_sha, p_type, p_area, v_domain, p_title, p_body, p_app_version, p_locale)
  returning * into t;
  if p_diagnostics is not null then
    insert into support.diagnostics (ticket_id, data) values (t.id, p_diagnostics);
  end if;
  return jsonb_build_object('status', 'ok', 'ticket_no', t.ticket_no, 'created', true);
end $$;

create function support.list_tickets(p_user uuid) returns jsonb
language sql stable security definer set search_path = '' as $$
  select jsonb_build_object('status', 'ok', 'tickets',
    coalesce((select jsonb_agg(support.summary(t) order by t.updated_at desc, t.id desc)
              from support.tickets t where t.reporter_id = p_user), '[]'::jsonb))
$$;

-- Marks replies as read.
create function support.get_ticket(p_user uuid, p_no text) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare t support.tickets;
begin
  update support.tickets set reporter_seen_at = clock_timestamp()
   where ticket_no = p_no and reporter_id = p_user returning * into t;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  return jsonb_build_object('status', 'ok',
    'ticket', support.summary(t) || jsonb_build_object('body', t.body),
    'messages', coalesce((select jsonb_agg(jsonb_build_object('author', m.author_kind, 'body', m.body, 'at', m.created_at) order by m.id)
                          from support.messages m where m.ticket_id = t.id and m.visibility = 'public'), '[]'::jsonb));
end $$;

-- reply (p_reopen false) and reopen (p_reopen true).
create function support.add_reply(p_user uuid, p_no text, p_ref uuid, p_body text, p_reopen boolean) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare
  t support.tickets;
  m support.messages;
  v_next text;
begin
  -- The same lock as create: a reopen and a create cannot both take the last open place.
  if p_reopen then perform pg_advisory_xact_lock(hashtextextended('support:' || p_user::text, 0)); end if;
  select * into t from support.tickets where ticket_no = p_no and reporter_id = p_user for update;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  select * into m from support.messages where ticket_id = t.id and message_ref = p_ref;
  if found then
    if m.author_kind = 'reporter' and m.body = p_body then return jsonb_build_object('status', 'ok'); end if;
    return jsonb_build_object('status', 'conflict');
  end if;
  if p_reopen then
    if t.status <> 'closed' then return jsonb_build_object('status', 'conflict'); end if;
    if t.closed_at < now() - make_interval(days => support.limit_of('reopen_days')) then
      return jsonb_build_object('status', 'too_late');
    end if;
    if (select count(*) from support.tickets where reporter_id = p_user and status <> 'closed')
         >= support.limit_of('open_tickets_per_user') then
      return jsonb_build_object('status', 'limit');
    end if;
    v_next := 'new';
  else
    if t.status = 'closed' then return jsonb_build_object('status', 'conflict'); end if;
    v_next := case when t.status = 'waiting_reporter' then 'triaged' else t.status end;
  end if;
  if not support.take_quota('message', p_user::text, support.limit_of('messages_per_user_day')) then
    return jsonb_build_object('status', 'limit');
  end if;
  insert into support.messages (ticket_id, message_ref, author_kind, author_id, body)
  values (t.id, p_ref, 'reporter', p_user, p_body);
  if v_next <> t.status then
    insert into support.events (actor_id, ticket_id, kind, from_value, to_value) values (p_user, t.id, 'status', t.status, v_next);
  end if;
  update support.tickets
     set status = v_next,
         close_reason = case when p_reopen then null else close_reason end,
         closed_at    = case when p_reopen then null else closed_at end,
         duplicate_of = case when p_reopen then null else duplicate_of end,
         fixed_in     = case when p_reopen then null else fixed_in end,
         updated_at = now()
   where id = t.id;
  return jsonb_build_object('status', 'ok');
end $$;

create function support.delete_ticket(p_user uuid, p_no text) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare v_id bigint; v_paths jsonb;
begin
  select id into v_id from support.tickets where ticket_no = p_no and reporter_id = p_user for update;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  select coalesce(jsonb_agg(object_path), '[]'::jsonb) into v_paths from support.attachments where ticket_id = v_id;
  insert into support.tombstones (reporter_id, report_ref)
  select reporter_id, report_ref from support.tickets where id = v_id on conflict do nothing;
  delete from support.tickets where id = v_id;
  return jsonb_build_object('status', 'ok', 'paths', v_paths);
end $$;

-- Takes the position before the object is uploaded. The same image at the same position returns the same path.
create function support.attach_reserve(p_user uuid, p_no text, p_position int, p_mime text, p_bytes int, p_sha text) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare t support.tickets; a support.attachments; v_path text;
begin
  select * into t from support.tickets where ticket_no = p_no and reporter_id = p_user for update;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  select * into a from support.attachments where ticket_id = t.id and position = p_position;
  if found then
    if a.sha256 = p_sha and a.mime = p_mime then
      return jsonb_build_object('status', 'ok', 'path', a.object_path, 'reserved', false, 'confirmed', a.confirmed_at is not null);
    end if;
    return jsonb_build_object('status', 'conflict');
  end if;
  if t.status = 'closed' then return jsonb_build_object('status', 'conflict'); end if;
  v_path := t.id::text || '/' || gen_random_uuid()::text || case p_mime when 'image/png' then '.png' else '.jpg' end;
  insert into support.attachments (ticket_id, position, object_path, mime, bytes, sha256)
  values (t.id, p_position, v_path, p_mime, p_bytes, p_sha);
  update support.tickets set updated_at = now() where id = t.id;
  return jsonb_build_object('status', 'ok', 'path', v_path, 'reserved', true, 'confirmed', false);
end $$;

-- False when the row went away during the upload: the caller then removes the object.
create function support.attach_confirm(p_path text) returns boolean
language sql security definer set search_path = '' as $$
  with u as (update support.attachments set confirmed_at = now() where object_path = p_path returning 1)
  select exists (select 1 from u)
$$;

-- An upload that could not be confirmed: remember the object before removing it.
create function support.orphan_add(p_path text) returns void
language sql security definer set search_path = '' as $$
  insert into support.orphans (object_path) values (p_path) on conflict (object_path) do nothing
$$;

-- The upload failed: free the position.
create function support.attach_abort(p_path text) returns void
language sql security definer set search_path = '' as $$
  delete from support.attachments where object_path = p_path
$$;

---------------------------------------------------------------------------------------------- admin side
-- Every function checks public.alpha_admin_check first (raises 42501).

create function support.admin_list(p_admin uuid, p_status text, p_domain text, p_type text, p_severity text, p_unassigned boolean)
returns jsonb
language plpgsql security definer set search_path = '' as $$
begin
  perform public.alpha_admin_check(p_admin);
  return jsonb_build_object('status', 'ok', 'tickets', coalesce((
    select jsonb_agg(to_jsonb(x) - 'id' order by x.id desc) from (
      select t.id, t.ticket_no, t.type, t.area_id as area, t.domain_id as domain, t.title, t.status, t.close_reason,
             t.severity, t.priority, t.restricted, u.email as assignee_email,
             (select count(*) from support.attachments a where a.ticket_id = t.id) as image_count,
             t.created_at, t.updated_at
        from support.tickets t
        left join auth.users u on u.id = t.assignee_id
       where (p_status is null or t.status = p_status)
         and (p_domain is null or t.domain_id = p_domain or (p_domain = 'none' and t.domain_id is null))
         and (p_type is null or t.type = p_type)
         and (p_severity is null or t.severity = p_severity)
         and (not coalesce(p_unassigned, false) or t.assignee_id is null)
       order by t.id desc limit 500) x), '[]'::jsonb));
end $$;

create function support.admin_get(p_admin uuid, p_no text) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare t support.tickets;
begin
  perform public.alpha_admin_check(p_admin);
  select * into t from support.tickets where ticket_no = p_no;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  insert into support.read_log (reader_id, ticket_id, action) values (p_admin, t.id, 'get');
  return jsonb_build_object('status', 'ok',
    'ticket', jsonb_build_object(
      'ticket_no', t.ticket_no, 'report_ref', t.report_ref, 'type', t.type, 'area', t.area_id, 'domain', t.domain_id,
      'title', t.title, 'body', t.body, 'app_version', t.app_version, 'locale', t.locale,
      'consent_version', t.consent_version, 'status', t.status, 'close_reason', t.close_reason, 'severity', t.severity,
      'priority', t.priority, 'assignee', t.assignee_id, 'restricted', t.restricted, 'fixed_in', t.fixed_in,
      'duplicate_of', (select d.ticket_no from support.tickets d where d.id = t.duplicate_of),
      'created_at', t.created_at, 'updated_at', t.updated_at, 'closed_at', t.closed_at,
      'reporter', t.reporter_id, 'reporter_email', (select u.email from auth.users u where u.id = t.reporter_id)),
    'diagnostics', (select d.data from support.diagnostics d where d.ticket_id = t.id),
    'messages', coalesce((select jsonb_agg(jsonb_build_object('author', m.author_kind, 'visibility', m.visibility,
                            'body', m.body, 'at', m.created_at) order by m.id)
                          from support.messages m where m.ticket_id = t.id), '[]'::jsonb),
    'events', coalesce((select jsonb_agg(jsonb_build_object('kind', e.kind, 'from', e.from_value, 'to', e.to_value,
                          'at', e.at) order by e.id)
                        from support.events e where e.ticket_id = t.id), '[]'::jsonb),
    'images', coalesce((select jsonb_agg(jsonb_build_object('position', a.position, 'mime', a.mime, 'bytes', a.bytes) order by a.position)
                        from support.attachments a where a.ticket_id = t.id), '[]'::jsonb),
    'admins', coalesce((select jsonb_agg(jsonb_build_object('id', a.user_id, 'email', u.email) order by u.email)
                        from public.alpha_admins a join auth.users u on u.id = a.user_id), '[]'::jsonb),
    'domains', coalesce((select jsonb_agg(d.id order by d.id) from support.domains d where d.active), '[]'::jsonb));
end $$;

create function support.admin_image(p_admin uuid, p_no text, p_position int) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare v_id bigint; v_path text;
begin
  perform public.alpha_admin_check(p_admin);
  select t.id, a.object_path into v_id, v_path
    from support.tickets t join support.attachments a on a.ticket_id = t.id
   where t.ticket_no = p_no and a.position = p_position;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  insert into support.read_log (reader_id, ticket_id, action) values (p_admin, v_id, 'image');
  return jsonb_build_object('status', 'ok', 'path', v_path);
end $$;

-- Design section 8. p_patch holds only the fields to change; a JSON null clears a field.
create function support.admin_update(p_admin uuid, p_no text, p_patch jsonb) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare
  t support.tickets;
  n support.tickets;
  v_reason text;
  v_waiting timestamptz;
begin
  perform public.alpha_admin_check(p_admin);
  select * into t from support.tickets where ticket_no = p_no for update;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  n := t;
  if p_patch ? 'status'       then n.status       := p_patch ->> 'status'; end if;
  if p_patch ? 'close_reason' then n.close_reason := p_patch ->> 'close_reason'; end if;
  if p_patch ? 'domain'       then n.domain_id    := p_patch ->> 'domain'; end if;
  if p_patch ? 'severity'     then n.severity     := p_patch ->> 'severity'; end if;
  if p_patch ? 'priority'     then n.priority     := p_patch ->> 'priority'; end if;
  if p_patch ? 'assignee'     then n.assignee_id  := (p_patch ->> 'assignee')::uuid; end if;
  if p_patch ? 'restricted'   then n.restricted   := (p_patch ->> 'restricted')::boolean; end if;
  if p_patch ? 'fixed_in'     then n.fixed_in     := p_patch ->> 'fixed_in'; end if;

  if n.status is distinct from t.status and not coalesce(case t.status
       when 'new'              then n.status in ('triaged','waiting_reporter','closed')
       when 'triaged'          then n.status in ('in_progress','waiting_reporter','closed')
       when 'in_progress'      then n.status in ('fix_ready','waiting_reporter','triaged','closed')
       when 'waiting_reporter' then n.status in ('triaged','closed')
       when 'fix_ready'        then n.status in ('in_progress','closed')
       else false               -- closed: only the reporter reopens
     end, false) then
    v_reason := 'bad_transition';
  elsif n.status <> 'closed' then
    if (p_patch ->> 'close_reason') is not null or (p_patch ->> 'duplicate_of') is not null then v_reason := 'not_closed'; end if;
    n.close_reason := null; n.closed_at := null; n.duplicate_of := null;
  else
    n.closed_at := coalesce(t.closed_at, now());
    if n.close_reason is distinct from 'duplicate' then
      if (p_patch ->> 'duplicate_of') is not null then v_reason := 'bad_duplicate'; end if;
      n.duplicate_of := null;
    elsif p_patch ? 'duplicate_of' then
      n.duplicate_of := null;
      if (p_patch ->> 'duplicate_of') is not null then
        select d.id into n.duplicate_of from support.tickets d where d.ticket_no = p_patch ->> 'duplicate_of' and d.id <> t.id;
        if not found then v_reason := 'bad_duplicate'; end if;
      end if;
    end if;
    if n.close_reason is null then
      v_reason := 'need_close_reason';
    elsif n.close_reason = 'fixed' and coalesce(btrim(n.fixed_in), '') = '' then
      v_reason := 'need_fixed_in';
    elsif n.close_reason is distinct from t.close_reason then
      if n.close_reason = 'declined' and not exists (select 1 from support.messages m
           where m.ticket_id = t.id and m.author_kind = 'staff' and m.visibility = 'public') then
        v_reason := 'need_public_reply';
      elsif n.close_reason = 'no_reply' then
        select max(e.at) into v_waiting from support.events e
         where e.ticket_id = t.id and e.kind = 'status' and e.to_value = 'waiting_reporter';
        if t.status <> 'waiting_reporter' or v_waiting is null
           or v_waiting > now() - make_interval(days => support.limit_of('no_reply_days')) then
          v_reason := 'too_early';
        end if;
      end if;
    end if;
  end if;
  if v_reason is null and n.status not in ('new','closed') and n.domain_id is null then v_reason := 'need_domain'; end if;
  if v_reason is null and n.severity is not null and n.type = 'suggestion' then v_reason := 'no_severity'; end if;
  if v_reason is null and n.assignee_id is distinct from t.assignee_id and n.assignee_id is not null
     and not exists (select 1 from public.alpha_admins a where a.user_id = n.assignee_id) then
    v_reason := 'bad_assignee';
  end if;
  if v_reason is not null then return jsonb_build_object('status', 'conflict', 'reason', v_reason); end if;

  begin
    update support.tickets set status = n.status, close_reason = n.close_reason, closed_at = n.closed_at,
           duplicate_of = n.duplicate_of, domain_id = n.domain_id, severity = n.severity, priority = n.priority,
           assignee_id = n.assignee_id, restricted = n.restricted, fixed_in = n.fixed_in,
           -- the reporter sees updated_at, so internal triage must not move it
           updated_at = case when (n.status, n.close_reason, n.fixed_in) is distinct from (t.status, t.close_reason, t.fixed_in)
                             then now() else t.updated_at end
     where id = t.id;
  exception when check_violation or foreign_key_violation or not_null_violation then
    return jsonb_build_object('status', 'bad_request');
  end;
  insert into support.events (actor_id, ticket_id, kind, from_value, to_value)
  select p_admin, t.id, c.kind, c.a, c.b
    from (values ('status', t.status, n.status), ('domain', t.domain_id, n.domain_id), ('severity', t.severity, n.severity),
                 ('priority', t.priority, n.priority), ('assignee', t.assignee_id::text, n.assignee_id::text),
                 ('restricted', t.restricted::text, n.restricted::text)) c(kind, a, b)
   where c.a is distinct from c.b;
  return jsonb_build_object('status', 'ok');
end $$;

create function support.admin_reply(p_admin uuid, p_no text, p_body text, p_visibility text) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare v_id bigint;
begin
  perform public.alpha_admin_check(p_admin);
  select id into v_id from support.tickets where ticket_no = p_no for update;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  insert into support.messages (ticket_id, message_ref, author_kind, author_id, visibility, body)
  values (v_id, gen_random_uuid(), 'staff', p_admin, p_visibility, p_body);
  if p_visibility = 'public' then update support.tickets set updated_at = now() where id = v_id; end if;
  return jsonb_build_object('status', 'ok');
end $$;

create function support.admin_delete(p_admin uuid, p_no text) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare v_id bigint; v_paths jsonb;
begin
  perform public.alpha_admin_check(p_admin);
  select id into v_id from support.tickets where ticket_no = p_no for update;
  if not found then return jsonb_build_object('status', 'not_found'); end if;
  select coalesce(jsonb_agg(object_path), '[]'::jsonb) into v_paths from support.attachments where ticket_id = v_id;
  insert into support.tombstones (reporter_id, report_ref)
  select reporter_id, report_ref from support.tickets where id = v_id on conflict do nothing;
  delete from support.tickets where id = v_id;
  insert into support.read_log (reader_id, ticket_id, action) values (p_admin, v_id, 'delete');
  return jsonb_build_object('status', 'ok', 'paths', v_paths);
end $$;

create function support.admin_delete_user(p_admin uuid, p_user uuid) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare v_paths jsonb; v_count int;
begin
  perform public.alpha_admin_check(p_admin);
  select coalesce(jsonb_agg(a.object_path), '[]'::jsonb) into v_paths
    from support.attachments a join support.tickets t on t.id = a.ticket_id where t.reporter_id = p_user;
  insert into support.tombstones (reporter_id, report_ref)
  select reporter_id, report_ref from support.tickets where reporter_id = p_user on conflict do nothing;
  delete from support.tickets where reporter_id = p_user;
  get diagnostics v_count = row_count;
  insert into support.read_log (reader_id, action) values (p_admin, 'delete_user');
  return jsonb_build_object('status', 'ok', 'deleted', v_count, 'paths', v_paths);
end $$;

---------------------------------------------------------------------------------------------- retention
create function support.prune(p_now timestamptz default now()) returns jsonb
language plpgsql security definer set search_path = '' as $$
declare
  v_old timestamptz := p_now - make_interval(days => support.limit_of('attachment_retention_days'));
  v_tickets int; v_diag int; v_att int; v_reads int; v_swept int := 0;
begin
  delete from support.tickets
   where closed_at < p_now - make_interval(days => support.limit_of('ticket_retention_days'));
  get diagnostics v_tickets = row_count;
  delete from support.diagnostics d using support.tickets t where t.id = d.ticket_id and t.closed_at < v_old;
  get diagnostics v_diag = row_count;
  delete from support.attachments a using support.tickets t where t.id = a.ticket_id and t.closed_at < v_old;
  get diagnostics v_att = row_count;
  delete from support.read_log where at < p_now - make_interval(months => support.limit_of('read_log_months'));
  get diagnostics v_reads = row_count;
  delete from support.daily_counters where day < (p_now at time zone 'utc')::date - 35;
  delete from support.tombstones where deleted_at < p_now - make_interval(months => support.limit_of('tombstone_months'));
  -- Objects no row knows about (an upload that finished after its row was gone). An hour old, so an upload
  -- in progress is left alone. support-prune then removes them with the other orphans.
  if to_regclass('storage.objects') is not null then
    insert into support.orphans (object_path)
    select o.name from storage.objects o
     where o.bucket_id = 'support-attachments' and o.created_at < p_now - interval '1 hour'
       and not exists (select 1 from support.attachments a where a.object_path = o.name)
    on conflict (object_path) do nothing;
    get diagnostics v_swept = row_count;
  end if;
  return jsonb_build_object('tickets', v_tickets, 'diagnostics', v_diag, 'attachments', v_att, 'read_log', v_reads, 'swept', v_swept);
end $$;

create function support.orphans_list(p_limit int) returns jsonb
language sql stable security definer set search_path = '' as $$
  select coalesce(jsonb_agg(object_path), '[]'::jsonb)
    from (select object_path from support.orphans order by created_at limit least(greatest(p_limit, 1), 500)) s
$$;

create function support.orphans_done(p_paths text[]) returns void
language sql security definer set search_path = '' as $$
  delete from support.orphans where object_path = any (p_paths)
$$;

-- The scheduled function authenticates with a Vault-held random token, as alpha-auto-invite does.
create function support.check_prune_token(p_token text) returns boolean
language plpgsql security definer set search_path = '' as $$
declare v_secret text; v_diff int := 0;
begin
  if p_token is null or p_token !~ '^[0-9a-f]{64}$' then return false; end if;
  select s.decrypted_secret into v_secret from vault.decrypted_secrets s where s.name = 'support_prune_token';
  if v_secret is null or length(v_secret) <> 64 then return false; end if;
  for i in 1..64 loop
    v_diff := v_diff | (ascii(substr(p_token, i, 1)) # ascii(substr(v_secret, i, 1)));
  end loop;
  return v_diff = 0;
end $$;

---------------------------------------------------------------------------------------------- wrappers
-- In `public` so supabase-js reaches `support` without exposing the schema (same choice as measure).
create function public.support_allowed(p_user uuid) returns boolean
language sql security invoker set search_path = '' as $$ select support.allowed(p_user) $$;
create function public.support_create(p_user uuid, p_consent int, p_ref text, p_sha text, p_type text, p_area text,
  p_title text, p_body text, p_app_version text, p_locale text, p_diagnostics jsonb) returns jsonb
language sql security invoker set search_path = '' as $$
  select support.create_ticket(p_user, p_consent, p_ref, p_sha, p_type, p_area, p_title, p_body, p_app_version, p_locale, p_diagnostics) $$;
create function public.support_list(p_user uuid) returns jsonb
language sql security invoker set search_path = '' as $$ select support.list_tickets(p_user) $$;
create function public.support_get(p_user uuid, p_no text) returns jsonb
language sql security invoker set search_path = '' as $$ select support.get_ticket(p_user, p_no) $$;
create function public.support_reply(p_user uuid, p_no text, p_ref uuid, p_body text, p_reopen boolean) returns jsonb
language sql security invoker set search_path = '' as $$ select support.add_reply(p_user, p_no, p_ref, p_body, p_reopen) $$;
create function public.support_delete(p_user uuid, p_no text) returns jsonb
language sql security invoker set search_path = '' as $$ select support.delete_ticket(p_user, p_no) $$;
create function public.support_attach_reserve(p_user uuid, p_no text, p_position int, p_mime text, p_bytes int, p_sha text) returns jsonb
language sql security invoker set search_path = '' as $$ select support.attach_reserve(p_user, p_no, p_position, p_mime, p_bytes, p_sha) $$;
create function public.support_attach_confirm(p_path text) returns boolean
language sql security invoker set search_path = '' as $$ select support.attach_confirm(p_path) $$;
create function public.support_orphan_add(p_path text) returns void
language sql security invoker set search_path = '' as $$ select support.orphan_add(p_path) $$;
create function public.support_attach_abort(p_path text) returns void
language sql security invoker set search_path = '' as $$ select support.attach_abort(p_path) $$;
create function public.support_admin_list(p_admin uuid, p_status text, p_domain text, p_type text, p_severity text, p_unassigned boolean) returns jsonb
language sql security invoker set search_path = '' as $$ select support.admin_list(p_admin, p_status, p_domain, p_type, p_severity, p_unassigned) $$;
create function public.support_admin_get(p_admin uuid, p_no text) returns jsonb
language sql security invoker set search_path = '' as $$ select support.admin_get(p_admin, p_no) $$;
create function public.support_admin_image(p_admin uuid, p_no text, p_position int) returns jsonb
language sql security invoker set search_path = '' as $$ select support.admin_image(p_admin, p_no, p_position) $$;
create function public.support_admin_update(p_admin uuid, p_no text, p_patch jsonb) returns jsonb
language sql security invoker set search_path = '' as $$ select support.admin_update(p_admin, p_no, p_patch) $$;
create function public.support_admin_reply(p_admin uuid, p_no text, p_body text, p_visibility text) returns jsonb
language sql security invoker set search_path = '' as $$ select support.admin_reply(p_admin, p_no, p_body, p_visibility) $$;
create function public.support_admin_delete(p_admin uuid, p_no text) returns jsonb
language sql security invoker set search_path = '' as $$ select support.admin_delete(p_admin, p_no) $$;
create function public.support_admin_delete_user(p_admin uuid, p_user uuid) returns jsonb
language sql security invoker set search_path = '' as $$ select support.admin_delete_user(p_admin, p_user) $$;
create function public.support_prune() returns jsonb
language sql security invoker set search_path = '' as $$ select support.prune() $$;
create function public.support_orphans_list(p_limit int) returns jsonb
language sql security invoker set search_path = '' as $$ select support.orphans_list(p_limit) $$;
create function public.support_orphans_done(p_paths text[]) returns void
language sql security invoker set search_path = '' as $$ select support.orphans_done(p_paths) $$;
create function public.support_prune_check_token(p_token text) returns boolean
language sql security invoker set search_path = '' as $$ select support.check_prune_token(p_token) $$;

do $$
declare f record;
begin
  for f in select p.oid::regprocedure as sig from pg_proc p join pg_namespace n on n.oid = p.pronamespace
            where n.nspname = 'support' or (n.nspname = 'public' and p.proname like 'support\_%') loop
    execute format('revoke all on function %s from public, anon, authenticated', f.sig);
    execute format('grant execute on function %s to service_role', f.sig);
  end loop;
end $$;

-- Private bucket, reached only by the Edge Functions (service role). No storage policy is created, so clients
-- have no access. Skipped on a database without the `storage` schema (throwaway test).
do $$
begin
  if to_regclass('storage.buckets') is null then
    raise notice 'no storage.buckets: bucket support-attachments is not created';
  else
    insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
    values ('support-attachments', 'support-attachments', false, 2097152, array['image/png','image/jpeg'])
    on conflict (id) do update set public = false, file_size_limit = excluded.file_size_limit,
      allowed_mime_types = excluded.allowed_mime_types;
  end if;
end $$;

-- Daily call of support-prune (verify_jwt off; the Vault token is the credential).
do $$
begin
  if to_regnamespace('vault') is null
     or (select count(*) from pg_extension where extname in ('pg_cron','pg_net')) < 2 then
    raise notice 'vault, pg_cron or pg_net missing: support-prune is not scheduled';
    return;
  end if;
  if not exists (select 1 from vault.secrets s where s.name = 'support_prune_token') then
    perform vault.create_secret(encode(extensions.gen_random_bytes(32), 'hex'), 'support_prune_token',
      'Cron credential for the support-prune Edge Function');
  end if;
  perform cron.schedule('support-prune', '43 3 * * *', $job$
    select net.http_post(
      url := 'https://wmmvawvfnwdfzxvumlfc.supabase.co/functions/v1/support-prune',
      headers := jsonb_build_object(
        'Content-Type', 'application/json',
        'x-support-prune-token', (select s.decrypted_secret from vault.decrypted_secrets s where s.name = 'support_prune_token')
      ),
      body := '{}'::jsonb,
      timeout_milliseconds := 60000
    );
  $job$);
end $$;
