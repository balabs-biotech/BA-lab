-- Catalog-level security contract for the Mycology offline-event acceptance RPC.
\set ON_ERROR_STOP on

do $$
declare
  v_signature regprocedure := 'public.accept_mycology_cultivation_event(uuid,text,integer,text,text,text)'::regprocedure;
  v_proc record;
  v_search_path text;
  v_definition text;
begin
  select p.prosecdef, p.proconfig, p.proacl, p.proowner
    into v_proc
    from pg_proc p
   where p.oid = v_signature;

  if not found then
    raise exception 'FAIL: accept_mycology_cultivation_event RPC does not exist';
  end if;
  if not v_proc.prosecdef then
    raise exception 'FAIL: Mycology event acceptance must be SECURITY DEFINER';
  end if;

  select setting into v_search_path
    from unnest(coalesce(v_proc.proconfig, array[]::text[])) as settings(setting)
   where setting like 'search_path=%'
   limit 1;
  if v_search_path is distinct from 'search_path=pg_catalog' then
    raise exception 'FAIL: Mycology RPC must pin search_path to pg_catalog only: %', v_search_path;
  end if;

  if not has_function_privilege('authenticated', v_signature, 'EXECUTE') then
    raise exception 'FAIL: authenticated role cannot execute Mycology RPC';
  end if;
  if has_function_privilege('anon', v_signature, 'EXECUTE') then
    raise exception 'FAIL: anon role can execute Mycology RPC';
  end if;
  if exists (
    select 1 from aclexplode(coalesce(v_proc.proacl, acldefault('f', v_proc.proowner))) a
    where a.grantee = 0 and a.privilege_type = 'EXECUTE'
  ) then
    raise exception 'FAIL: PUBLIC can execute Mycology RPC';
  end if;

  if has_table_privilege('authenticated', 'public.mycology_cultivation_cycles', 'INSERT')
     or has_table_privilege('authenticated', 'public.mycology_cultivation_cycles', 'UPDATE')
     or has_table_privilege('authenticated', 'public.mycology_cultivation_cycles', 'DELETE') then
    raise exception 'FAIL: authenticated clients must not write cultivation cycles directly';
  end if;
  if has_table_privilege('authenticated', 'public.mycology_cultivation_events', 'INSERT')
     or has_table_privilege('authenticated', 'public.mycology_cultivation_events', 'UPDATE')
     or has_table_privilege('authenticated', 'public.mycology_cultivation_events', 'DELETE') then
    raise exception 'FAIL: authenticated clients must not write cultivation events directly';
  end if;

  if not exists (
    select 1 from pg_indexes
    where schemaname='public' and indexname='mycology_cultivation_events_operation_unique'
  ) then
    raise exception 'FAIL: operation idempotency index is missing';
  end if;

  select pg_get_functiondef(v_signature) into v_definition;
  if position('for share' in lower(v_definition)) = 0
     or position('organization_members' in lower(v_definition)) = 0 then
    raise exception 'FAIL: RPC must lock the authenticated organization membership row through commit';
  end if;
  if position('pg_advisory_xact_lock' in lower(v_definition)) = 0
     or position('mycology_operation' in lower(v_definition)) = 0
     or position('mycology_cycle' in lower(v_definition)) = 0 then
    raise exception 'FAIL: RPC must serialize operation idempotency and per-cycle revisions';
  end if;
  if position('v_role not in' in lower(v_definition)) = 0
     or position('member' in lower(v_definition)) = 0
     or position('admin' in lower(v_definition)) = 0
     or position('owner' in lower(v_definition)) = 0 then
    raise exception 'FAIL: RPC role policy must be explicit and fail closed';
  end if;

  if position('digest(convert_to(p_canonical_payload' in lower(v_definition)) = 0
     or position('mycology_payload_digest_mismatch' in lower(v_definition)) = 0 then
    raise exception 'FAIL: RPC must verify SHA-256 over exact canonical UTF-8 payload bytes';
  end if;

  if position('get_biological_domain' in lower(v_definition)) = 0
     or position('mycology_cycle_lineage_out_of_domain' in lower(v_definition)) = 0 then
    raise exception 'FAIL: RPC must reject lineage outside the Mycology biological domain';
  end if;
  if position('occurred_at' in lower(v_definition)) = 0
     or position('timestamp_out_of_order' in lower(v_definition)) = 0 then
    raise exception 'FAIL: RPC must preserve chronological cultivation event history';
  end if;
end
$$;

select '✓ Mycology cultivation RPC security contract passed' as result;
