-- Link a Product Passport lot to a released CultureOps batch without exposing internal IDs.
alter table public.lots
  add column source_organization_id uuid,
  add column source_batch_id uuid,
  add column publish_source_traceability boolean not null default false,
  add constraint lots_source_batch_pair_check
    check ((source_organization_id is null) = (source_batch_id is null)),
  add constraint lots_source_batch_fk
    foreign key (source_organization_id, source_batch_id)
    references public.batches(organization_id, id) on delete restrict,
  add constraint lots_public_traceability_requires_source_check
    check (not publish_source_traceability or source_batch_id is not null);

create index lots_source_batch_idx
  on public.lots(source_organization_id, source_batch_id)
  where source_batch_id is not null;

create or replace function public.passport_snapshot_is_safe(p_snapshot jsonb)
returns boolean
language plpgsql
immutable
set search_path to ''
as $function$
declare
  v_key text;
  v_traceability jsonb;
begin
  if p_snapshot is null or pg_catalog.jsonb_typeof(p_snapshot) <> 'object' then
    return false;
  end if;

  for v_key in select pg_catalog.jsonb_object_keys(p_snapshot) loop
    if not (v_key = any(array[
      'schema_version','passport_code','product','lot','quality','status',
      'published_at','alerts','documents','traceability'
    ]::text[])) then
      return false;
    end if;
  end loop;

  v_traceability := pg_catalog.jsonb_extract_path(p_snapshot,'traceability');
  if v_traceability is null or pg_catalog.jsonb_typeof(v_traceability) = 'null' then
    return true;
  end if;
  if pg_catalog.jsonb_typeof(v_traceability) <> 'object' then
    return false;
  end if;

  for v_key in select pg_catalog.jsonb_object_keys(v_traceability) loop
    if not (v_key = any(array[
      'source_batch_type','culture_type','organism','strain','generation','produced_on'
    ]::text[])) then
      return false;
    end if;
  end loop;

  return true;
end;
$function$;

revoke all on function public.passport_snapshot_is_safe(jsonb) from public, anon, authenticated;
grant execute on function public.passport_snapshot_is_safe(jsonb) to service_role;

alter table public.passport_versions
  drop constraint if exists passport_versions_snapshot_check;
alter table public.passport_versions
  add constraint passport_versions_snapshot_check
  check (public.passport_snapshot_is_safe(snapshot));

create or replace function public.create_lot_with_audit(
  p_product_id uuid, p_lot_code text, p_manufactured_on date, p_expires_on date,
  p_quantity numeric, p_quantity_unit text, p_internal_notes text,
  p_source_organization_id uuid, p_source_batch_id uuid,
  p_publish_source_traceability boolean, p_actor_id uuid
)
returns uuid
language plpgsql
set search_path to ''
as $function$
declare v_lot_id uuid;
begin
  if p_actor_id is null then raise exception 'actor_id_required' using errcode='22023'; end if;
  if (p_quantity is null) <> (nullif(pg_catalog.btrim(p_quantity_unit), '') is null) then
    raise exception 'quantity_and_unit_must_be_provided_together' using errcode='22023';
  end if;
  if not exists (select 1 from public.products p where p.id=p_product_id and p.lifecycle_status='active') then
    raise exception 'product_not_active_or_not_found' using errcode='23514';
  end if;
  if (p_source_organization_id is null) <> (p_source_batch_id is null) then
    raise exception 'source_batch_pair_required' using errcode='22023';
  end if;
  if coalesce(p_publish_source_traceability,false) and p_source_batch_id is null then
    raise exception 'public_traceability_requires_source_batch' using errcode='22023';
  end if;
  if p_source_batch_id is not null then
    if not exists (
      select 1 from public.organization_members om
      where om.organization_id=p_source_organization_id and om.user_id=p_actor_id
    ) then raise exception 'source_batch_organization_forbidden' using errcode='42501'; end if;
    if not exists (
      select 1 from public.batches b
      where b.organization_id=p_source_organization_id
        and b.id=p_source_batch_id and b.status='released'
    ) then raise exception 'source_batch_not_released_or_not_found' using errcode='23514'; end if;
  end if;

  insert into public.lots (
    product_id,lot_code,manufactured_on,expires_on,quantity,quantity_unit,
    internal_notes,source_organization_id,source_batch_id,
    publish_source_traceability,created_by
  )
  values (
    p_product_id,pg_catalog.upper(pg_catalog.btrim(p_lot_code)),
    p_manufactured_on,p_expires_on,p_quantity,
    nullif(pg_catalog.btrim(p_quantity_unit),''),
    nullif(pg_catalog.btrim(p_internal_notes),''),
    p_source_organization_id,p_source_batch_id,
    coalesce(p_publish_source_traceability,false),p_actor_id
  )
  returning id into v_lot_id;

  insert into public.lot_events(lot_id,event_type,actor_id,details)
  values (v_lot_id,'created',p_actor_id,pg_catalog.jsonb_build_object(
    'lot_code',pg_catalog.upper(pg_catalog.btrim(p_lot_code)),
    'source_batch_linked',p_source_batch_id is not null
  ));
  insert into public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  values (p_actor_id,'lot.created','lot',v_lot_id::text,'success',
    pg_catalog.jsonb_build_object('permission','lots:create','source','admin_ui',
      'source_batch_linked',p_source_batch_id is not null));
  return v_lot_id;
end;
$function$;

revoke all on function public.create_lot_with_audit(
  uuid,text,date,date,numeric,text,text,uuid,uuid,boolean,uuid
) from public, anon, authenticated;
grant execute on function public.create_lot_with_audit(
  uuid,text,date,date,numeric,text,text,uuid,uuid,boolean,uuid
) to service_role;

create or replace function public.release_lot_with_audit(p_lot_id uuid, p_actor_id uuid)
returns uuid language plpgsql set search_path to ''
as $function$
declare v_lot public.lots%rowtype;
begin
  if p_actor_id is null then raise exception 'actor_id_required' using errcode='22023'; end if;
  select * into v_lot from public.lots where id=p_lot_id for update;
  if not found or v_lot.status<>'awaiting_checks' then
    raise exception 'lot_not_found_or_not_awaiting_checks' using errcode='P0002';
  end if;
  if v_lot.source_batch_id is not null and not exists (
    select 1 from public.batches b
    where b.organization_id=v_lot.source_organization_id
      and b.id=v_lot.source_batch_id and b.status='released'
  ) then raise exception 'source_batch_not_released' using errcode='23514'; end if;
  update public.lots set status='released',updated_at=pg_catalog.now() where id=p_lot_id;
  insert into public.lot_events(lot_id,event_type,actor_id,details)
  values (p_lot_id,'status_changed',p_actor_id,
    pg_catalog.jsonb_build_object('from','awaiting_checks','to','released','reason','quality_release'));
  insert into public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  values (p_actor_id,'quality.released','lot',p_lot_id::text,'success',
    pg_catalog.jsonb_build_object('source','admin_ui'));
  return p_lot_id;
end;
$function$;

create or replace function public.publish_passport_with_audit(p_passport_id uuid, p_actor_id uuid)
returns integer language plpgsql set search_path to ''
as $function$
declare
  v_passport public.passports%rowtype;
  v_lot public.lots%rowtype;
  v_product public.products%rowtype;
  v_category public.product_categories%rowtype;
  v_version integer;
  v_snapshot jsonb;
  v_alerts jsonb;
  v_checks integer;
  v_traceability jsonb := null;
begin
  if p_actor_id is null then raise exception 'actor_id_required' using errcode='22023'; end if;
  select * into v_passport from public.passports where id=p_passport_id for update;
  if not found or v_passport.status not in ('draft','published') then
    raise exception 'passport_not_publishable' using errcode='P0002';
  end if;
  select * into v_lot from public.lots where id=v_passport.lot_id;
  if not found or v_lot.status<>'released' then raise exception 'lot_not_released' using errcode='23514'; end if;
  select * into v_product from public.products where id=v_lot.product_id;
  select * into v_category from public.product_categories where id=v_product.category_id;

  select count(*) into v_checks from public.quality_checks
  where lot_id=v_lot.id and result='pass' and reviewed_by is not null and reviewed_at is not null;
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
    'title',a.public_title,'summary',a.public_summary,'scope',a.scope_type,'published_at',a.published_at
  ) order by a.published_at desc),'[]'::jsonb) into v_alerts
  from public.alerts a
  where a.status='published'
    and ((a.scope_type='lot' and a.lot_id=v_lot.id)
      or (a.scope_type='product' and a.product_id=v_product.id)
      or (a.scope_type='family' and a.category_id=v_product.category_id));

  if v_lot.source_batch_id is not null then
    if not exists (select 1 from public.batches b
      where b.organization_id=v_lot.source_organization_id
        and b.id=v_lot.source_batch_id and b.status='released') then
      raise exception 'source_batch_not_released' using errcode='23514';
    end if;
    if v_lot.publish_source_traceability then
      select pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
        'source_batch_type',b.batch_type,
        'culture_type',c.culture_type,
        'organism',o.scientific_name,
        'strain',coalesce(nullif(s.designation,''),s.strain_code),
        'generation',m.generation,
        'produced_on',coalesce(b.completed_at,b.started_at)
      )) into v_traceability
      from public.batches b
      left join public.cultures c
        on c.organization_id=b.organization_id and c.id=b.culture_id
      left join public.materials m
        on m.organization_id=b.organization_id and m.id=coalesce(b.material_id,c.material_id)
      left join public.strains s
        on s.organization_id=m.organization_id and s.id=m.strain_id
      left join public.organisms o on o.id=s.organism_id
      where b.organization_id=v_lot.source_organization_id
        and b.id=v_lot.source_batch_id and b.status='released';
      if v_traceability is null
         or v_traceability='{}'::jsonb
         or v_traceability->>'organism' is null
         or v_traceability->>'strain' is null then
        raise exception 'source_traceability_unavailable' using errcode='23514';
      end if;
    end if;
  end if;

  v_version:=v_passport.current_version+1;
  v_snapshot:=pg_catalog.jsonb_build_object(
    'schema_version','1.0','passport_code',v_lot.lot_code,
    'product',pg_catalog.jsonb_build_object('code',v_product.code,'name',v_product.name_fr,
      'category',v_category.name_fr,'description',v_product.public_description_fr,'usage',v_product.public_usage_fr),
    'lot',pg_catalog.jsonb_build_object('code',v_lot.lot_code,
      'manufactured_on',v_lot.manufactured_on,'expires_on',v_lot.expires_on),
    'quality',pg_catalog.jsonb_build_object('status','released','reviewed_passing_checks',v_checks),
    'traceability',v_traceability,
    'status',v_lot.status,'published_at',pg_catalog.now(),'alerts',v_alerts,'documents','[]'::jsonb
  );
  insert into public.passport_versions(passport_id,version,snapshot,published_by)
  values(v_passport.id,v_version,v_snapshot,p_actor_id);
  update public.passports set status='published',current_version=v_version,
    published_by=p_actor_id,published_at=pg_catalog.now(),revoked_by=null,revoked_at=null
  where id=v_passport.id;
  insert into public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  values(p_actor_id,'passport.published','passport',v_passport.id::text,'success',
    pg_catalog.jsonb_build_object('version',v_version,'lotId',v_lot.id::text,
      'sourceBatchLinked',v_lot.source_batch_id is not null,
      'publicTraceability',v_lot.publish_source_traceability));
  return v_version;
end;
$function$;
