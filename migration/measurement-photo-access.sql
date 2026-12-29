ALTER TABLE public.measurement_photos ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.measurement_photos FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.measurement_photos FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, DELETE ON public.measurement_photos TO med_tracker_app;

CREATE POLICY measurement_photo_select ON public.measurement_photos FOR SELECT TO med_tracker_app
USING (EXISTS (
  SELECT 1 FROM public.measurements m
  WHERE m.id = measurement_photos.measurement_id
    AND m.kind = 'blood_pressure' AND m.deleted_at IS NULL
));

CREATE POLICY measurement_photo_insert ON public.measurement_photos FOR INSERT TO med_tracker_app
WITH CHECK (EXISTS (
  SELECT 1 FROM public.measurements m
  WHERE m.id = measurement_photos.measurement_id
    AND m.kind = 'blood_pressure' AND m.deleted_at IS NULL AND m.version = 1
    AND m.created_by_account_id = med_tracker.current_account_id()
    AND public.measurement_household_access(m.household_id, m.person_id)
));

CREATE POLICY measurement_photo_delete ON public.measurement_photos FOR DELETE TO med_tracker_app
USING (EXISTS (
  SELECT 1 FROM public.measurements m
  WHERE m.id = measurement_photos.measurement_id
    AND m.kind = 'blood_pressure' AND m.deleted_at IS NULL
    AND public.measurement_household_access(m.household_id, m.person_id)
));
