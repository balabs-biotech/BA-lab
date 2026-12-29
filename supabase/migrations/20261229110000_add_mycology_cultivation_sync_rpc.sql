-- Authoritative server acceptance for offline Mycology cultivation events.
-- The client submits its canonical JSON string; the server derives identity and
-- organization membership from auth.uid() and serializes writes per cycle.
create table public.mycology_cultivation_cycles (
  organization_id uuid not null references public.organizations(id) on delete cascade,
  id text not null,
  inoculum_culture_id uuid not null,
  substrate_material_id uuid not null,
  status text not null,
  last_flush_number integer not null default 0,
  revision integer not null default 0,
  created_by uuid not null references auth.users(id),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  primary key (organization_id, id),
  constraint mycology_cultivation_cycles_status_check
    check (status in ('incubating','fruiting','quarantined','closed','aborted')),
  constraint mycology_cultivation_cycles_flush_check check (last_flush_number >= 0),
  constraint mycology_cultivation_cycles_revision_check check (revision >= 0),
  constraint mycology_cultivation_cycles_culture_fk
    foreign key (organization_id, inoculum_culture_id)
    references public.cultures(organization_id, id) on delete restrict,
  constraint mycology_cultivation_cycles_material_fk
    foreign key (organization_id, substrate_material_id)
    references public.materials(organization_id, id) on delete restrict
);

create table public.mycology_cultivation_events (
  organization_id uuid not null,
  cycle_id text not null,
  event_id text not null,
  operation_id text not null,
  event_kind text not null,
  occurred_at timestamptz not null,
  revision integer not null,
  payload jsonb not null,
  canonical_payload text not null,
  receipt jsonb not null,
  actor_user_id uuid not null references auth.users(id),
  accepted_at timestamptz not null default now(),
  primary key (organization_id, event_id),
  constraint mycology_cultivation_events_operation_unique unique (organization_id, actor_user_id, operation_id),
  constraint mycology_cultivation_events_revision_unique unique (organization_id, cycle_id, revision),
  constraint mycology_cultivation_events_cycle_fk
    foreign key (organization_id, cycle_id)
    references public.mycology_cultivation_cycles(organization_id, id) on delete cascade,
  constraint mycology_cultivation_events_kind_check
    check (event_kind in ('inoculated','fruiting_initiated','harvest_recorded',
                          'contamination_reported','closed','aborted')),
  constraint mycology_cultivation_events_revision_check check (revision > 0)
);

create index mycology_cultivation_events_cycle_history_idx
  on public.mycology_cultivation_events (organization_id, cycle_id, revision);

alter table public.mycology_cultivation_cycles enable row level security;
alter table public.mycology_cultivation_events enable row level security;

create policy mycology_cultivation_cycles_select
  on public.mycology_cultivation_cycles for select
  using (private.is_org_member(organization_id));
create policy mycology_cultivation_events_select
  on public.mycology_cultivation_events for select
  using (private.is_org_member(organization_id));

revoke all on public.mycology_cultivation_cycles from public, anon, authenticated;
revoke all on public.mycology_cultivation_events from public, anon, authenticated;
grant select on public.mycology_cultivation_cycles to authenticated;
grant select on public.mycology_cultivation_events to authenticated;

create or replace function public.accept_mycology_cultivation_event(
  p_organization_id uuid,
  p_cycle_id text,
  p_expected_revision integer,
  p_operation_id text,
  p_canonical_payload text,
  p_payload_sha256 text
)
returns jsonb
language plpgsql
security definer
set search_path = pg_catalog
as $function$
declare
  v_user_id uuid := auth.uid();
  v_role text;
  v_payload jsonb;
  v_event jsonb;
  v_kind jsonb;
  v_event_type text;
  v_event_id text;
  v_culture_id uuid;
  v_material_id uuid;
  v_payload_culture_id uuid;
  v_payload_material_id uuid;
  v_culture_domain text;
  v_material_domain text;
  v_occurred_at bigint;
  v_occurred_at_ts timestamptz;
  v_last_occurred_at timestamptz;
  v_flush integer;
  v_weight numeric;
  v_status text;
  v_revision integer;
  v_last_flush integer;
  v_receipt jsonb;
  v_existing record;
  v_server_timestamp timestamptz := clock_timestamp();
begin
  if v_user_id is null then
    raise exception 'authentication_required' using errcode = '42501';
  end if;

  if p_organization_id is null
     or nullif(btrim(coalesce(p_cycle_id, '')), '') is null
     or p_cycle_id ~ '[[:cntrl:]]'
     or p_expected_revision is null or p_expected_revision < 0
     or nullif(btrim(coalesce(p_operation_id, '')), '') is null
     or nullif(btrim(coalesce(p_canonical_payload, '')), '') is null
     or p_payload_sha256 is null
     or length(p_payload_sha256) <> 64
     or p_payload_sha256 ~ '[^0-9a-fA-F]' then
    raise exception 'invalid_mycology_sync_envelope' using errcode = '22023';
  end if;

  -- Hold the membership row through commit. A concurrent role change/revocation
  -- must serialize either before this check or after this accepted mutation.
  select om.role::text into v_role
    from public.organization_members om
   where om.organization_id = p_organization_id
     and om.user_id = v_user_id
   for share;
  if not found or v_role not in ('member','admin','owner') then
    raise exception 'mycology_write_forbidden' using errcode = '42501';
  end if;

  -- Verify the exact UTF-8 bytes before parsing or applying the payload.
  if encode(public.digest(convert_to(p_canonical_payload, 'UTF8'), 'sha256'), 'hex')
       <> lower(p_payload_sha256) then
    raise exception 'mycology_payload_digest_mismatch' using errcode = '22023';
  end if;

  begin
    v_payload := p_canonical_payload::jsonb;
  exception when others then
    raise exception 'invalid_mycology_payload_json' using errcode = '22023';
  end;

  if jsonb_typeof(v_payload) is distinct from 'object' then
    raise exception 'invalid_mycology_payload_schema' using errcode = '22023';
  end if;
  if (select count(*) from jsonb_object_keys(v_payload)) <> 5
     or jsonb_typeof(v_payload->'schema_version') is distinct from 'number'
     or v_payload->>'schema_version' is distinct from '1'
     or jsonb_typeof(v_payload->'cycle_id') is distinct from 'string'
     or v_payload->>'cycle_id' is distinct from p_cycle_id
     or jsonb_typeof(v_payload->'inoculum_culture_id') is distinct from 'string'
     or jsonb_typeof(v_payload->'substrate_material_id') is distinct from 'string'
     or jsonb_typeof(v_payload->'event') is distinct from 'object' then
    raise exception 'invalid_mycology_payload_schema' using errcode = '22023';
  end if;

  v_event := v_payload->'event';
  if (select count(*) from jsonb_object_keys(v_event)) <> 3 then
    raise exception 'invalid_mycology_payload_schema' using errcode = '22023';
  end if;
  v_kind := v_event->'kind';
  v_event_id := nullif(btrim(v_event->>'event_id'), '');
  v_event_type := v_kind->>'type';
  if v_event_id is null or v_event_id ~ '[[:cntrl:]]'
     or jsonb_typeof(v_event->'event_id') is distinct from 'string'
     or jsonb_typeof(v_event->'occurred_at') is distinct from 'number'
     or jsonb_typeof(v_kind) is distinct from 'object'
     or v_event_type is null or v_event_type not in ('inoculated','fruiting_initiated','harvest_recorded',
                             'contamination_reported','closed','aborted') then
    raise exception 'invalid_mycology_event' using errcode = '22023';
  end if;

  begin
    if (v_event->>'occurred_at')::numeric <> trunc((v_event->>'occurred_at')::numeric) then
      raise exception 'invalid_mycology_event_timestamp' using errcode = '22023';
    end if;
    v_occurred_at := (v_event->>'occurred_at')::bigint;
    v_occurred_at_ts := to_timestamp(v_occurred_at::double precision);
  exception when others then
    raise exception 'invalid_mycology_event_timestamp' using errcode = '22023';
  end;

  case v_event_type
    when 'harvest_recorded' then
      if (select count(*) from jsonb_object_keys(v_kind)) <> 3
         or not (v_kind ? 'flush_number')
         or not (v_kind ? 'fresh_weight_g')
         or jsonb_typeof(v_kind->'flush_number') is distinct from 'number'
         or jsonb_typeof(v_kind->'fresh_weight_g') is distinct from 'number' then
        raise exception 'invalid_mycology_harvest' using errcode = '22023';
      end if;
    when 'contamination_reported' then
      if (select count(*) from jsonb_object_keys(v_kind)) <> 2
         or not (v_kind ? 'observation')
         or jsonb_typeof(v_kind->'observation') is distinct from 'string' then
        raise exception 'invalid_mycology_contamination' using errcode = '22023';
      end if;
    when 'aborted' then
      if (select count(*) from jsonb_object_keys(v_kind)) <> 2 or not (v_kind ? 'reason')
         or (jsonb_typeof(v_kind->'reason') not in ('string','null')) then
        raise exception 'invalid_mycology_abort' using errcode = '22023';
      end if;
    else
      if (select count(*) from jsonb_object_keys(v_kind)) <> 1 then
        raise exception 'invalid_mycology_event_fields' using errcode = '22023';
      end if;
  end case;

  -- Serialize duplicate operation IDs and same-cycle revisions independently.
  perform pg_advisory_xact_lock(hashtextextended(
    p_organization_id::text || ':' || v_user_id::text || ':mycology-operation:' || p_operation_id, 0));
  perform pg_advisory_xact_lock(hashtextextended(
    p_organization_id::text || ':mycology-cycle:' || p_cycle_id, 0));

  select e.canonical_payload, e.receipt
    into v_existing
    from public.mycology_cultivation_events e
   where e.organization_id = p_organization_id
     and e.actor_user_id = v_user_id
     and e.operation_id = p_operation_id;
  if found then
    if v_existing.canonical_payload is distinct from p_canonical_payload then
      raise exception 'mycology_operation_payload_mismatch' using errcode = '22023';
    end if;
    return v_existing.receipt;
  end if;

  select c.status, c.revision, c.last_flush_number,
         c.inoculum_culture_id, c.substrate_material_id
    into v_status, v_revision, v_last_flush, v_culture_id, v_material_id
    from public.mycology_cultivation_cycles c
   where c.organization_id = p_organization_id and c.id = p_cycle_id
   for update;

  if not found then
    if v_event_type <> 'inoculated' or p_expected_revision <> 0 then
      raise exception 'mycology_cycle_not_found_or_revision_conflict' using errcode = '40001';
    end if;
    select c.id into v_culture_id
      from public.cultures c
     where c.organization_id = p_organization_id
       and (c.id::text = v_payload->>'inoculum_culture_id'
            or c.code = v_payload->>'inoculum_culture_id');
    if not found then
      raise exception 'mycology_inoculum_culture_not_found' using errcode = '22023';
    end if;

    select m.id into v_material_id
      from public.materials m
     where m.organization_id = p_organization_id
       and (m.id::text = v_payload->>'substrate_material_id'
            or m.material_code = v_payload->>'substrate_material_id');
    if not found then
      raise exception 'mycology_substrate_material_not_found' using errcode = '22023';
    end if;

    select
      private.get_biological_domain(p_organization_id, 'culture', c.id, c.metadata ->> 'domain'),
      private.get_biological_domain(p_organization_id, 'material', m.id, m.metadata ->> 'domain')
      into v_culture_domain, v_material_domain
      from public.cultures c
      cross join public.materials m
     where c.organization_id = p_organization_id
       and c.id = v_culture_id
       and m.organization_id = p_organization_id
       and m.id = v_material_id;
    if not found or v_culture_domain is distinct from 'mycology'
       or v_material_domain is distinct from 'mycology' then
      raise exception 'mycology_cycle_lineage_out_of_domain' using errcode = '23514';
    end if;

    insert into public.mycology_cultivation_cycles (
      organization_id,id,inoculum_culture_id,substrate_material_id,status,
      last_flush_number,revision,created_by,created_at,updated_at
    ) values (
      p_organization_id,p_cycle_id,v_culture_id,v_material_id,'incubating',
      0,0,v_user_id,v_server_timestamp,v_server_timestamp
    );
    v_status := 'incubating';
    v_revision := 0;
    v_last_flush := 0;
  else
    if p_expected_revision <> v_revision then
      raise exception 'mycology_revision_conflict' using errcode = '40001';
    end if;
    if v_status in ('closed','aborted') then
      raise exception 'mycology_cycle_terminal' using errcode = '23514';
    end if;
    select c.id into v_payload_culture_id
      from public.cultures c
     where c.organization_id = p_organization_id
       and (c.id::text = v_payload->>'inoculum_culture_id'
            or c.code = v_payload->>'inoculum_culture_id');
    if not found then
      raise exception 'mycology_cycle_lineage_mismatch' using errcode = '23514';
    end if;

    select m.id into v_payload_material_id
      from public.materials m
     where m.organization_id = p_organization_id
       and (m.id::text = v_payload->>'substrate_material_id'
            or m.material_code = v_payload->>'substrate_material_id');
    if not found or v_payload_culture_id is distinct from v_culture_id
       or v_payload_material_id is distinct from v_material_id then
      raise exception 'mycology_cycle_lineage_mismatch' using errcode = '23514';
    end if;
  end if;

  select max(e.occurred_at) into v_last_occurred_at
    from public.mycology_cultivation_events e
   where e.organization_id = p_organization_id and e.cycle_id = p_cycle_id;
  if v_last_occurred_at is not null and v_occurred_at_ts < v_last_occurred_at then
    raise exception 'mycology_event_timestamp_out_of_order' using errcode = '23514';
  end if;

  if exists (
    select 1 from public.mycology_cultivation_events e
    where e.organization_id = p_organization_id and e.event_id = v_event_id
  ) then
    raise exception 'mycology_event_id_already_used' using errcode = '23505';
  end if;

  case v_event_type
    when 'inoculated' then
      if v_revision <> 0 then raise exception 'invalid_mycology_transition' using errcode = '23514'; end if;
    when 'fruiting_initiated' then
      if v_status <> 'incubating' then raise exception 'invalid_mycology_transition' using errcode = '23514'; end if;
      v_status := 'fruiting';
    when 'harvest_recorded' then
      if v_status <> 'fruiting' then raise exception 'invalid_mycology_transition' using errcode = '23514'; end if;
      begin
        if (v_kind->>'flush_number')::numeric <> trunc((v_kind->>'flush_number')::numeric) then
          raise exception 'invalid_mycology_harvest' using errcode = '22023';
        end if;
        v_flush := (v_kind->>'flush_number')::integer;
        v_weight := (v_kind->>'fresh_weight_g')::numeric;
      exception when others then
        raise exception 'invalid_mycology_harvest' using errcode = '22023';
      end;
      if v_flush is null or v_flush <> v_last_flush + 1
         or v_weight is null or v_weight <= 0
         or v_weight::text in ('NaN','Infinity','-Infinity') then
        raise exception 'invalid_mycology_harvest' using errcode = '22023';
      end if;
      v_last_flush := v_flush;
    when 'contamination_reported' then
      if v_status not in ('incubating','fruiting')
         or nullif(btrim(v_kind->>'observation'), '') is null
         or v_kind->>'observation' ~ '[[:cntrl:]]' then
        raise exception 'invalid_mycology_contamination' using errcode = '23514';
      end if;
      v_status := 'quarantined';
    when 'closed' then
      if v_status not in ('incubating','fruiting','quarantined') then
        raise exception 'invalid_mycology_transition' using errcode = '23514';
      end if;
      v_status := 'closed';
    when 'aborted' then
      if v_status not in ('incubating','fruiting','quarantined')
         or (v_kind->>'reason' is not null and (
              nullif(btrim(v_kind->>'reason'), '') is null
              or v_kind->>'reason' ~ '[[:cntrl:]]'
            )) then
        raise exception 'invalid_mycology_transition' using errcode = '23514';
      end if;
      v_status := 'aborted';
  end case;

  v_revision := v_revision + 1;
  v_receipt := jsonb_build_object(
    'operation_id',p_operation_id,
    'event_id',v_event_id,
    'cycle_revision',v_revision,
    'server_timestamp',extract(epoch from v_server_timestamp)::bigint,
    'payload_sha256',lower(p_payload_sha256)
  );

  update public.mycology_cultivation_cycles
     set status = v_status,
         last_flush_number = v_last_flush,
         revision = v_revision,
         updated_at = v_server_timestamp
   where organization_id = p_organization_id and id = p_cycle_id;

  insert into public.mycology_cultivation_events (
    organization_id,cycle_id,event_id,operation_id,event_kind,occurred_at,
    revision,payload,canonical_payload,receipt,actor_user_id,accepted_at
  ) values (
    p_organization_id,p_cycle_id,v_event_id,p_operation_id,v_event_type,
    v_occurred_at_ts,v_revision,v_event->'kind',p_canonical_payload,
    v_receipt,v_user_id,v_server_timestamp
  );

  return v_receipt;
end;
$function$;

revoke all on function public.accept_mycology_cultivation_event(uuid,text,integer,text,text,text)
  from public, anon;
grant execute on function public.accept_mycology_cultivation_event(uuid,text,integer,text,text,text)
  to authenticated;
 then
    raise exception 'invalid_mycology_sync_envelope' using errcode = '22023';
  end if;

  -- Hold the membership row through commit. A concurrent role change/revocation
  -- must serialize either before this check or after this accepted mutation.
  select om.role::text into v_role
    from public.organization_members om
   where om.organization_id = p_organization_id
     and om.user_id = v_user_id
   for share;
  if not found or v_role not in ('member','admin','owner') then
    raise exception 'mycology_write_forbidden' using errcode = '42501';
  end if;

  begin
    v_payload := p_canonical_payload::jsonb;
  exception when others then
    raise exception 'invalid_mycology_payload_json' using errcode = '22023';
  end;

  if jsonb_typeof(v_payload) is distinct from 'object' then
    raise exception 'invalid_mycology_payload_schema' using errcode = '22023';
  end if;
  if (select count(*) from jsonb_object_keys(v_payload)) <> 5
     or jsonb_typeof(v_payload->'schema_version') is distinct from 'number'
     or v_payload->>'schema_version' is distinct from '1'
     or jsonb_typeof(v_payload->'cycle_id') is distinct from 'string'
     or v_payload->>'cycle_id' is distinct from p_cycle_id
     or jsonb_typeof(v_payload->'inoculum_culture_id') is distinct from 'string'
     or jsonb_typeof(v_payload->'substrate_material_id') is distinct from 'string'
     or jsonb_typeof(v_payload->'event') is distinct from 'object' then
    raise exception 'invalid_mycology_payload_schema' using errcode = '22023';
  end if;

  v_event := v_payload->'event';
  if (select count(*) from jsonb_object_keys(v_event)) <> 3 then
    raise exception 'invalid_mycology_payload_schema' using errcode = '22023';
  end if;
  v_kind := v_event->'kind';
  v_event_id := nullif(btrim(v_event->>'event_id'), '');
  v_event_type := v_kind->>'type';
  if v_event_id is null or v_event_id ~ '[[:cntrl:]]'
     or jsonb_typeof(v_event->'event_id') is distinct from 'string'
     or jsonb_typeof(v_event->'occurred_at') is distinct from 'number'
     or jsonb_typeof(v_kind) is distinct from 'object'
     or v_event_type is null or v_event_type not in ('inoculated','fruiting_initiated','harvest_recorded',
                             'contamination_reported','closed','aborted') then
    raise exception 'invalid_mycology_event' using errcode = '22023';
  end if;

  begin
    if (v_event->>'occurred_at')::numeric <> trunc((v_event->>'occurred_at')::numeric) then
      raise exception 'invalid_mycology_event_timestamp' using errcode = '22023';
    end if;
    v_occurred_at := (v_event->>'occurred_at')::bigint;
    v_occurred_at_ts := to_timestamp(v_occurred_at::double precision);
  exception when others then
    raise exception 'invalid_mycology_event_timestamp' using errcode = '22023';
  end;

  case v_event_type
    when 'harvest_recorded' then
      if (select count(*) from jsonb_object_keys(v_kind)) <> 3
         or not (v_kind ? 'flush_number')
         or not (v_kind ? 'fresh_weight_g')
         or jsonb_typeof(v_kind->'flush_number') is distinct from 'number'
         or jsonb_typeof(v_kind->'fresh_weight_g') is distinct from 'number' then
        raise exception 'invalid_mycology_harvest' using errcode = '22023';
      end if;
    when 'contamination_reported' then
      if (select count(*) from jsonb_object_keys(v_kind)) <> 2
         or not (v_kind ? 'observation')
         or jsonb_typeof(v_kind->'observation') is distinct from 'string' then
        raise exception 'invalid_mycology_contamination' using errcode = '22023';
      end if;
    when 'aborted' then
      if (select count(*) from jsonb_object_keys(v_kind)) <> 2 or not (v_kind ? 'reason')
         or (jsonb_typeof(v_kind->'reason') not in ('string','null')) then
        raise exception 'invalid_mycology_abort' using errcode = '22023';
      end if;
    else
      if (select count(*) from jsonb_object_keys(v_kind)) <> 1 then
        raise exception 'invalid_mycology_event_fields' using errcode = '22023';
      end if;
  end case;

  -- Serialize duplicate operation IDs and same-cycle revisions independently.
  perform pg_advisory_xact_lock(hashtextextended(
    p_organization_id::text || ':' || v_user_id::text || ':mycology-operation:' || p_operation_id, 0));
  perform pg_advisory_xact_lock(hashtextextended(
    p_organization_id::text || ':mycology-cycle:' || p_cycle_id, 0));

  select e.canonical_payload, e.receipt
    into v_existing
    from public.mycology_cultivation_events e
   where e.organization_id = p_organization_id
     and e.actor_user_id = v_user_id
     and e.operation_id = p_operation_id;
  if found then
    if v_existing.canonical_payload is distinct from p_canonical_payload then
      raise exception 'mycology_operation_payload_mismatch' using errcode = '22023';
    end if;
    return v_existing.receipt;
  end if;

  select c.status, c.revision, c.last_flush_number,
         c.inoculum_culture_id, c.substrate_material_id
    into v_status, v_revision, v_last_flush, v_culture_id, v_material_id
    from public.mycology_cultivation_cycles c
   where c.organization_id = p_organization_id and c.id = p_cycle_id
   for update;

  if not found then
    if v_event_type <> 'inoculated' or p_expected_revision <> 0 then
      raise exception 'mycology_cycle_not_found_or_revision_conflict' using errcode = '40001';
    end if;
    select c.id into v_culture_id
      from public.cultures c
     where c.organization_id = p_organization_id
       and (c.id::text = v_payload->>'inoculum_culture_id'
            or c.code = v_payload->>'inoculum_culture_id');
    if not found then
      raise exception 'mycology_inoculum_culture_not_found' using errcode = '22023';
    end if;

    select m.id into v_material_id
      from public.materials m
     where m.organization_id = p_organization_id
       and (m.id::text = v_payload->>'substrate_material_id'
            or m.material_code = v_payload->>'substrate_material_id');
    if not found then
      raise exception 'mycology_substrate_material_not_found' using errcode = '22023';
    end if;

    select
      private.get_biological_domain(p_organization_id, 'culture', c.id, c.metadata ->> 'domain'),
      private.get_biological_domain(p_organization_id, 'material', m.id, m.metadata ->> 'domain')
      into v_culture_domain, v_material_domain
      from public.cultures c
      cross join public.materials m
     where c.organization_id = p_organization_id
       and c.id = v_culture_id
       and m.organization_id = p_organization_id
       and m.id = v_material_id;
    if not found or v_culture_domain is distinct from 'mycology'
       or v_material_domain is distinct from 'mycology' then
      raise exception 'mycology_cycle_lineage_out_of_domain' using errcode = '23514';
    end if;

    insert into public.mycology_cultivation_cycles (
      organization_id,id,inoculum_culture_id,substrate_material_id,status,
      last_flush_number,revision,created_by,created_at,updated_at
    ) values (
      p_organization_id,p_cycle_id,v_culture_id,v_material_id,'incubating',
      0,0,v_user_id,v_server_timestamp,v_server_timestamp
    );
    v_status := 'incubating';
    v_revision := 0;
    v_last_flush := 0;
  else
    if p_expected_revision <> v_revision then
      raise exception 'mycology_revision_conflict' using errcode = '40001';
    end if;
    if v_status in ('closed','aborted') then
      raise exception 'mycology_cycle_terminal' using errcode = '23514';
    end if;
    select c.id into v_payload_culture_id
      from public.cultures c
     where c.organization_id = p_organization_id
       and (c.id::text = v_payload->>'inoculum_culture_id'
            or c.code = v_payload->>'inoculum_culture_id');
    if not found then
      raise exception 'mycology_cycle_lineage_mismatch' using errcode = '23514';
    end if;

    select m.id into v_payload_material_id
      from public.materials m
     where m.organization_id = p_organization_id
       and (m.id::text = v_payload->>'substrate_material_id'
            or m.material_code = v_payload->>'substrate_material_id');
    if not found or v_payload_culture_id is distinct from v_culture_id
       or v_payload_material_id is distinct from v_material_id then
      raise exception 'mycology_cycle_lineage_mismatch' using errcode = '23514';
    end if;
  end if;

  select max(e.occurred_at) into v_last_occurred_at
    from public.mycology_cultivation_events e
   where e.organization_id = p_organization_id and e.cycle_id = p_cycle_id;
  if v_last_occurred_at is not null and v_occurred_at_ts < v_last_occurred_at then
    raise exception 'mycology_event_timestamp_out_of_order' using errcode = '23514';
  end if;

  if exists (
    select 1 from public.mycology_cultivation_events e
    where e.organization_id = p_organization_id and e.event_id = v_event_id
  ) then
    raise exception 'mycology_event_id_already_used' using errcode = '23505';
  end if;

  case v_event_type
    when 'inoculated' then
      if v_revision <> 0 then raise exception 'invalid_mycology_transition' using errcode = '23514'; end if;
    when 'fruiting_initiated' then
      if v_status <> 'incubating' then raise exception 'invalid_mycology_transition' using errcode = '23514'; end if;
      v_status := 'fruiting';
    when 'harvest_recorded' then
      if v_status <> 'fruiting' then raise exception 'invalid_mycology_transition' using errcode = '23514'; end if;
      begin
        if (v_kind->>'flush_number')::numeric <> trunc((v_kind->>'flush_number')::numeric) then
          raise exception 'invalid_mycology_harvest' using errcode = '22023';
        end if;
        v_flush := (v_kind->>'flush_number')::integer;
        v_weight := (v_kind->>'fresh_weight_g')::numeric;
      exception when others then
        raise exception 'invalid_mycology_harvest' using errcode = '22023';
      end;
      if v_flush is null or v_flush <> v_last_flush + 1
         or v_weight is null or v_weight <= 0
         or v_weight::text in ('NaN','Infinity','-Infinity') then
        raise exception 'invalid_mycology_harvest' using errcode = '22023';
      end if;
      v_last_flush := v_flush;
    when 'contamination_reported' then
      if v_status not in ('incubating','fruiting')
         or nullif(btrim(v_kind->>'observation'), '') is null
         or v_kind->>'observation' ~ '[[:cntrl:]]' then
        raise exception 'invalid_mycology_contamination' using errcode = '23514';
      end if;
      v_status := 'quarantined';
    when 'closed' then
      if v_status not in ('incubating','fruiting','quarantined') then
        raise exception 'invalid_mycology_transition' using errcode = '23514';
      end if;
      v_status := 'closed';
    when 'aborted' then
      if v_status not in ('incubating','fruiting','quarantined')
         or (v_kind->>'reason' is not null and (
              nullif(btrim(v_kind->>'reason'), '') is null
              or v_kind->>'reason' ~ '[[:cntrl:]]'
            )) then
        raise exception 'invalid_mycology_transition' using errcode = '23514';
      end if;
      v_status := 'aborted';
  end case;

  v_revision := v_revision + 1;
  v_receipt := jsonb_build_object(
    'operation_id',p_operation_id,
    'event_id',v_event_id,
    'cycle_revision',v_revision,
    'server_timestamp',extract(epoch from v_server_timestamp)::bigint,
    'payload_sha256',lower(p_payload_sha256)
  );

  update public.mycology_cultivation_cycles
     set status = v_status,
         last_flush_number = v_last_flush,
         revision = v_revision,
         updated_at = v_server_timestamp
   where organization_id = p_organization_id and id = p_cycle_id;

  insert into public.mycology_cultivation_events (
    organization_id,cycle_id,event_id,operation_id,event_kind,occurred_at,
    revision,payload,canonical_payload,receipt,actor_user_id,accepted_at
  ) values (
    p_organization_id,p_cycle_id,v_event_id,p_operation_id,v_event_type,
    v_occurred_at_ts,v_revision,v_event->'kind',p_canonical_payload,
    v_receipt,v_user_id,v_server_timestamp
  );

  return v_receipt;
end;
$function$;

revoke all on function public.accept_mycology_cultivation_event(uuid,text,integer,text,text,text)
  from public, anon;
grant execute on function public.accept_mycology_cultivation_event(uuid,text,integer,text,text,text)
  to authenticated;
