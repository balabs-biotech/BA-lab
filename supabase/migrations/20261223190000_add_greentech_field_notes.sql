-- GreenTech user-reported field notes.
-- Kept separate from sensor measurements and provider-sourced environmental observations.
CREATE TABLE public.greentech_field_notes (
  organization_id uuid NOT NULL REFERENCES public.organizations(id) ON DELETE CASCADE,
  id uuid NOT NULL DEFAULT gen_random_uuid(),
  location_id uuid NOT NULL,
  title text NOT NULL,
  description text NOT NULL,
  category text NOT NULL DEFAULT 'general',
  observed_at timestamptz,
  input_method text NOT NULL DEFAULT 'manual',
  recorded_by uuid DEFAULT auth.uid() REFERENCES auth.users(id) ON DELETE SET NULL,
  metadata jsonb NOT NULL DEFAULT '{}'::jsonb,
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (organization_id, id),
  UNIQUE (organization_id, id),
  CONSTRAINT greentech_field_notes_location_fk
    FOREIGN KEY (organization_id, location_id)
    REFERENCES public.locations (organization_id, id) ON DELETE CASCADE,
  CONSTRAINT greentech_field_notes_title_length
    CHECK (char_length(btrim(title)) BETWEEN 1 AND 120),
  CONSTRAINT greentech_field_notes_description_length
    CHECK (char_length(btrim(description)) BETWEEN 1 AND 4000),
  CONSTRAINT greentech_field_notes_category_check
    CHECK (category IN ('general', 'crop', 'soil', 'water', 'weather', 'equipment', 'other')),
  CONSTRAINT greentech_field_notes_input_method_check
    CHECK (input_method IN ('manual', 'external_llm')),
  CONSTRAINT greentech_field_notes_metadata_object
    CHECK (jsonb_typeof(metadata) = 'object')
);

CREATE INDEX greentech_field_notes_location_time_idx
  ON public.greentech_field_notes (organization_id, location_id, observed_at DESC, created_at DESC);

ALTER TABLE public.greentech_field_notes ENABLE ROW LEVEL SECURITY;

REVOKE ALL ON public.greentech_field_notes FROM anon, authenticated;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.greentech_field_notes TO authenticated;

CREATE POLICY greentech_field_notes_select
  ON public.greentech_field_notes FOR SELECT TO authenticated
  USING (private.is_org_member(organization_id));

CREATE POLICY greentech_field_notes_insert
  ON public.greentech_field_notes FOR INSERT TO authenticated
  WITH CHECK (
    private.is_org_member(organization_id)
    AND (recorded_by IS NULL OR recorded_by = auth.uid())
  );

CREATE POLICY greentech_field_notes_update
  ON public.greentech_field_notes FOR UPDATE TO authenticated
  USING (private.is_org_member(organization_id))
  WITH CHECK (
    private.is_org_member(organization_id)
    AND (recorded_by IS NULL OR recorded_by = auth.uid())
  );

CREATE POLICY greentech_field_notes_delete
  ON public.greentech_field_notes FOR DELETE TO authenticated
  USING (private.is_org_member(organization_id));
