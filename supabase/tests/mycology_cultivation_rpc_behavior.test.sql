-- Behavioral acceptance checks for Mycology event synchronization.
-- Runs after the full migration replay against disposable PostgreSQL.
\set ON_ERROR_STOP on

begin;

insert into public.organizations(id, code, name)
values ('00000000-0000-0000-0000-0000000000a1',
        'MYCOLOGY-RPC-TEST', 'Mycology RPC test');
insert into auth.users(id)
values ('00000000-0000-0000-0000-0000000000b1'),
       ('00000000-0000-0000-0000-0000000000b2');
insert into public.organization_members(organization_id, user_id, role)
values ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000b1', 'viewer'),
       ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000b2', 'member');

insert into public.organisms(id, scientific_name, common_name)
values ('00000000-0000-0000-0000-0000000000c1',
        'MycologyRpcTestus', 'Mycology RPC test organism');
insert into public.strains(organization_id, id, organism_id, strain_code)
values ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000d1',
        '00000000-0000-0000-0000-0000000000c1', 'MYCOLOGY-RPC-STRAIN');
insert into public.materials(organization_id, id, material_code, material_type, strain_id)
select '00000000-0000-0000-0000-0000000000a1',
       '00000000-0000-0000-0000-0000000000e1',
       'MYCOLOGY-RPC-MATERIAL', mt.code,
       '00000000-0000-0000-0000-0000000000d1'
from public.material_types mt
order by mt.code
limit 1;
insert into private.biological_domain_classifications (
  organization_id,target_type,target_id,domain,classified_by,reason
) values (
  '00000000-0000-0000-0000-0000000000a1','material',
  '00000000-0000-0000-0000-0000000000e1','mycology',
  '00000000-0000-0000-0000-0000000000b2','fixture for Mycology RPC'
);
insert into public.cultures(organization_id, id, code, culture_type, material_id)
values ('00000000-0000-0000-0000-0000000000a1',
        '00000000-0000-0000-0000-0000000000f1',
        'MYCOLOGY-RPC-CULTURE', 'grain_spawn',
        '00000000-0000-0000-0000-0000000000e1');

set local role authenticated;
select set_config('request.jwt.claim.sub', '00000000-0000-0000-0000-0000000000b2', true);

do $$
declare
  v_org uuid := '00000000-0000-0000-0000-0000000000a1';
  v_culture uuid := '00000000-0000-0000-0000-0000000000f1';
  v_material uuid := '00000000-0000-0000-0000-0000000000e1';
  v_payload text;
  v_receipt jsonb;
  v_duplicate jsonb;
begin
  v_payload := format(
    '{"cycle_id":"CYC-RPC-1","event":{"event_id":"EVT-RPC-1","kind":{"type":"inoculated"},"occurred_at":100},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );

  v_receipt := public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-1', 0, 'OP-RPC-1', v_payload, encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );
  if v_receipt->>'cycle_revision' <> '1'
     or v_receipt->>'event_id' <> 'EVT-RPC-1'
     or v_receipt->>'payload_sha256' <> encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
     or (v_receipt->>'server_timestamp') !~ '^[0-9]+$' then
    raise exception 'FAIL: initial inoculation did not return revision 1 receipt: %', v_receipt;
  end if;

  v_duplicate := public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-1', 0, 'OP-RPC-1', v_payload, encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );

  begin
    perform public.accept_mycology_cultivation_event(
      v_org, 'CYC-RPC-1', 0, 'OP-RPC-BAD-DIGEST', v_payload, repeat('0', 64)
    );
    raise exception 'FAIL: incorrect canonical payload digest was accepted';
  exception when invalid_parameter_value then
    null;
  end;
  if v_duplicate is distinct from v_receipt then
    raise exception 'FAIL: identical operation retry did not return the original receipt';
  end if;

  begin
    perform public.accept_mycology_cultivation_event(
      v_org, 'CYC-RPC-1', 0, 'OP-RPC-1',
      replace(v_payload, '"occurred_at":100', '"occurred_at":101'),
      encode(digest(convert_to(replace(v_payload, '"occurred_at":100', '"occurred_at":101'), 'UTF8'), 'sha256'), 'hex')
    );
    raise exception 'FAIL: changed payload reused an existing operation ID';
  exception when invalid_parameter_value then
    null;
  end;

  v_payload := format(
    '{"cycle_id":"CYC-RPC-1","event":{"event_id":"EVT-RPC-2","kind":{"type":"fruiting_initiated"},"occurred_at":110},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  v_receipt := public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-1', 1, 'OP-RPC-2', v_payload, encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );
  if v_receipt->>'cycle_revision' <> '2' then
    raise exception 'FAIL: fruiting transition did not increment revision: %', v_receipt;
  end if;

  v_payload := format(
    '{"cycle_id":"CYC-RPC-1","event":{"event_id":"EVT-RPC-3","kind":{"flush_number":1,"fresh_weight_g":1250,"type":"harvest_recorded"},"occurred_at":120},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  v_receipt := public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-1', 2, 'OP-RPC-3', v_payload, encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );
  if v_receipt->>'cycle_revision' <> '3' then
    raise exception 'FAIL: first harvest did not increment revision: %', v_receipt;
  end if;

  begin
    perform public.accept_mycology_cultivation_event(
      v_org, 'CYC-RPC-1', 2, 'OP-RPC-STALE', v_payload, encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
    );
    raise exception 'FAIL: stale expected revision was accepted';
  exception when serialization_failure then
    null;
  end;
  -- A fruiting cycle can be explicitly closed; subsequent domain events are rejected.
  v_payload := format(
    '{"cycle_id":"CYC-RPC-CLOSED","event":{"event_id":"EVT-RPC-CLOSED-1","kind":{"type":"inoculated"},"occurred_at":200},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  perform public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-CLOSED', 0, 'OP-RPC-CLOSED-1', v_payload,
    encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );

  v_payload := format(
    '{"cycle_id":"CYC-RPC-CLOSED","event":{"event_id":"EVT-RPC-CLOSED-2","kind":{"type":"fruiting_initiated"},"occurred_at":210},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  perform public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-CLOSED', 1, 'OP-RPC-CLOSED-2', v_payload,
    encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );

  v_payload := format(
    '{"cycle_id":"CYC-RPC-CLOSED","event":{"event_id":"EVT-RPC-CLOSED-3","kind":{"type":"closed"},"occurred_at":220},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  v_receipt := public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-CLOSED', 2, 'OP-RPC-CLOSED-3', v_payload,
    encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );
  if v_receipt->>'cycle_revision' <> '3' then
    raise exception 'FAIL: closed event did not increment revision: %', v_receipt;
  end if;
  if not exists (
    select 1 from public.mycology_cultivation_cycles c
     where c.organization_id = v_org and c.id = 'CYC-RPC-CLOSED'
       and c.status = 'closed' and c.revision = 3
  ) then
    raise exception 'FAIL: closed cycle state was not persisted';
  end if;

  begin
    v_payload := format(
      '{"cycle_id":"CYC-RPC-CLOSED","event":{"event_id":"EVT-RPC-CLOSED-4","kind":{"flush_number":1,"fresh_weight_g":500,"type":"harvest_recorded"},"occurred_at":230},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
      v_culture, v_material
    );
    perform public.accept_mycology_cultivation_event(
      v_org, 'CYC-RPC-CLOSED', 3, 'OP-RPC-CLOSED-4', v_payload,
      encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
    );
    raise exception 'FAIL: harvest was accepted after cycle closure';
  exception when check_violation then
    null;
  end;

  -- Version 2 pins immutable catalogue and strain identity on cycle creation.
  v_payload := format(
    '{"biological_catalog_version_id":"catalog-v7","biological_strain_id":"strain-v7-1","cycle_id":"CYC-RPC-PROVENANCE","event":{"event_id":"EVT-RPC-PROVENANCE-1","kind":{"type":"inoculated"},"occurred_at":400},"inoculum_culture_id":"%s","schema_version":2,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  v_receipt := public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-PROVENANCE', 0, 'OP-RPC-PROVENANCE-1', v_payload,
    encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );
  if not exists (
    select 1 from public.mycology_cultivation_cycles c
     where c.organization_id = v_org and c.id = 'CYC-RPC-PROVENANCE'
       and c.biological_catalog_version_id = 'catalog-v7'
       and c.biological_strain_id = 'strain-v7-1'
  ) then
    raise exception 'FAIL: version 2 biological provenance was not persisted';
  end if;

  v_payload := format(
    '{"biological_catalog_version_id":"catalog-v7","biological_strain_id":"strain-v7-1","cycle_id":"CYC-RPC-PROVENANCE","event":{"event_id":"EVT-RPC-PROVENANCE-2","kind":{"type":"fruiting_initiated"},"occurred_at":410},"inoculum_culture_id":"%s","schema_version":2,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  perform public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-PROVENANCE', 1, 'OP-RPC-PROVENANCE-2', v_payload,
    encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );

  v_payload := replace(v_payload, '"biological_strain_id":"strain-v7-1"',
                       '"biological_strain_id":"strain-v7-2"');
  begin
    perform public.accept_mycology_cultivation_event(
      v_org, 'CYC-RPC-PROVENANCE', 2, 'OP-RPC-PROVENANCE-MISMATCH', v_payload,
      encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
    );
    raise exception 'FAIL: changed biological provenance was accepted';
  exception when check_violation then
    null;
  end;

  -- Aborting an independent cycle records the reason and prevents later transitions.
  v_payload := format(
    '{"cycle_id":"CYC-RPC-ABORTED","event":{"event_id":"EVT-RPC-ABORTED-1","kind":{"type":"inoculated"},"occurred_at":300},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  perform public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-ABORTED', 0, 'OP-RPC-ABORTED-1', v_payload,
    encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );

  v_payload := format(
    '{"cycle_id":"CYC-RPC-ABORTED","event":{"event_id":"EVT-RPC-ABORTED-2","kind":{"reason":"operator cancelled","type":"aborted"},"occurred_at":310},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
    v_culture, v_material
  );
  v_receipt := public.accept_mycology_cultivation_event(
    v_org, 'CYC-RPC-ABORTED', 1, 'OP-RPC-ABORTED-2', v_payload,
    encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
  );
  if v_receipt->>'cycle_revision' <> '2' then
    raise exception 'FAIL: aborted event did not increment revision: %', v_receipt;
  end if;
  if not exists (
    select 1 from public.mycology_cultivation_cycles c
     where c.organization_id = v_org and c.id = 'CYC-RPC-ABORTED'
       and c.status = 'aborted' and c.revision = 2
  ) or not exists (
    select 1 from public.mycology_cultivation_events e
     where e.organization_id = v_org and e.event_id = 'EVT-RPC-ABORTED-2'
       and e.event_kind = 'aborted'
       and e.payload->>'reason' = 'operator cancelled'
  ) then
    raise exception 'FAIL: aborted state or reason was not persisted';
  end if;

  begin
    v_payload := format(
      '{"cycle_id":"CYC-RPC-ABORTED","event":{"event_id":"EVT-RPC-ABORTED-3","kind":{"type":"fruiting_initiated"},"occurred_at":320},"inoculum_culture_id":"%s","schema_version":1,"substrate_material_id":"%s"}',
      v_culture, v_material
    );
    perform public.accept_mycology_cultivation_event(
      v_org, 'CYC-RPC-ABORTED', 2, 'OP-RPC-ABORTED-3', v_payload,
      encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
    );
    raise exception 'FAIL: fruiting transition was accepted after cycle abort';
  exception when check_violation then
    null;
  end;
end
$$;


select set_config('request.jwt.claim.sub', '00000000-0000-0000-0000-0000000000b1', true);
do $$
declare
  v_payload text :=
    '{"cycle_id":"CYC-VIEWER","event":{"event_id":"EVT-VIEWER","kind":{"type":"inoculated"},"occurred_at":100},"inoculum_culture_id":"00000000-0000-0000-0000-0000000000f1","schema_version":1,"substrate_material_id":"00000000-0000-0000-0000-0000000000e1"}';
begin
  begin
    perform public.accept_mycology_cultivation_event(
      '00000000-0000-0000-0000-0000000000a1',
      'CYC-VIEWER', 0, 'OP-VIEWER', v_payload, encode(digest(convert_to(v_payload, 'UTF8'), 'sha256'), 'hex')
    );
    raise exception 'FAIL: viewer accepted a cultivation write';
  exception when insufficient_privilege then
    null;
  end;
end
$$;

rollback;

select '✓ Mycology cultivation RPC idempotency, revision and role tests passed' as result;