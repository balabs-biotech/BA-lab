-- Allow safe QR recovery for a draft whose one-time raw token was lost.
-- Published passports must still be revoked before their token can be rotated.
CREATE OR REPLACE FUNCTION public.rotate_passport_token_with_audit(
  p_passport_id uuid,
  p_qr_token_hash text,
  p_actor_id uuid
)
RETURNS uuid
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_id uuid;
  v_previous_status text;
BEGIN
  IF p_actor_id IS NULL
     OR p_passport_id IS NULL
     OR p_qr_token_hash IS NULL
     OR p_qr_token_hash !~ '^[a-f0-9]{64}$'
  THEN
    RAISE EXCEPTION 'invalid_passport_token' USING errcode='22023';
  END IF;

  SELECT status INTO v_previous_status
  FROM public.passports
  WHERE id=p_passport_id
  FOR UPDATE;

  IF NOT FOUND OR v_previous_status NOT IN ('draft','revoked') THEN
    RAISE EXCEPTION 'passport_not_rotatable_or_not_found' USING errcode='P0002';
  END IF;

  UPDATE public.passports
  SET qr_token_hash=p_qr_token_hash,
      status='draft',
      revoked_by=NULL,
      revoked_at=NULL
  WHERE id=p_passport_id
  RETURNING id INTO v_id;

  INSERT INTO public.audit_events(actor_id,action,target_type,target_id,outcome,metadata)
  VALUES(
    p_actor_id,
    'passport.token_rotated',
    'passport',
    v_id::text,
    'success',
    jsonb_build_object('source','admin_ui','previous_status',v_previous_status)
  );

  RETURN v_id;
END;
$function$;

REVOKE ALL ON FUNCTION public.rotate_passport_token_with_audit(uuid,text,uuid) FROM PUBLIC, anon, authenticated;
GRANT EXECUTE ON FUNCTION public.rotate_passport_token_with_audit(uuid,text,uuid) TO service_role;
