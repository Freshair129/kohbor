-- pg_net gives up after 5 s by default; an invite run takes 3-5 s with no mail and longer when it sends.
do $$
declare
  j record;
begin
  select jobid, command into j from cron.job where jobname = 'alpha-auto-invite';
  if not found or j.command like '%timeout_milliseconds%' or position('body := ''{}''::jsonb' in j.command) = 0 then
    raise exception 'alpha-auto-invite job is not in the expected form';
  end if;
  perform cron.alter_job(j.jobid, command := replace(j.command, 'body := ''{}''::jsonb', 'body := ''{}''::jsonb,
      timeout_milliseconds := 60000'));
end
$$;
