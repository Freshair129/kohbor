-- Kohbor P-HEALTH: thin wrappers in `public` so the Edge Function can reach the `measure` schema WITHOUT exposing it to the
-- Data API (option B in the pull request). Optional and separate from the caps migration: apply it only if the owner picks
-- option B. STATUS: written, NOT applied, never executed against any database.
--
-- Same pattern as join_alpha_waitlist and the other alpha functions: a function in `public` that only `service_role` can run.
-- The Edge Function calls them with the service-role key through supabase-js. anon and authenticated cannot execute them.
-- The wrappers run as the caller (security invoker); service_role already has usage on `measure` and execute on the targets.

create function public.measure_health_event(p_id text, p_event text, p_time timestamptz, p_version int, p_context jsonb, p_data jsonb) returns text
language sql security invoker set search_path = '' as $$
  select measure.submit_health_event(p_id, p_event, p_time, p_version, p_context, p_data)
$$;

create function public.measure_health_consent(p_id text, p_state text, p_version int) returns text
language sql security invoker set search_path = '' as $$
  select measure.submit_health_consent(p_id, p_state, p_version)
$$;

create function public.measure_health_delete(p_id text) returns int
language sql security invoker set search_path = '' as $$
  select measure.delete_health(p_id)
$$;

revoke all on function public.measure_health_event(text, text, timestamptz, int, jsonb, jsonb) from public, anon, authenticated;
revoke all on function public.measure_health_consent(text, text, int) from public, anon, authenticated;
revoke all on function public.measure_health_delete(text) from public, anon, authenticated;
grant execute on function public.measure_health_event(text, text, timestamptz, int, jsonb, jsonb) to service_role;
grant execute on function public.measure_health_consent(text, text, int) to service_role;
grant execute on function public.measure_health_delete(text) to service_role;
