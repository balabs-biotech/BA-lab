-- Isolated reconstruction test for the BA Labs product-passport schema.
\set ON_ERROR_STOP on
begin;
do $$ begin
  if not exists(select 1 from pg_roles where rolname='anon') then create role anon nologin; end if;
  if not exists(select 1 from pg_roles where rolname='authenticated') then create role authenticated nologin; end if;
  if not exists(select 1 from pg_roles where rolname='service_role') then create role service_role nologin; end if;
end $$;
create schema if not exists auth;
create table if not exists auth.users(id uuid primary key);
create schema if not exists storage;
create table if not exists public.audit_events(
  id uuid primary key default gen_random_uuid(), actor_id uuid, action text not null,
  target_type text not null, target_id text not null, occurred_at timestamptz not null default now(),
  outcome text not null, metadata jsonb not null default '{}'::jsonb, request_id text,
  created_at timestamptz not null default now()
);
create table if not exists storage.buckets(
  id text primary key, name text not null, public boolean not null default false,
  file_size_limit bigint, allowed_mime_types text[]
);
create table if not exists public.organizations (id uuid primary key);
create table if not exists public.organization_members (
  organization_id uuid not null references public.organizations(id),
  user_id uuid not null references auth.users(id),
  primary key (organization_id,user_id)
);
create table if not exists public.organisms (id uuid primary key, scientific_name text not null);
create table if not exists public.strains (
  organization_id uuid not null, id uuid not null, organism_id uuid,
  strain_code text not null, designation text,
  primary key (organization_id,id)
);
create table if not exists public.materials (
  organization_id uuid not null, id uuid not null, material_code text not null,
  generation integer, strain_id uuid,
  primary key (organization_id,id)
);
create table if not exists public.cultures (
  organization_id uuid not null, id uuid not null, code text not null,
  culture_type text not null, material_id uuid,
  primary key (organization_id,id)
);
create table if not exists public.batches (
  organization_id uuid not null, id uuid not null, batch_code text not null,
  batch_type text not null, status text not null, started_at timestamptz,
  completed_at timestamptz, culture_id uuid, material_id uuid,
  primary key (organization_id,id)
);

drop table if exists public.alerts, public.incidents, public.documents, public.quality_checks,
  public.passport_versions, public.passports, public.lot_events, public.lots,
  public.products, public.product_categories, public.user_roles cascade;
\ir ../migrations/20261123110000_reconcile_product_passport_schema.sql
\ir ../migrations/20261123120000_product_passport_workflow_rpcs.sql
\ir ../migrations/20261202090000_link_product_lots_to_cultureops.sql
\ir ../migrations/20261202100000_recover_draft_passport_qr.sql
\ir ../migrations/20261203090000_enforce_alert_independent_approval.sql
\ir ../migrations/20261203110000_enforce_quality_release_and_passport_revocation.sql
\ir ../migrations/20261203120000_align_quality_release_trigger_with_current_checks.sql
\ir ../migrations/20261203130000_guard_published_passport_source_mutation.sql
\ir ../migrations/20261203140000_refresh_passports_on_alert_publication.sql
\ir ../migrations/20261203150000_protect_released_quality_check_ownership.sql


do $$
declare n integer; is_private boolean;
begin
  select count(*) into n from pg_tables where schemaname='public' and tablename in
    ('product_categories','products','lots','passports','passport_versions','quality_checks','documents','incidents','alerts','lot_events','user_roles');
  if n <> 11 then raise exception 'Expected 11 passport tables, found %',n; end if;
  if exists(select 1 from pg_tables where schemaname='public' and tablename in
    ('product_categories','products','lots','passports','passport_versions','quality_checks','documents','incidents','alerts','lot_events','user_roles') and not rowsecurity) then
    raise exception 'RLS is not enabled on every passport table';
  end if;
  if exists(select 1 from pg_policies where schemaname='public' and tablename in
    ('product_categories','products','lots','passports','passport_versions','quality_checks','documents','incidents','alerts','lot_events','user_roles')) then
    raise exception 'Unexpected direct client policy on operational passport tables';
  end if;
  select not public into is_private from storage.buckets where id='ba-labs-documents';
  if is_private is distinct from true then raise exception 'Passport document bucket must be private'; end if;
  if not exists(select 1 from information_schema.columns where table_schema='public' and table_name='documents' and column_name='updated_at') then
    raise exception 'Documents updated_at column missing';
  end if;
  if not exists(select 1 from pg_trigger where tgname='documents_set_updated_at' and not tgisinternal) then
    raise exception 'Documents updated_at trigger missing';
  end if;
  if not exists(select 1 from pg_trigger where tgname='passport_version_publication_guard' and not tgisinternal) then
    raise exception 'Passport publication guard trigger missing';
  end if;
  if not exists(select 1 from pg_trigger where tgname='passport_versions_immutable' and not tgisinternal) then
    raise exception 'Immutable passport-version trigger missing';
  end if;
  if (select count(distinct p.proname) from pg_proc p join pg_namespace n on n.oid=p.pronamespace
      where n.nspname='public' and p.proname in (
        'approve_alert_with_audit','archive_document_with_audit','create_alert_draft_with_audit',
        'create_incident_with_scope_with_audit','create_lot_with_audit','create_passport_draft_with_audit',
        'create_product_with_public_info_with_audit','publish_alert_with_audit','publish_passport_with_audit',
        'record_quality_check_with_audit','register_document_upload_with_audit','release_lot_with_audit',
        'review_quality_check_with_audit','revoke_passport_with_audit','rotate_passport_token_with_audit',
        'transition_lot_with_audit','update_incident_with_audit'
      )) <> 17 then raise exception 'Expected all 17 product-passport workflow RPCs'; end if;
  if exists(
    select 1 from pg_proc p join pg_namespace n on n.oid=p.pronamespace
    where n.nspname='public' and p.proname in (
      'approve_alert_with_audit','archive_document_with_audit','create_alert_draft_with_audit',
      'create_incident_with_scope_with_audit','create_lot_with_audit','create_passport_draft_with_audit',
      'create_product_with_public_info_with_audit','publish_alert_with_audit','publish_passport_with_audit',
      'record_quality_check_with_audit','register_document_upload_with_audit','release_lot_with_audit',
      'review_quality_check_with_audit','revoke_passport_with_audit','rotate_passport_token_with_audit',
      'transition_lot_with_audit','update_incident_with_audit'
    ) and (p.prosecdef or not has_function_privilege('service_role',p.oid,'EXECUTE')
      or has_function_privilege('anon',p.oid,'EXECUTE')
      or has_function_privilege('authenticated',p.oid,'EXECUTE'))
  ) then raise exception 'Workflow RPC must be invoker-rights, service_role-only'; end if;
end $$;

-- Validate the public snapshot allowlist independently from the publishing RPC.
do $snapshot_allowlist$
begin
  if not public.passport_snapshot_is_safe(pg_catalog.jsonb_build_object(
    'schema_version','1.0',
    'traceability',pg_catalog.jsonb_build_object('organism','Pleurotus ostreatus','strain','P80')
  )) then
    raise exception 'A valid public traceability snapshot was rejected';
  end if;

  if public.passport_snapshot_is_safe(pg_catalog.jsonb_build_object(
    'schema_version','1.0',
    'traceability',pg_catalog.jsonb_build_object('organism','Pleurotus ostreatus','internal_batch_id','secret')
  )) then
    raise exception 'An internal traceability field was accepted in the public snapshot';
  end if;

  if public.passport_snapshot_is_safe(pg_catalog.jsonb_build_object(
    'schema_version','1.0','internal_notes','secret'
  )) then
    raise exception 'An internal top-level field was accepted in the public snapshot';
  end if;
end $snapshot_allowlist$;

-- Exercise the complete synthetic lifecycle without touching live BA Labs data.
do $$
declare
  actor_operator uuid := '00000000-0000-4000-8000-000000000001';
  actor_reviewer uuid := '00000000-0000-4000-8000-000000000002';
  token_hash text := repeat('a',64);
  category_id uuid;
  product_id uuid;
  lot_id uuid;
  check_id uuid;
  v_passport_id uuid;
  v_version_no integer;
  v_expected_version integer;
  v_snapshot jsonb;
  incident_id uuid;
  alert_id uuid;
  product_incident_id uuid;
  family_incident_id uuid;
  product_alert_id uuid;
  family_alert_id uuid;
begin
  insert into auth.users(id) values(actor_operator),(actor_reviewer) on conflict do nothing;
  insert into public.product_categories(code,name_fr) values('TEST','Catégorie test') returning id into category_id;

  product_id := public.create_product_with_public_info_with_audit(
    category_id,'BA-TEST-001','Produit fixture',null,null,null,
    'Description interne fixture','Description publique fixture','Utilisation fixture',actor_operator
  );
  lot_id := public.create_lot_with_audit(
    product_id,'LOT-TEST-001',date '2026-11-23',date '2027-11-23',1,'unité',null,actor_operator
  );
  perform public.transition_lot_with_audit(lot_id,'in_production',null,actor_operator);
  perform public.transition_lot_with_audit(lot_id,'awaiting_checks',null,actor_operator);

  check_id := public.record_quality_check_with_audit(
    lot_id,'Inspection visuelle','pass','Contrôle fixture',actor_operator
  );
  begin
    perform public.review_quality_check_with_audit(check_id,actor_operator);
    raise exception 'Self-review unexpectedly accepted';
  exception when no_data_found then
    null;
  end;
  perform public.review_quality_check_with_audit(check_id,actor_reviewer);
  perform public.release_lot_with_audit(lot_id,actor_reviewer);

  v_passport_id := public.create_passport_draft_with_audit(lot_id,token_hash,actor_operator);
  -- The one-time QR token may be lost before publication; a draft must be recoverable.
  perform public.rotate_passport_token_with_audit(v_passport_id,repeat('d',64),actor_operator);
  if not exists(select 1 from public.passports where id=v_passport_id and status='draft' and qr_token_hash=repeat('d',64)) then
    raise exception 'Draft QR token rotation did not replace the token';
  end if;
  v_version_no := public.publish_passport_with_audit(v_passport_id,actor_reviewer);

  select pv.snapshot into v_snapshot
  from public.passport_versions pv
  where pv.passport_id=v_passport_id and pv.version=v_version_no;

  if v_version_no <> 1 then raise exception 'Expected first passport version, got %',v_version_no; end if;
  if v_snapshot #>> '{product,name}' <> 'Produit fixture' then raise exception 'Published v_snapshot product name mismatch'; end if;
  if v_snapshot #>> '{lot,code}' <> 'LOT-TEST-001' then raise exception 'Published v_snapshot lot code mismatch'; end if;
  if v_snapshot #>> '{quality,status}' <> 'released' then raise exception 'Published v_snapshot quality state mismatch'; end if;
  if v_snapshot->'alerts' <> '[]'::jsonb then raise exception 'Unexpected fixture alerts'; end if;
  if v_snapshot ? 'internal_notes' then raise exception 'Internal lot notes leaked into public v_snapshot'; end if;
  if not exists(
    select 1 from public.passports p
    join public.passport_versions pv on pv.passport_id=p.id and pv.version=p.current_version
    where p.id=v_passport_id and p.qr_token_hash=repeat('d',64) and p.status='published'
      and pv.snapshot=v_snapshot
  ) then raise exception 'QR hash does not resolve to the current published v_snapshot'; end if;

  -- Publishing a related alert must refresh the immutable QR version without rotating its token.
  incident_id := public.create_incident_with_scope_with_audit(
    'lot',lot_id,null,null,'high','Incident fixture','Description interne',actor_operator
  );
  alert_id := public.create_alert_draft_with_audit(
    incident_id,'Alerte fixture','Résumé public de l’alerte',actor_operator
  );
  perform public.approve_alert_with_audit(alert_id,actor_reviewer);
  perform public.publish_alert_with_audit(alert_id,actor_reviewer);
  select current_version into v_version_no from public.passports where id=v_passport_id;
  if v_version_no <> 2 then
    raise exception 'Publishing a related alert did not create passport version 2';
  end if;
  select snapshot into v_snapshot from public.passport_versions
    where passport_id=v_passport_id and version=v_version_no;
  if v_snapshot #>> '{alerts,0,title}' <> 'Alerte fixture'
     or v_snapshot #>> '{alerts,0,summary}' <> 'Résumé public de l’alerte' then
    raise exception 'Published alert missing from refreshed QR snapshot';
  end if;
  if not exists(select 1 from public.passports where id=v_passport_id and status='published' and qr_token_hash=repeat('d',64)) then
    raise exception 'Alert publication unexpectedly invalidated the existing QR token';
  end if;

  -- Product- and family-scoped alerts must refresh every matching published passport too.
  product_incident_id := public.create_incident_with_scope_with_audit(
    'product',null,product_id,null,'medium','Incident produit fixture','Description interne',actor_operator
  );
  product_alert_id := public.create_alert_draft_with_audit(
    product_incident_id,'Alerte produit fixture','Résumé produit',actor_operator
  );
  perform public.approve_alert_with_audit(product_alert_id,actor_reviewer);
  perform public.publish_alert_with_audit(product_alert_id,actor_reviewer);

  family_incident_id := public.create_incident_with_scope_with_audit(
    'family',null,null,category_id,'medium','Incident famille fixture','Description interne',actor_operator
  );
  family_alert_id := public.create_alert_draft_with_audit(
    family_incident_id,'Alerte famille fixture','Résumé famille',actor_operator
  );
  perform public.approve_alert_with_audit(family_alert_id,actor_reviewer);
  perform public.publish_alert_with_audit(family_alert_id,actor_reviewer);

  select current_version into v_version_no from public.passports where id=v_passport_id;
  if v_version_no <> 4 then
    raise exception 'Lot, product and family alerts should produce three QR versions, current version is %',v_version_no;
  end if;
  select snapshot into v_snapshot from public.passport_versions
    where passport_id=v_passport_id and version=v_version_no;
  if jsonb_array_length(v_snapshot->'alerts') <> 3
     or not exists(select 1 from jsonb_array_elements(v_snapshot->'alerts') as items(item) where item->>'title'='Alerte fixture')
     or not exists(select 1 from jsonb_array_elements(v_snapshot->'alerts') as items(item) where item->>'title'='Alerte produit fixture')
     or not exists(select 1 from jsonb_array_elements(v_snapshot->'alerts') as items(item) where item->>'title'='Alerte famille fixture') then
    raise exception 'One or more lot/product/family alerts are missing from the QR snapshot';
  end if;

  -- Source fields represented in a published QR snapshot cannot drift silently.
  begin
    update public.lots set expires_on = expires_on + 1 where id = lot_id;
    raise exception 'Published lot source data unexpectedly changed';
  exception when check_violation then
    if sqlerrm <> 'published_passport_source_immutable' then raise; end if;
  end;
  begin
    update public.products set name_fr = 'Nom modifié' where id = product_id;
    raise exception 'Published product source data unexpectedly changed';
  exception when check_violation then
    if sqlerrm <> 'published_passport_source_immutable' then raise; end if;
  end;
  begin
    update public.product_categories set name_fr = 'Catégorie modifiée' where id = category_id;
    raise exception 'Published category source data unexpectedly changed';
  exception when check_violation then
    if sqlerrm <> 'published_passport_source_immutable' then raise; end if;
  end;

  -- After explicit revocation, corrections are allowed while the immutable old version remains.
  perform public.revoke_passport_with_audit(v_passport_id,actor_reviewer);
  update public.lots set expires_on = expires_on + 1 where id = lot_id;
  update public.products set name_fr = 'Nom corrigé' where id = product_id;
  update public.product_categories set name_fr = 'Catégorie corrigée' where id = category_id;
  if not exists (
    select 1 from public.passport_versions
    where passport_id = v_passport_id and version = v_version_no
      and snapshot = v_snapshot
  ) then
    raise exception 'Revocation or source correction changed the immutable published snapshot';
  end if;
  v_expected_version := v_version_no + 1;
  perform public.rotate_passport_token_with_audit(v_passport_id,repeat('e',64),actor_operator);
  if not exists(select 1 from public.passports where id=v_passport_id and status='draft' and qr_token_hash=repeat('e',64) and current_version=v_version_no) then
    raise exception 'Revoked passport QR rotation did not preserve its version history';
  end if;
  v_version_no := public.publish_passport_with_audit(v_passport_id,actor_reviewer);
  if v_version_no <> v_expected_version then raise exception 'Expected corrected passport version %, got %',v_expected_version,v_version_no; end if;
  select snapshot into v_snapshot from public.passport_versions
    where passport_id=v_passport_id and version=v_version_no;
  if v_snapshot #>> '{product,name}' <> 'Nom corrigé'
     or v_snapshot #>> '{product,category}' <> 'Catégorie corrigée'
     or v_snapshot #>> '{lot,expires_on}' <> date '2027-11-24'::text then
    raise exception 'Republished QR snapshot does not contain corrected source fields';
  end if;
end $$;

-- CultureOps batch linkage is tenant-scoped and public biological details are opt-in.
do $$
declare
  actor_id uuid := '00000000-0000-4000-8000-000000000011';
  reviewer_id uuid := '00000000-0000-4000-8000-000000000012';
  organization_id uuid := '00000000-0000-4000-8000-000000000021';
  other_organization_id uuid := '00000000-0000-4000-8000-000000000022';
  organism_id uuid := '00000000-0000-4000-8000-000000000031';
  strain_id uuid := '00000000-0000-4000-8000-000000000032';
  material_id uuid := '00000000-0000-4000-8000-000000000033';
  culture_id uuid := '00000000-0000-4000-8000-000000000034';
  batch_id uuid := '00000000-0000-4000-8000-000000000035';
  category_id uuid;
  product_id uuid;
  lot_id uuid;
  check_id uuid;
  v_passport_id uuid;
  private_lot_id uuid;
  private_passport_id uuid;
  version_no integer;
  v_snapshot jsonb;
begin
  insert into auth.users(id) values(actor_id),(reviewer_id) on conflict do nothing;
  insert into public.organizations(id) values(organization_id),(other_organization_id);
  insert into public.organization_members(organization_id,user_id) values(organization_id,actor_id);
  insert into public.organisms(id,scientific_name) values(organism_id,'Pleurotus ostreatus');
  insert into public.strains(organization_id,id,organism_id,strain_code,designation)
    values(organization_id,strain_id,organism_id,'P80','P80');
  insert into public.materials(organization_id,id,material_code,generation,strain_id)
    values(organization_id,material_id,'MAT-P80-G2',2,strain_id);
  insert into public.cultures(organization_id,id,code,culture_type,material_id)
    values(organization_id,culture_id,'CUL-P80-G2','grain',material_id);
  insert into public.batches(organization_id,id,batch_code,batch_type,status,started_at,completed_at,culture_id,material_id)
    values(organization_id,batch_id,'BATCH-P80-002','culture','released',now()-interval '3 days',now()-interval '1 day',culture_id,material_id);

  insert into public.product_categories(code,name_fr) values('BIO-LINK','Biologie liée') returning id into category_id;
  product_id := public.create_product_with_public_info_with_audit(
    category_id,'BA-BIO-LINK','Produit biologique lié',null,null,null,
    'Description interne','Description publique','Utilisation publique',actor_id
  );
  lot_id := public.create_lot_with_audit(
    product_id,'LOT-BIO-LINK',current_date,current_date+365,1,'unité',null,
    organization_id,batch_id,true,actor_id
  );
  perform public.transition_lot_with_audit(lot_id,'in_production',null,actor_id);
  perform public.transition_lot_with_audit(lot_id,'awaiting_checks',null,actor_id);
  check_id := public.record_quality_check_with_audit(lot_id,'Identité','pass',null,actor_id);
  perform public.review_quality_check_with_audit(check_id,reviewer_id);
  perform public.release_lot_with_audit(lot_id,reviewer_id);
  v_passport_id := public.create_passport_draft_with_audit(lot_id,repeat('b',64),actor_id);
  version_no := public.publish_passport_with_audit(v_passport_id,actor_id);
  select pv.snapshot into v_snapshot
    from public.passport_versions pv
   where pv.passport_id=v_passport_id and pv.version=version_no;

  if v_snapshot #>> '{traceability,organism}' <> 'Pleurotus ostreatus' then
    raise exception 'Public traceability organism missing';
  end if;
  if v_snapshot #>> '{traceability,strain}' <> 'P80' then
    raise exception 'Public traceability strain missing';
  end if;
  if v_snapshot #>> '{traceability,generation}' <> '2' then
    raise exception 'Public traceability generation missing';
  end if;
  if v_snapshot #>> '{traceability,source_batch_type}' <> 'culture' then
    raise exception 'Public source batch type missing or mislabeled';
  end if;
  if v_snapshot #>> '{traceability,batch_id}' is not null
     or v_snapshot #>> '{traceability,organization_id}' is not null
     or v_snapshot #>> '{traceability,material_id}' is not null then
    raise exception 'Internal source identifiers leaked into the public snapshot';
  end if;

  -- A linked source batch must remain private unless public disclosure is explicitly enabled.
  private_lot_id := public.create_lot_with_audit(
    product_id,'LOT-BIO-PRIVATE',current_date,current_date+365,1,'unité',null,
    organization_id,batch_id,false,actor_id
  );
  perform public.transition_lot_with_audit(private_lot_id,'in_production',null,actor_id);
  perform public.transition_lot_with_audit(private_lot_id,'awaiting_checks',null,actor_id);
  check_id := public.record_quality_check_with_audit(private_lot_id,'Identité','pass',null,actor_id);
  perform public.review_quality_check_with_audit(check_id,reviewer_id);
  perform public.release_lot_with_audit(private_lot_id,reviewer_id);
  private_passport_id := public.create_passport_draft_with_audit(private_lot_id,repeat('c',64),actor_id);
  version_no := public.publish_passport_with_audit(private_passport_id,actor_id);
  select pv.snapshot into v_snapshot
    from public.passport_versions pv
   where pv.passport_id=private_passport_id and pv.version=version_no;
  if v_snapshot->'traceability' <> 'null'::jsonb then
    raise exception 'Linked CultureOps traceability was published without explicit consent';
  end if;

  begin
    perform public.create_lot_with_audit(
      product_id,'LOT-CROSS-TENANT',current_date,null,1,'unité',null,
      other_organization_id,batch_id,false,actor_id
    );
    raise exception 'Cross-tenant source batch unexpectedly accepted';
  exception when others then
    if sqlerrm = 'Cross-tenant source batch unexpectedly accepted' then raise; end if;
  end;
end $$;


-- A discontinued product cannot receive new production lots, even through the RPC.
do $$
declare
  actor_id uuid := '00000000-0000-4000-8000-000000000041';
  category_id uuid;
  product_id uuid;
begin
  insert into auth.users(id) values(actor_id) on conflict do nothing;
  insert into public.product_categories(code,name_fr)
    values('INACTIVE-TEST','Catégorie inactive') returning id into category_id;
  product_id := public.create_product_with_public_info_with_audit(
    category_id,'BA-INACTIVE-TEST','Produit arrêté',null,null,null,
    null,null,null,actor_id
  );
  update public.products set lifecycle_status='discontinued' where id=product_id;
  begin
    perform public.create_lot_with_audit(
      product_id,'LOT-INACTIVE-LEGACY',current_date,null,null,null,null,actor_id
    );
    raise exception 'Inactive product unexpectedly accepted by legacy RPC';
  exception when check_violation then
    if sqlerrm <> 'product_not_active_or_not_found' then raise; end if;
  end;
  begin
    perform public.create_lot_with_audit(
      product_id,'LOT-INACTIVE-TEST',current_date,null,null,null,null,
      null,null,false,actor_id
    );
    raise exception 'Inactive product unexpectedly accepted for lot creation';
  exception when check_violation then
    if sqlerrm <> 'product_not_active_or_not_found' then raise; end if;
  end;
end $$;



-- Current quality results gate release; a later reviewed pass supersedes an earlier failure.
-- The table trigger and RPC must apply the same latest-per-type rule.
-- Leaving released status revokes the public QR passport in the same transaction.
do $quality_test$
declare
  maker_id uuid := '00000000-0000-4000-8000-000000000051';
  reviewer_id uuid := '00000000-0000-4000-8000-000000000052';
  category_id uuid;
  product_id uuid;
  lot_id uuid;
  transfer_lot_id uuid;
  transfer_check_id uuid;
  check_id uuid;
  passport_id uuid;
  passport_status text;
begin
  insert into auth.users(id) values(maker_id),(reviewer_id) on conflict do nothing;
  insert into public.product_categories(code,name_fr)
    values('QUALITY-GATE','Contrôle qualité') returning id into category_id;
  product_id := public.create_product_with_public_info_with_audit(
    category_id,'BA-QUALITY-GATE','Produit contrôle qualité',null,null,null,
    null,'Produit public','Usage public',maker_id
  );
  lot_id := public.create_lot_with_audit(
    product_id,'LOT-QUALITY-GATE',current_date,current_date+365,1,'unité',null,
    null,null,false,maker_id
  );
  perform public.transition_lot_with_audit(lot_id,'in_production',null,maker_id);
  perform public.transition_lot_with_audit(lot_id,'awaiting_checks',null,maker_id);

  -- Neither the release RPC nor a direct table update may bypass an empty QC record.
  begin
    perform public.release_lot_with_audit(lot_id,reviewer_id);
    raise exception 'Lot released without any quality check';
  exception when check_violation then
    if sqlerrm <> 'quality_checks_not_fully_passed_and_reviewed' then raise; end if;
  end;
  begin
    update public.lots set status='released' where id=lot_id;
    raise exception 'Direct table update bypassed the quality release guard';
  exception when check_violation then
    if sqlerrm <> 'quality_checks_not_fully_passed_and_reviewed' then raise; end if;
  end;

  check_id := public.record_quality_check_with_audit(lot_id,'Identité','fail','Premier contrôle',maker_id);
  perform public.review_quality_check_with_audit(check_id,reviewer_id);
  begin
    perform public.release_lot_with_audit(lot_id,reviewer_id);
    raise exception 'Lot released despite a failed current quality check';
  exception when check_violation then
    if sqlerrm <> 'quality_checks_not_fully_passed_and_reviewed' then raise; end if;
  end;

  check_id := public.record_quality_check_with_audit(lot_id,'Identité','pass','Contre-contrôle conforme',maker_id);
  perform public.review_quality_check_with_audit(check_id,reviewer_id);
  perform public.release_lot_with_audit(lot_id,reviewer_id);

  -- A quality record cannot be moved away from a released lot to evade its immutability guard.
  transfer_lot_id := public.create_lot_with_audit(
    product_id,'LOT-QUALITY-TRANSFER',current_date,current_date+365,1,'unité',null,
    null,null,false,maker_id
  );
  perform public.transition_lot_with_audit(transfer_lot_id,'in_production',null,maker_id);
  perform public.transition_lot_with_audit(transfer_lot_id,'awaiting_checks',null,maker_id);
  begin
    update public.quality_checks set lot_id=transfer_lot_id where id=check_id;
    raise exception 'Quality check was moved away from its released source lot';
  exception when check_violation then
    if sqlerrm <> 'quality_check_change_after_release' then raise; end if;
  end;

  transfer_check_id := public.record_quality_check_with_audit(
    transfer_lot_id,'Inspection transfert','pass','Contrôle fixture',maker_id
  );
  begin
    update public.quality_checks set lot_id=(select id from public.lots where lot_code='LOT-QUALITY-GATE') where id=transfer_check_id;
    raise exception 'Quality check was moved into a released target lot';
  exception when check_violation then
    if sqlerrm <> 'quality_check_change_after_release' then raise; end if;
  end;
  if not exists(select 1 from public.quality_checks qc where qc.id=transfer_check_id and qc.lot_id=transfer_lot_id) then
    raise exception 'Rejected quality-check transfer changed the source record';
  end if;

  passport_id := public.create_passport_draft_with_audit(lot_id,repeat('d',64),maker_id);
  perform public.publish_passport_with_audit(passport_id,reviewer_id);

  perform public.transition_lot_with_audit(
    lot_id,'under_surveillance','Surveillance après signalement',reviewer_id
  );
  select status into passport_status from public.passports where id=passport_id;
  if passport_status <> 'revoked' then
    raise exception 'Published QR passport was not revoked when lot left released status';
  end if;
end $quality_test$;
rollback;
