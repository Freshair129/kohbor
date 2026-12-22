-- NOT applied. Applying this file is a deployment step that needs the owner's order.
--
-- P-HEALTH delete-revoke also removes the installation's daily counters (MEASURE-003, TP-20: "delete-revoke removes
-- the installation's rows"). Before this file, measure.daily_counters rows keyed by the installation_id stayed until
-- measure.prune_health removed them after 35 days (seen in a live run on 2026-12-23).
--
-- Only 'install' scope rows carry an installation_id. 'global' rows are service totals with no id and are kept, so a
-- delete does not give quota back to the service-wide caps. It does reset that id's own daily caps; the client rotates
-- its id after a delete anyway, and the per-installation cap was never a defence against a client that picks ids.
--
-- create or replace keeps the existing grants (service_role only).
create or replace function measure.delete_health(p_id text) returns int
language plpgsql security definer set search_path = '' as $$
declare n int;
begin
  delete from measure.health_events where installation_id = p_id;
  get diagnostics n = row_count;
  delete from measure.health_consent where installation_id = p_id;
  delete from measure.daily_counters where scope = 'install' and key = p_id;
  return n;
end $$;
