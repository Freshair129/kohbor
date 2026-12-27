-- Stand-in for pg_cron: it stores jobs and never runs them.
create schema cron;
create table cron.job (jobid bigint generated always as identity primary key, jobname text, schedule text, command text, active boolean not null default true);
create function cron.schedule(text, text, text) returns bigint language sql as
  $$ insert into cron.job (jobname, schedule, command) values ($1, $2, $3) returning jobid $$;
create function cron.unschedule(bigint) returns boolean language sql as
  $$ with d as (delete from cron.job where jobid = $1 returning 1) select exists (select 1 from d) $$;
