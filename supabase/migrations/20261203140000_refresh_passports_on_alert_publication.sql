-- Refresh immutable passport versions when a related public alert is published.
-- Keep the existing QR token active: the new snapshot becomes current atomically with alert publication.
create or replace function public.publish_alert_with_audit(
  p_alert_id uuid,
  p_actor_id uuid
)
returns uuid
language plpgsql
set search_path to ''
as $function$
declare
  v_alert public.alerts%rowtype;
  v_passport record;
  v_refreshed integer := 0;
begin
  if p_actor_id is null or p_alert_id is null then
    raise exception 'alert_publication_input_invalid' using errcode='22023';
  end if;

  select * into v_alert
  from public.alerts
  where id = p_alert_id
    and status = 'approved'
    and approved_by is not null
    and approved_at is not null
  for update;

  if not found then
    raise exception 'alert_not_approved_or_not_found' using errcode='P0002';
  end if;

  update public.alerts
  set status = 'published', published_at = pg_catalog.now()
  where id = v_alert.id
  returning * into v_alert;

  for v_passport in
    select distinct p.id
    from public.passports p
    join public.lots l on l.id = p.lot_id
    join public.products pr on pr.id = l.product_id
    where p.status = 'published'
      and (
        (v_alert.scope_type = 'lot' and v_alert.lot_id = l.id)
        or (v_alert.scope_type = 'product' and v_alert.product_id = pr.id)
        or (v_alert.scope_type = 'family' and v_alert.category_id = pr.category_id)
      )
    order by p.id
  loop
    perform public.publish_passport_with_audit(v_passport.id, p_actor_id);
    v_refreshed := v_refreshed + 1;
  end loop;

  insert into public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  values(
    p_actor_id,
    'alert.published',
    'alert',
    v_alert.id::text,
    'success',
    pg_catalog.jsonb_build_object(
      'source','admin_ui',
      'refreshed_passports',v_refreshed
    )
  );

  return v_alert.id;
end;
$function$;

revoke all on function public.publish_alert_with_audit(uuid,uuid) from public, anon, authenticated;
grant execute on function public.publish_alert_with_audit(uuid,uuid) to service_role;
