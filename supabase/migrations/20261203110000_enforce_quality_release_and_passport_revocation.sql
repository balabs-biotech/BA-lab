-- Enforce reviewed quality evidence before release and invalidate public passports
-- whenever a released lot enters surveillance.
-- The latest result for each check type is authoritative: a later passing check
-- can supersede an earlier failed/inconclusive check, but every current type must
-- be independently reviewed and pass.

CREATE OR REPLACE FUNCTION public.record_quality_check_with_audit(
  p_lot_id uuid,
  p_check_type text,
  p_result text,
  p_internal_notes text,
  p_actor_id uuid
)
RETURNS uuid
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_check_id uuid;
  v_lot_status text;
  v_checked_at timestamptz;
BEGIN
  IF p_actor_id IS NULL OR p_lot_id IS NULL
     OR p_check_type IS NULL OR length(pg_catalog.btrim(p_check_type)) NOT BETWEEN 2 AND 80
     OR p_result NOT IN ('pending','pass','fail','inconclusive')
     OR (p_internal_notes IS NOT NULL AND length(p_internal_notes)>5000)
  THEN
    RAISE EXCEPTION 'invalid_quality_check_input' USING errcode='22023';
  END IF;

  SELECT status INTO v_lot_status
  FROM public.lots
  WHERE id=p_lot_id
  FOR UPDATE;

  IF NOT FOUND OR v_lot_status NOT IN ('awaiting_checks','under_surveillance') THEN
    RAISE EXCEPTION 'lot_not_ready_for_quality_check' USING errcode='23514';
  END IF;

  -- now() is transaction-stable: multiple checks in one transaction can share a timestamp.
  -- Advance checked_at monotonically while holding the lot lock so latest-per-type is deterministic.
  SELECT greatest(
    pg_catalog.clock_timestamp(),
    coalesce(pg_catalog.max(checked_at) + interval '1 microsecond', '-infinity'::timestamptz)
  ) INTO v_checked_at
  FROM public.quality_checks
  WHERE lot_id=p_lot_id;

  INSERT INTO public.quality_checks(lot_id,check_type,result,checked_at,checked_by,internal_notes)
  VALUES(p_lot_id,pg_catalog.btrim(p_check_type),p_result,v_checked_at,p_actor_id,
    nullif(pg_catalog.btrim(p_internal_notes),''))
  RETURNING id INTO v_check_id;

  INSERT INTO public.lot_events(lot_id,event_type,actor_id,details)
  VALUES(p_lot_id,'sampling',p_actor_id,pg_catalog.jsonb_build_object(
    'check_id',v_check_id,'check_type',pg_catalog.btrim(p_check_type),'result',p_result
  ));

  INSERT INTO public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  VALUES(p_actor_id,'quality.check_recorded','lot',p_lot_id::text,'success',
    pg_catalog.jsonb_build_object('source','admin_ui','result',p_result));

  RETURN v_check_id;
END;
$function$;

CREATE OR REPLACE FUNCTION public.release_lot_with_audit(p_lot_id uuid,p_actor_id uuid)
RETURNS uuid
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_lot public.lots%rowtype;
  v_has_current_checks boolean;
  v_has_blocking_checks boolean;
BEGIN
  IF p_actor_id IS NULL OR p_lot_id IS NULL THEN
    RAISE EXCEPTION 'lot_release_input_invalid' USING errcode='22023';
  END IF;

  SELECT * INTO v_lot FROM public.lots WHERE id=p_lot_id FOR UPDATE;
  IF NOT FOUND OR v_lot.status<>'awaiting_checks' THEN
    RAISE EXCEPTION 'lot_not_found_or_not_awaiting_checks' USING errcode='P0002';
  END IF;

  SELECT EXISTS (
    SELECT 1
    FROM (
      SELECT DISTINCT ON (check_type) result,reviewed_by,reviewed_at
      FROM public.quality_checks
      WHERE lot_id=p_lot_id
      ORDER BY check_type,checked_at DESC,id DESC
    ) latest
  ) INTO v_has_current_checks;

  SELECT EXISTS (
    SELECT 1
    FROM (
      SELECT DISTINCT ON (check_type) result,reviewed_by,reviewed_at
      FROM public.quality_checks
      WHERE lot_id=p_lot_id
      ORDER BY check_type,checked_at DESC,id DESC
    ) latest
    WHERE latest.result<>'pass'
       OR latest.reviewed_by IS NULL
       OR latest.reviewed_at IS NULL
  ) INTO v_has_blocking_checks;

  IF NOT v_has_current_checks OR v_has_blocking_checks THEN
    RAISE EXCEPTION 'quality_checks_not_fully_passed_and_reviewed' USING errcode='23514';
  END IF;

  IF v_lot.source_batch_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM public.batches b
    WHERE b.organization_id=v_lot.source_organization_id
      AND b.id=v_lot.source_batch_id AND b.status='released'
  ) THEN
    RAISE EXCEPTION 'source_batch_not_released' USING errcode='23514';
  END IF;

  UPDATE public.lots SET status='released',updated_at=pg_catalog.now()
  WHERE id=p_lot_id;

  INSERT INTO public.lot_events(lot_id,event_type,actor_id,details)
  VALUES(p_lot_id,'status_changed',p_actor_id,
    pg_catalog.jsonb_build_object('from','awaiting_checks','to','released','reason','quality_release'));

  INSERT INTO public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  VALUES(p_actor_id,'quality.released','lot',p_lot_id::text,'success',
    pg_catalog.jsonb_build_object('source','admin_ui','reviewed_quality_gate',true));

  RETURN p_lot_id;
END;
$function$;

CREATE OR REPLACE FUNCTION public.transition_lot_with_audit(
  p_lot_id uuid,
  p_new_status text,
  p_reason text,
  p_actor_id uuid
)
RETURNS uuid
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_lot public.lots%rowtype;
  v_reason text := nullif(pg_catalog.btrim(p_reason),'');
  v_revoked_passport_id uuid;
BEGIN
  IF p_actor_id IS NULL OR p_lot_id IS NULL THEN
    RAISE EXCEPTION 'lot_transition_input_invalid' USING errcode='22023';
  END IF;

  SELECT * INTO v_lot FROM public.lots WHERE id=p_lot_id FOR UPDATE;
  IF NOT FOUND THEN RAISE EXCEPTION 'lot_not_found' USING errcode='P0002'; END IF;

  IF NOT (
    (v_lot.status='draft' AND p_new_status='in_production')
    OR (v_lot.status='in_production' AND p_new_status='awaiting_checks')
    OR (v_lot.status='awaiting_checks' AND p_new_status='investigation')
    OR (v_lot.status='investigation' AND p_new_status='awaiting_checks')
    OR (v_lot.status='released' AND p_new_status='under_surveillance')
    OR (v_lot.status='under_surveillance' AND p_new_status='awaiting_checks')
  ) THEN
    RAISE EXCEPTION 'invalid_lot_status_transition' USING errcode='23514';
  END IF;

  IF p_new_status IN ('investigation','under_surveillance') AND v_reason IS NULL THEN
    RAISE EXCEPTION 'transition_reason_required' USING errcode='22023';
  END IF;

  UPDATE public.lots SET status=p_new_status,updated_at=pg_catalog.now()
  WHERE id=p_lot_id;

  -- A published QR must stop verifying as soon as the lot leaves released status.
  IF v_lot.status='released' AND p_new_status='under_surveillance' THEN
    UPDATE public.passports
    SET status='revoked',revoked_by=p_actor_id,revoked_at=pg_catalog.now()
    WHERE lot_id=p_lot_id AND status='published'
    RETURNING id INTO v_revoked_passport_id;
  END IF;

  INSERT INTO public.lot_events(lot_id,event_type,actor_id,details)
  VALUES(p_lot_id,'status_changed',p_actor_id,pg_catalog.jsonb_build_object(
    'from',v_lot.status,'to',p_new_status,'reason',v_reason,
    'passport_revoked',v_revoked_passport_id IS NOT NULL
  ));

  INSERT INTO public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  VALUES(p_actor_id,'lot.status_changed','lot',p_lot_id::text,'success',
    pg_catalog.jsonb_build_object(
      'from',v_lot.status,'to',p_new_status,
      'passport_revoked',v_revoked_passport_id IS NOT NULL
    ));

  IF v_revoked_passport_id IS NOT NULL THEN
    INSERT INTO public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
    VALUES(p_actor_id,'passport.revoked','passport',v_revoked_passport_id::text,'success',
      pg_catalog.jsonb_build_object('source','lot_entered_surveillance','lotId',p_lot_id::text));
  END IF;

  RETURN p_lot_id;
END;
$function$;

REVOKE ALL ON FUNCTION public.record_quality_check_with_audit(uuid,text,text,text,uuid) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.record_quality_check_with_audit(uuid,text,text,text,uuid) TO service_role;
REVOKE ALL ON FUNCTION public.release_lot_with_audit(uuid,uuid) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.release_lot_with_audit(uuid,uuid) TO service_role;
REVOKE ALL ON FUNCTION public.transition_lot_with_audit(uuid,text,text,uuid) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.transition_lot_with_audit(uuid,text,text,uuid) TO service_role;


-- Defense in depth: publication also verifies the current reviewed quality state.
CREATE OR REPLACE FUNCTION public.publish_passport_with_audit(p_passport_id uuid,p_actor_id uuid)
RETURNS integer
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_passport public.passports%rowtype;
  v_lot public.lots%rowtype;
  v_product public.products%rowtype;
  v_category public.product_categories%rowtype;
  v_version integer;
  v_snapshot jsonb;
  v_alerts jsonb;
  v_checks integer;
  v_traceability jsonb := null;
  v_has_current_checks boolean;
  v_has_blocking_checks boolean;
BEGIN
  IF p_actor_id IS NULL OR p_passport_id IS NULL THEN
    RAISE EXCEPTION 'passport_publish_input_invalid' USING errcode='22023';
  END IF;

  -- Lock the lot before the passport, matching transition_lot_with_audit lock order.
  SELECT * INTO v_passport FROM public.passports WHERE id=p_passport_id;
  IF NOT FOUND OR v_passport.status NOT IN ('draft','published') THEN
    RAISE EXCEPTION 'passport_not_publishable' USING errcode='P0002';
  END IF;

  SELECT * INTO v_lot FROM public.lots WHERE id=v_passport.lot_id FOR SHARE;
  IF NOT FOUND OR v_lot.status<>'released' THEN
    RAISE EXCEPTION 'lot_not_released' USING errcode='23514';
  END IF;

  SELECT * INTO v_passport FROM public.passports
  WHERE id=p_passport_id AND lot_id=v_lot.id FOR UPDATE;
  IF NOT FOUND OR v_passport.status NOT IN ('draft','published') THEN
    RAISE EXCEPTION 'passport_not_publishable' USING errcode='P0002';
  END IF;

  SELECT * INTO v_product FROM public.products WHERE id=v_lot.product_id;
  SELECT * INTO v_category FROM public.product_categories WHERE id=v_product.category_id;

  SELECT EXISTS (
    SELECT 1 FROM (
      SELECT DISTINCT ON (check_type) result,reviewed_by,reviewed_at
      FROM public.quality_checks WHERE lot_id=v_lot.id
      ORDER BY check_type,checked_at DESC,id DESC
    ) latest
  ) INTO v_has_current_checks;

  SELECT EXISTS (
    SELECT 1 FROM (
      SELECT DISTINCT ON (check_type) result,reviewed_by,reviewed_at
      FROM public.quality_checks WHERE lot_id=v_lot.id
      ORDER BY check_type,checked_at DESC,id DESC
    ) latest
    WHERE latest.result<>'pass'
       OR latest.reviewed_by IS NULL
       OR latest.reviewed_at IS NULL
  ) INTO v_has_blocking_checks;

  IF NOT v_has_current_checks OR v_has_blocking_checks THEN
    RAISE EXCEPTION 'quality_checks_not_fully_passed_and_reviewed' USING errcode='23514';
  END IF;

  SELECT count(*) INTO v_checks
  FROM (
    SELECT DISTINCT ON (check_type) result,reviewed_by,reviewed_at
    FROM public.quality_checks
    WHERE lot_id=v_lot.id
    ORDER BY check_type,checked_at DESC,id DESC
  ) latest
  WHERE latest.result='pass'
    AND latest.reviewed_by IS NOT NULL
    AND latest.reviewed_at IS NOT NULL;

  SELECT coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
    'title',a.public_title,'summary',a.public_summary,'scope',a.scope_type,'published_at',a.published_at
  ) ORDER BY a.published_at DESC),'[]'::jsonb)
  INTO v_alerts
  FROM public.alerts a
  WHERE a.status='published'
    AND ((a.scope_type='lot' AND a.lot_id=v_lot.id)
      OR (a.scope_type='product' AND a.product_id=v_product.id)
      OR (a.scope_type='family' AND a.category_id=v_product.category_id));

  IF v_lot.source_batch_id IS NOT NULL THEN
    IF NOT EXISTS (
      SELECT 1 FROM public.batches b
      WHERE b.organization_id=v_lot.source_organization_id
        AND b.id=v_lot.source_batch_id AND b.status='released'
    ) THEN
      RAISE EXCEPTION 'source_batch_not_released' USING errcode='23514';
    END IF;

    IF v_lot.publish_source_traceability THEN
      SELECT pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(
        'source_batch_type',b.batch_type,
        'culture_type',c.culture_type,
        'organism',o.scientific_name,
        'strain',coalesce(nullif(s.designation,''),s.strain_code),
        'generation',m.generation,
        'produced_on',coalesce(b.completed_at,b.started_at)
      )) INTO v_traceability
      FROM public.batches b
      LEFT JOIN public.cultures c
        ON c.organization_id=b.organization_id AND c.id=b.culture_id
      LEFT JOIN public.materials m
        ON m.organization_id=b.organization_id AND m.id=coalesce(b.material_id,c.material_id)
      LEFT JOIN public.strains s
        ON s.organization_id=m.organization_id AND s.id=m.strain_id
      LEFT JOIN public.organisms o ON o.id=s.organism_id
      WHERE b.organization_id=v_lot.source_organization_id
        AND b.id=v_lot.source_batch_id AND b.status='released';

      IF v_traceability IS NULL OR v_traceability='{}'::jsonb
         OR v_traceability->>'organism' IS NULL
         OR v_traceability->>'strain' IS NULL THEN
        RAISE EXCEPTION 'source_traceability_unavailable' USING errcode='23514';
      END IF;
    END IF;
  END IF;

  v_version:=v_passport.current_version+1;
  v_snapshot:=pg_catalog.jsonb_build_object(
    'schema_version','1.0',
    'passport_code',v_lot.lot_code,
    'product',pg_catalog.jsonb_build_object(
      'code',v_product.code,'name',v_product.name_fr,'category',v_category.name_fr,
      'description',v_product.public_description_fr,'usage',v_product.public_usage_fr
    ),
    'lot',pg_catalog.jsonb_build_object(
      'code',v_lot.lot_code,'manufactured_on',v_lot.manufactured_on,'expires_on',v_lot.expires_on
    ),
    'quality',pg_catalog.jsonb_build_object('status','released','reviewed_passing_checks',v_checks),
    'traceability',v_traceability,
    'status',v_lot.status,
    'published_at',pg_catalog.now(),
    'alerts',v_alerts,
    'documents','[]'::jsonb
  );

  INSERT INTO public.passport_versions(passport_id,version,snapshot,published_by)
  VALUES(v_passport.id,v_version,v_snapshot,p_actor_id);

  UPDATE public.passports
  SET status='published',current_version=v_version,published_by=p_actor_id,
      published_at=pg_catalog.now(),revoked_by=NULL,revoked_at=NULL
  WHERE id=v_passport.id;

  INSERT INTO public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  VALUES(p_actor_id,'passport.published','passport',v_passport.id::text,'success',
    pg_catalog.jsonb_build_object('version',v_version,'lotId',v_lot.id::text,
      'sourceBatchLinked',v_lot.source_batch_id IS NOT NULL,
      'publicTraceability',v_lot.publish_source_traceability));

  RETURN v_version;
END;
$function$;

REVOKE ALL ON FUNCTION public.publish_passport_with_audit(uuid,uuid) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.publish_passport_with_audit(uuid,uuid) TO service_role;


-- Keep the table trigger aligned with the RPC: evaluate only the latest
-- check per check type, not superseded historical results.
CREATE OR REPLACE FUNCTION public.enforce_lot_quality_release()
RETURNS trigger
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_has_checks boolean;
  v_has_blocking_checks boolean;
BEGIN
  IF NEW.status='released' AND OLD.status IS DISTINCT FROM 'released' THEN
    SELECT EXISTS (
      SELECT 1
      FROM (
        SELECT DISTINCT ON (check_type) result,reviewed_by,reviewed_at
        FROM public.quality_checks
        WHERE lot_id=NEW.id
        ORDER BY check_type,checked_at DESC,id DESC
      ) latest
    ) INTO v_has_checks;

    SELECT EXISTS (
      SELECT 1
      FROM (
        SELECT DISTINCT ON (check_type) result,reviewed_by,reviewed_at
        FROM public.quality_checks
        WHERE lot_id=NEW.id
        ORDER BY check_type,checked_at DESC,id DESC
      ) latest
      WHERE latest.result<>'pass'
         OR latest.reviewed_by IS NULL
         OR latest.reviewed_at IS NULL
    ) INTO v_has_blocking_checks;

    IF NOT v_has_checks OR v_has_blocking_checks THEN
      RAISE EXCEPTION 'quality_checks_not_fully_passed_and_reviewed' USING errcode='23514';
    END IF;
  END IF;
  RETURN NEW;
END;
$function$;
