-- Run automatic alpha invites every 5 minutes instead of hourly (owner, 2026-12-23).
-- The rolling 24-hour cap in alpha_auto_invite_batch is unchanged.
select cron.alter_job(
  job_id := (select jobid from cron.job where jobname = 'alpha-auto-invite'),
  schedule := '*/5 * * * *'
);
