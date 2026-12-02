-- Enforce four-eyes approval for public product alerts.
-- The person who prepares an alert cannot approve that same alert.
CREATE OR REPLACE FUNCTION public.approve_alert_with_audit(
  p_alert_id uuid,
  p_actor_id uuid
)
RETURNS uuid
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_id uuid;
BEGIN
  IF p_actor_id IS NULL OR p_alert_id IS NULL THEN
    RAISE EXCEPTION 'alert_approval_input_invalid' USING errcode='22023';
  END IF;

  UPDATE public.alerts
  SET status='approved',
      approved_by=p_actor_id,
      approved_at=now()
  WHERE id=p_alert_id
    AND status='draft'
    AND prepared_by IS DISTINCT FROM p_actor_id
  RETURNING id INTO v_id;

  IF v_id IS NULL THEN
    IF EXISTS (
      SELECT 1
      FROM public.alerts
      WHERE id=p_alert_id
        AND status='draft'
        AND prepared_by=p_actor_id
    ) THEN
      RAISE EXCEPTION 'independent_alert_approval_required' USING errcode='42501';
    END IF;
    RAISE EXCEPTION 'alert_not_found_or_not_draft' USING errcode='P0002';
  END IF;

  INSERT INTO public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  VALUES(
    p_actor_id,
    'alert.approved',
    'alert',
    v_id::text,
    'success',
    jsonb_build_object('source','admin_ui','independent_approval',true)
  );

  RETURN v_id;
END;
$function$;

REVOKE ALL ON FUNCTION public.approve_alert_with_audit(uuid,uuid) FROM PUBLIC, anon, authenticated;
GRANT EXECUTE ON FUNCTION public.approve_alert_with_audit(uuid,uuid) TO service_role;
