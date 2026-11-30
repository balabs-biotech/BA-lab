-- Prevent legacy sibling cultures from receiving contradictory workspace classifications.
-- All cultures derived from one parent material must remain in the same biological domain.

create or replace function public.classify_legacy_biological_domain(
  p_organization_id uuid,
  p_target_type text,
  p_target_id uuid,
  p_domain text,
  p_reason text
)
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_user_id uuid := auth.uid();
  v_role text;
  v_metadata_domain text;
  v_material_id uuid;
  v_related_conflict boolean := false;
  v_existing_domain text;
  v_rows integer;
begin
  if v_user_id is null then
    raise exception 'authentication_required' using errcode = '42501';
  end if;
  if p_organization_id is null
     or p_target_type is null or p_target_type not in ('culture','material')
     or p_domain is null or p_domain not in ('mycology','laboratory')
     or p_target_id is null
     or p_reason is null
     or length(btrim(p_reason)) not between 8 and 500 then
    raise exception 'invalid_domain_classification' using errcode = '22023';
  end if;

  select om.role::text into v_role
    from public.organization_members om
   where om.organization_id = p_organization_id
     and om.user_id = v_user_id;
  if coalesce(v_role,'') not in ('owner','admin') then
    raise exception 'domain_classification_requires_admin' using errcode = '42501';
  end if;

  if p_target_type = 'culture' then
    select c.metadata ->> 'domain', c.material_id
      into v_metadata_domain, v_material_id
      from public.cultures c
     where c.organization_id = p_organization_id and c.id = p_target_id;
    if not found then raise exception 'culture_not_found_or_access_denied'; end if;

    -- Serialize classifications that share a parent material, including concurrent admin requests.
    if v_material_id is not null then
      perform 1 from public.materials m
       where m.organization_id = p_organization_id and m.id = v_material_id
       for update;
    end if;

    select exists (
      select 1
        from public.cultures c
        join public.materials m
          on m.organization_id = c.organization_id and m.id = c.material_id
       where c.organization_id = p_organization_id and c.id = p_target_id
         and private.get_biological_domain(p_organization_id,'material',m.id,m.metadata ->> 'domain')
             is not null
         and private.get_biological_domain(p_organization_id,'material',m.id,m.metadata ->> 'domain')
             is distinct from p_domain
    ) or exists (
      select 1
        from public.cultures sibling
       where sibling.organization_id = p_organization_id
         and sibling.material_id = v_material_id
         and sibling.id <> p_target_id
         and private.get_biological_domain(
               p_organization_id,'culture',sibling.id,sibling.metadata ->> 'domain'
             ) is not null
         and private.get_biological_domain(
               p_organization_id,'culture',sibling.id,sibling.metadata ->> 'domain'
             ) is distinct from p_domain
    ) into v_related_conflict;
  else
    select m.metadata ->> 'domain' into v_metadata_domain
      from public.materials m
     where m.organization_id = p_organization_id and m.id = p_target_id;
    if not found then raise exception 'material_not_found_or_access_denied'; end if;

    -- Use the same parent lock as culture classification to serialize both paths.
    perform 1 from public.materials m
     where m.organization_id = p_organization_id and m.id = p_target_id
     for update;

    select exists (
      select 1
        from public.cultures c
       where c.organization_id = p_organization_id and c.material_id = p_target_id
         and private.get_biological_domain(p_organization_id,'culture',c.id,c.metadata ->> 'domain')
             is not null
         and private.get_biological_domain(p_organization_id,'culture',c.id,c.metadata ->> 'domain')
             is distinct from p_domain
    ) into v_related_conflict;
  end if;

  if v_metadata_domain is not null and v_metadata_domain is distinct from p_domain then
    raise exception 'domain_classification_conflicts_with_record_metadata';
  end if;
  if v_related_conflict then
    raise exception 'domain_classification_conflicts_with_related_record';
  end if;

  insert into private.biological_domain_classifications
    (organization_id,target_type,target_id,domain,classified_by,reason)
  values (p_organization_id,p_target_type,p_target_id,p_domain,v_user_id,btrim(p_reason))
  on conflict (organization_id,target_type,target_id) do nothing;
  get diagnostics v_rows = row_count;

  select c.domain into v_existing_domain
    from private.biological_domain_classifications c
   where c.organization_id = p_organization_id
     and c.target_type = p_target_type
     and c.target_id = p_target_id;
  if v_existing_domain is distinct from p_domain then
    raise exception 'biological_domain_classification_already_set';
  end if;

  if v_rows = 1 then
    insert into private.biological_domain_classification_audit
      (organization_id,target_type,target_id,domain,classified_by,reason)
    values (p_organization_id,p_target_type,p_target_id,p_domain,v_user_id,btrim(p_reason));
  end if;

  return jsonb_build_object(
    'status', case when v_rows = 1 then 'classified' else 'already_classified' end,
    'target_type', p_target_type,
    'target_id', p_target_id,
    'domain', p_domain
  );
end;
$$;


revoke all on function public.classify_legacy_biological_domain(uuid,text,uuid,text,text) from public, anon;
grant execute on function public.classify_legacy_biological_domain(uuid,text,uuid,text,text) to authenticated;
