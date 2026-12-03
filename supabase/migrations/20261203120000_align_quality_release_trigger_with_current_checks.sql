-- Keep the table-level release guard consistent with the workflow RPC:
-- only the latest result per check type is authoritative. A later independently
-- reviewed passing counter-check supersedes an earlier failed result.
CREATE OR REPLACE FUNCTION public.enforce_lot_quality_release()
RETURNS trigger
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_has_current_checks boolean;
  v_has_blocking_checks boolean;
BEGIN
  IF NEW.status='released' AND OLD.status IS DISTINCT FROM 'released' THEN
    SELECT EXISTS (
      SELECT 1
      FROM (
        SELECT DISTINCT ON (check_type)
          result, checked_by, reviewed_by, reviewed_at
        FROM public.quality_checks
        WHERE lot_id=NEW.id
        ORDER BY check_type, checked_at DESC, id DESC
      ) latest
    ) INTO v_has_current_checks;

    SELECT EXISTS (
      SELECT 1
      FROM (
        SELECT DISTINCT ON (check_type)
          result, checked_by, reviewed_by, reviewed_at
        FROM public.quality_checks
        WHERE lot_id=NEW.id
        ORDER BY check_type, checked_at DESC, id DESC
      ) latest
      WHERE latest.result <> 'pass'
         OR latest.reviewed_by IS NULL
         OR latest.reviewed_at IS NULL
         OR latest.reviewed_by = latest.checked_by
    ) INTO v_has_blocking_checks;

    IF NOT v_has_current_checks OR v_has_blocking_checks THEN
      RAISE EXCEPTION 'quality_checks_not_fully_passed_and_reviewed'
        USING errcode='23514';
    END IF;
  END IF;
  RETURN NEW;
END;
$function$;
