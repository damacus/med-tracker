ALTER TABLE public.retained_administrations ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.retained_administrations FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.retained_administrations FROM PUBLIC, med_tracker_app;

CREATE POLICY retained_administration_self ON public.retained_administrations
FOR SELECT TO med_tracker_owner USING (
  current_setting('med_tracker.personal_history_access', true) = 'true'
  AND person_id = (SELECT person_id FROM public.accounts
    WHERE id = med_tracker.current_account_id() AND status = 2 AND active)
);

CREATE POLICY retain_administration_on_delete ON public.retained_administrations
FOR INSERT TO med_tracker_owner WITH CHECK (
  origin_household_id = med_tracker.current_household_id()
);

CREATE FUNCTION public.retain_deleted_administration() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
BEGIN
  IF OLD.taken_at IS NULL THEN
    RETURN OLD;
  END IF;

  INSERT INTO public.retained_administrations
    (id, person_id, origin_household_id, taken_at, recorded_at, dose_amount,
     dose_unit, medicine, stock_medication_id, stock_location_id, recorded_by)
  SELECT OLD.id, COALESCE(schedule.person_id, assignment.person_id), OLD.household_id,
    OLD.taken_at, OLD.created_at, OLD.dose_amount, OLD.dose_unit, medication.name,
    OLD.taken_from_medication_id, OLD.taken_from_location_id,
    (SELECT whodunnit FROM public.versions
      WHERE item_type = 'MedicationTake' AND item_id = OLD.id AND event = 'create'
      ORDER BY id LIMIT 1)
  FROM (SELECT OLD.schedule_id, OLD.person_medication_id) AS source
  LEFT JOIN public.schedules schedule ON schedule.id = source.schedule_id
    AND schedule.household_id = OLD.household_id
  LEFT JOIN public.person_medications assignment ON assignment.id = source.person_medication_id
    AND assignment.household_id = OLD.household_id
  LEFT JOIN public.medications medication ON medication.id =
    COALESCE(OLD.taken_from_medication_id, schedule.medication_id, assignment.medication_id);

  RETURN OLD;
END
$body$;

ALTER FUNCTION public.retain_deleted_administration() OWNER TO med_tracker_owner;
REVOKE ALL ON FUNCTION public.retain_deleted_administration() FROM PUBLIC, med_tracker_app;
CREATE TRIGGER retain_deleted_administration BEFORE DELETE ON public.medication_takes
FOR EACH ROW WHEN (OLD.household_id = med_tracker.current_household_id())
EXECUTE FUNCTION public.retain_deleted_administration();

ALTER VIEW public.personal_taken_doses RENAME TO live_personal_taken_doses;
REVOKE ALL ON public.live_personal_taken_doses FROM PUBLIC, med_tracker_app;
