-- Prevent a quality-check UPDATE from moving a record off a released lot.
-- Both the old and new lot are checked; checking only NEW.lot_id permits a move
-- from a released lot to an editable lot and weakens the released lot's audit trail.
CREATE OR REPLACE FUNCTION public.prevent_quality_check_change_after_release()
RETURNS trigger
LANGUAGE plpgsql
SET search_path TO ''
AS $function$
DECLARE
  v_old_status text;
  v_new_status text;
BEGIN
  IF TG_OP <> 'INSERT' THEN
    SELECT status INTO v_old_status
    FROM public.lots
    WHERE id = OLD.lot_id
    FOR SHARE;

    IF v_old_status = 'released' THEN
      RAISE EXCEPTION 'quality_check_change_after_release'
        USING errcode='23514';
    END IF;
  END IF;

  IF TG_OP <> 'DELETE' THEN
    SELECT status INTO v_new_status
    FROM public.lots
    WHERE id = NEW.lot_id
    FOR SHARE;

    IF v_new_status = 'released' THEN
      RAISE EXCEPTION 'quality_check_change_after_release'
        USING errcode='23514';
    END IF;
  END IF;

  IF TG_OP = 'DELETE' THEN
    RETURN OLD;
  END IF;
  RETURN NEW;
END;
$function$;
