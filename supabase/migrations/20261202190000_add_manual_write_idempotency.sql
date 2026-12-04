-- Idempotent receipts for first-party manual measurements and observations.
-- BAL-JSON remains a separate, AI-assisted contract with its own domain allowlists.
create table private.manual_write_receipts (
  organization_id uuid not null references public.organizations(id) on delete cascade,
  actor_user_id uuid not null references auth.users(id) on delete cascade,
  operation_id uuid not null,
  record_type text not null check (record_type in ('measurement', 'observation')),
  payload_sha256 text not null check (payload_sha256 ~ '^[0-9a-f]{64}$'),
  event_id uuid,
  created_at timestamptz not null default now(),
  primary key (organization_id, actor_user_id, operation_id)
);

revoke all on table private.manual_write_receipts from public, anon, authenticated;

create or replace function private.record_manual_write_idempotent(
  p_operation_id uuid,
  p_record_type text,
  p_event jsonb,
  p_data jsonb
)
returns jsonb
language plpgsql
security definer
set search_path = pg_catalog
as $$
declare
  v_org_id uuid;
  v_actor_id uuid;
  v_payload_sha256 text;
  v_crypto_schema text;
  v_existing private.manual_write_receipts%rowtype;
  v_event_id uuid;
begin
  if p_operation_id is null
     or p_record_type not in ('measurement', 'observation')
     or p_event is null
     or p_data is null then
    raise exception 'Invalid manual write idempotency arguments' using errcode = '22023';
  end if;

  v_actor_id := auth.uid();
  v_org_id := nullif(p_event->>'organization_id', '')::uuid;

  if v_actor_id is null or v_org_id is null
     or not private.is_org_member(v_org_id) then
    raise exception 'Organization access denied' using errcode = '42501';
  end if;

  -- Supabase commonly installs pgcrypto in the dedicated extensions schema,
  -- while vanilla PostgreSQL may install it in public. Resolve the actual
  -- extension namespace instead of assuming one deployment layout.
  select n.nspname
    into v_crypto_schema
    from pg_catalog.pg_extension e
    join pg_catalog.pg_namespace n on n.oid = e.extnamespace
   where e.extname = 'pgcrypto';

  if v_crypto_schema is null then
    raise exception 'pgcrypto extension is required for manual-write idempotency';
  end if;

  execute pg_catalog.format(
    'select pg_catalog.encode(%I.digest($1, $2), ''hex'')',
    v_crypto_schema
  )
  into v_payload_sha256
  using pg_catalog.convert_to(
    pg_catalog.jsonb_build_object('event', p_event, 'data', p_data)::text,
    'UTF8'
  ), 'sha256';

  insert into private.manual_write_receipts (
    organization_id, actor_user_id, operation_id, record_type, payload_sha256
  ) values (
    v_org_id, v_actor_id, p_operation_id, p_record_type, v_payload_sha256
  )
  on conflict (organization_id, actor_user_id, operation_id) do nothing;

  if not found then
    select *
      into v_existing
      from private.manual_write_receipts
     where organization_id = v_org_id
       and actor_user_id = v_actor_id
       and operation_id = p_operation_id
     for update;

    if v_existing.payload_sha256 <> v_payload_sha256
       or v_existing.record_type <> p_record_type then
      raise exception 'manual_write_operation_id_payload_mismatch' using errcode = '23505';
    end if;

    if v_existing.event_id is null then
      raise exception 'manual_write_receipt_incomplete' using errcode = '40001';
    end if;

    return jsonb_build_object(
      'status', 'duplicate',
      'operation_id', p_operation_id,
      'event_id', v_existing.event_id
    );
  end if;

  if p_record_type = 'measurement' then
    v_event_id := public.record_manual_measurement(p_event, p_data);
  else
    v_event_id := public.record_manual_observation(p_event, p_data);
  end if;

  update private.manual_write_receipts
     set event_id = v_event_id
   where organization_id = v_org_id
     and actor_user_id = v_actor_id
     and operation_id = p_operation_id;

  return jsonb_build_object(
    'status', 'inserted',
    'operation_id', p_operation_id,
    'event_id', v_event_id
  );
end;
$$;

revoke all on function private.record_manual_write_idempotent(uuid, text, jsonb, jsonb)
  from public, anon, authenticated;

create or replace function public.record_manual_measurement_idempotent(
  p_operation_id uuid,
  p_event jsonb,
  p_measurement jsonb
)
returns jsonb
language sql
security definer
set search_path = pg_catalog
as $$
  select private.record_manual_write_idempotent(
    p_operation_id, 'measurement', p_event, p_measurement
  );
$$;

create or replace function public.record_manual_observation_idempotent(
  p_operation_id uuid,
  p_event jsonb,
  p_observation jsonb
)
returns jsonb
language sql
security definer
set search_path = pg_catalog
as $$
  select private.record_manual_write_idempotent(
    p_operation_id, 'observation', p_event, p_observation
  );
$$;

revoke all on function public.record_manual_measurement_idempotent(uuid, jsonb, jsonb)
  from public, anon;
revoke all on function public.record_manual_observation_idempotent(uuid, jsonb, jsonb)
  from public, anon;
grant execute on function public.record_manual_measurement_idempotent(uuid, jsonb, jsonb)
  to authenticated;
grant execute on function public.record_manual_observation_idempotent(uuid, jsonb, jsonb)
  to authenticated;
