
CREATE FUNCTION public.current_care_history_subject() RETURNS bigint
LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path = pg_catalog AS $body$
DECLARE
  subject bigint := NULLIF(current_setting('med_tracker.care_history_subject_id', true), '')::bigint;
  previous_subject text;
  is_minor boolean;
BEGIN
  IF EXISTS (SELECT 1 FROM public.accounts
    WHERE id = med_tracker.current_account_id() AND person_id = subject AND active AND status = 2)
  THEN
    RETURN subject;
  END IF;

  IF subject IS NULL OR med_tracker.sharing_guardian(subject) IS NULL THEN
    RETURN NULL;
  END IF;

  previous_subject := current_setting('med_tracker.sharing_subject_id', true);
  PERFORM set_config('med_tracker.sharing_subject_id', subject::text, true);
  SELECT person_type = 1 INTO is_minor FROM public.people WHERE id = subject;
  PERFORM set_config('med_tracker.sharing_subject_id', COALESCE(previous_subject, ''), true);
  RETURN CASE WHEN is_minor THEN subject END;
END
$body$;

ALTER FUNCTION public.current_care_history_subject() OWNER TO med_tracker_owner;
REVOKE ALL ON FUNCTION public.current_care_history_subject() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION public.current_care_history_subject() TO med_tracker_app;

CREATE FUNCTION public.retain_deleted_care_event() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM public.households
    WHERE id = OLD.household_id AND status = 'archived' AND lifecycle_state = 'purging'
      AND offboarded_at IS NOT NULL
  ) THEN
    RETURN OLD;
  END IF;

  IF TG_TABLE_NAME = 'health_events' THEN
    INSERT INTO public.retained_care_events
      (id, kind, person_id, origin_household_id, occurred_at, recorded_at,
       title, notes, detail, recorded_by, ended_on)
    VALUES (OLD.id, 2, OLD.person_id, OLD.household_id, OLD.started_on, OLD.created_at,
      OLD.title, OLD.notes, OLD.action_taken,
      (SELECT whodunnit FROM public.versions
        WHERE item_type = 'HealthEvent' AND item_id = OLD.id AND event = 'create'
        ORDER BY id LIMIT 1), OLD.ended_on);
  ELSIF OLD.resolved_at IS NOT NULL THEN
    INSERT INTO public.retained_care_events
      (id, kind, person_id, origin_household_id, occurred_at, recorded_at,
       title, notes, detail, reason, recorded_by, recorder_membership_id)
    SELECT OLD.id, 1, COALESCE(schedule.person_id, assignment.person_id), OLD.household_id,
      OLD.resolved_at, OLD.created_at, medication.name, OLD.note, OLD.outcome, OLD.reason,
      (SELECT whodunnit FROM public.versions
        WHERE item_type = 'MedicationDoseOccurrence' AND item_id = OLD.id
          AND event IN ('create', 'update') ORDER BY id DESC LIMIT 1),
      OLD.resolved_by_membership_id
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

ALTER FUNCTION public.retain_deleted_care_event() OWNER TO med_tracker_owner;
REVOKE ALL ON FUNCTION public.retain_deleted_care_event() FROM PUBLIC, med_tracker_app;
CREATE TRIGGER retain_deleted_care_event BEFORE DELETE ON public.health_events
FOR EACH ROW WHEN (OLD.household_id = med_tracker.current_household_id())
EXECUTE FUNCTION public.retain_deleted_care_event();
CREATE TRIGGER retain_deleted_care_event BEFORE DELETE ON public.medication_dose_occurrences
FOR EACH ROW WHEN (OLD.household_id = med_tracker.current_household_id())
EXECUTE FUNCTION public.retain_deleted_care_event();


ALTER TABLE public.retained_care_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.retained_care_events FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.retained_care_events FROM PUBLIC, med_tracker_app;

CREATE POLICY care_history_subject ON public.retained_care_events FOR SELECT TO med_tracker_owner
USING (person_id = (SELECT public.current_care_history_subject()));

CREATE POLICY retain_care_event_on_delete ON public.retained_care_events FOR INSERT TO med_tracker_owner
WITH CHECK (origin_household_id = med_tracker.current_household_id());

CREATE POLICY care_history_subject ON public.health_events FOR SELECT TO med_tracker_owner
USING (person_id = (SELECT public.current_care_history_subject()));

CREATE POLICY care_history_subject ON public.schedules FOR SELECT TO med_tracker_owner
USING (person_id = (SELECT public.current_care_history_subject()));

CREATE POLICY care_history_subject ON public.person_medications FOR SELECT TO med_tracker_owner
USING (person_id = (SELECT public.current_care_history_subject()));

CREATE POLICY care_history_subject ON public.retained_administrations FOR SELECT TO med_tracker_owner
USING (person_id = (SELECT public.current_care_history_subject()));

CREATE POLICY care_history_subject ON public.medication_takes FOR SELECT TO med_tracker_owner
USING (
  schedule_id IN (SELECT id FROM public.schedules
    WHERE person_id = (SELECT public.current_care_history_subject()))
  OR person_medication_id IN (SELECT id FROM public.person_medications
    WHERE person_id = (SELECT public.current_care_history_subject()))
);

CREATE POLICY care_history_subject ON public.medication_dose_occurrences
FOR SELECT TO med_tracker_owner USING (
  schedule_id IN (SELECT id FROM public.schedules
    WHERE person_id = (SELECT public.current_care_history_subject()))
  OR person_medication_id IN (SELECT id FROM public.person_medications
    WHERE person_id = (SELECT public.current_care_history_subject()))
);

CREATE POLICY care_history_medicine ON public.medications FOR SELECT TO med_tracker_owner
USING (
  (SELECT public.current_care_history_subject()) IS NOT NULL
  AND (
    id IN (SELECT medication_id FROM public.schedules
      WHERE person_id = (SELECT public.current_care_history_subject()))
    OR id IN (SELECT medication_id FROM public.person_medications
      WHERE person_id = (SELECT public.current_care_history_subject()))
    OR id IN (SELECT taken_from_medication_id FROM public.medication_takes
      WHERE schedule_id IN (SELECT id FROM public.schedules
        WHERE person_id = (SELECT public.current_care_history_subject()))
      OR person_medication_id IN (SELECT id FROM public.person_medications
        WHERE person_id = (SELECT public.current_care_history_subject())))
  )
);
