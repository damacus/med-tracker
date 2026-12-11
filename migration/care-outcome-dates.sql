CREATE FUNCTION public.retain_deleted_dose_outcome() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM public.households
    WHERE id = OLD.household_id AND status = 'archived' AND lifecycle_state = 'purging'
      AND offboarded_at IS NOT NULL
  ) THEN
    RETURN OLD;
  END IF;

  IF OLD.resolved_at IS NOT NULL THEN
    INSERT INTO public.retained_care_events
      (id, kind, person_id, origin_household_id, occurred_at, recorded_at,
       title, notes, detail, reason, recorded_by, recorder_membership_id,
       scheduled_at, window_starts_on, window_ends_on)
    SELECT OLD.id, 1, COALESCE(schedule.person_id, assignment.person_id), OLD.household_id,
      OLD.resolved_at, OLD.created_at, medication.name, OLD.note, OLD.outcome, OLD.reason,
      (SELECT whodunnit FROM public.versions
        WHERE item_type = 'MedicationDoseOccurrence' AND item_id = OLD.id
          AND event IN ('create', 'update') ORDER BY id DESC LIMIT 1),
      OLD.resolved_by_membership_id, OLD.scheduled_at, OLD.window_starts_on, OLD.window_ends_on
    FROM (SELECT OLD.schedule_id, OLD.person_medication_id) AS source
    LEFT JOIN public.schedules schedule ON schedule.id = source.schedule_id
      AND schedule.household_id = OLD.household_id
    LEFT JOIN public.person_medications assignment ON assignment.id = source.person_medication_id
      AND assignment.household_id = OLD.household_id
    LEFT JOIN public.medications medication ON medication.id =
      COALESCE(schedule.medication_id, assignment.medication_id);
  END IF;

  RETURN OLD;
END
$body$;

ALTER FUNCTION public.retain_deleted_dose_outcome() OWNER TO med_tracker_owner;
REVOKE ALL ON FUNCTION public.retain_deleted_dose_outcome() FROM PUBLIC, med_tracker_app;
DROP TRIGGER retain_deleted_care_event ON public.medication_dose_occurrences;
CREATE TRIGGER retain_deleted_care_event BEFORE DELETE ON public.medication_dose_occurrences
FOR EACH ROW WHEN (OLD.household_id = med_tracker.current_household_id())
EXECUTE FUNCTION public.retain_deleted_dose_outcome();

ALTER VIEW public.personal_care_records RENAME TO personal_care_record_events;
REVOKE ALL ON public.personal_care_record_events FROM PUBLIC, med_tracker_app;
