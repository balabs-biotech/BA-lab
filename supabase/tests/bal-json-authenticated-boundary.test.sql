-- Runtime authorization test for the BAL-JSON atomic ingestion RPC.
-- Runs only against the disposable PostgreSQL service in GitHub Actions.
\set ON_ERROR_STOP on
begin;

insert into auth.users(id)
values ('00000000-0000-0000-0000-00000000d901')
on conflict do nothing;

insert into public.organizations(id,code,name)
values ('00000000-0000-0000-0000-00000000d911','BALJSON-RPC-AUTH-TEST','BAL-JSON RPC auth test')
on conflict do nothing;

-- The authenticated user exists, but deliberately has no membership in this organization.
select set_config('request.jwt.claim.sub','00000000-0000-0000-0000-00000000d901',true);
set local role authenticated;

do $test$
declare
  v_denied boolean := false;
  v_record_id uuid := '00000000-0000-0000-0000-00000000d921';
begin
  begin
    perform public.ingest_bal_json_record(
      v_record_id,
      repeat('a',64),
      'measurement',
      jsonb_build_object(
        'organization_id','00000000-0000-0000-0000-00000000d911',
        'event_type','measurement_recorded',
        'payload','{}'::jsonb
      ),
      '{}'::jsonb
    );
  exception when insufficient_privilege then
    if sqlerrm = 'Organization access denied' then
      v_denied := true;
    else
      raise;
    end if;
  end;

  if not v_denied then
    raise exception 'FAIL: authenticated non-member passed the BAL-JSON organization boundary';
  end if;
end
$test$;

reset role;

do $assert$
begin
  if exists (
    select 1
      from private.bal_json_ingestion_receipts
     where organization_id='00000000-0000-0000-0000-00000000d911'
       and record_id='00000000-0000-0000-0000-00000000d921'
  ) then
    raise exception 'FAIL: rejected non-member request left an ingestion receipt behind';
  end if;
end
$assert$;

rollback;
select 'PASS: authenticated non-member rejected before BAL-JSON receipt creation' as test_result;
