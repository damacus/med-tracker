CREATE POLICY personal_care_timeline_measurements ON public.measurements
FOR SELECT TO med_tracker_owner
USING (deleted_at IS NULL AND person_id = (SELECT public.current_care_history_subject()));

CREATE FUNCTION public.capture_care_dose_zone() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog AS $body$
DECLARE
  capture boolean := TG_OP = 'INSERT';
BEGIN
  IF TG_OP = 'UPDATE' THEN
    NEW.care_time_zone := OLD.care_time_zone;
    IF TG_TABLE_NAME = 'medication_dose_occurrences' THEN
      capture := NEW.resolved_at IS DISTINCT FROM OLD.resolved_at;
      NEW.scheduled_time_zone := OLD.scheduled_time_zone;
    END IF;
  END IF;
  IF capture THEN
    SELECT timezone INTO NEW.care_time_zone FROM public.households WHERE id = NEW.household_id;
    IF TG_TABLE_NAME = 'medication_dose_occurrences' THEN
      SELECT COALESCE(
        (SELECT origin_time_zone FROM public.schedules
         WHERE id = NEW.schedule_id AND household_id = NEW.household_id),
        NEW.care_time_zone
      ) INTO NEW.scheduled_time_zone;
    END IF;
  END IF;
  RETURN NEW;
END
$body$;

CREATE TRIGGER capture_care_dose_zone
BEFORE INSERT OR UPDATE ON public.medication_takes
FOR EACH ROW EXECUTE FUNCTION public.capture_care_dose_zone();

CREATE TRIGGER capture_care_dose_zone
BEFORE INSERT OR UPDATE ON public.medication_dose_occurrences
FOR EACH ROW
EXECUTE FUNCTION public.capture_care_dose_zone();

CREATE FUNCTION public.retain_care_dose_zone() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog AS $body$
BEGIN
  IF TG_TABLE_NAME = 'retained_administrations' THEN
    SELECT care_time_zone INTO NEW.care_time_zone FROM public.medication_takes
    WHERE id = NEW.id AND household_id = NEW.origin_household_id;
  ELSIF NEW.kind = 1 THEN
    SELECT care_time_zone, scheduled_time_zone
    INTO NEW.care_time_zone, NEW.scheduled_time_zone FROM public.medication_dose_occurrences
    WHERE id = NEW.id AND household_id = NEW.origin_household_id;
  END IF;
  RETURN NEW;
END
$body$;

CREATE TRIGGER retain_care_dose_zone BEFORE INSERT ON public.retained_administrations
FOR EACH ROW EXECUTE FUNCTION public.retain_care_dose_zone();

CREATE TRIGGER retain_care_dose_zone BEFORE INSERT ON public.retained_care_events
FOR EACH ROW WHEN (NEW.kind = 1) EXECUTE FUNCTION public.retain_care_dose_zone();

REVOKE ALL ON FUNCTION public.capture_care_dose_zone() FROM PUBLIC, med_tracker_app;
REVOKE ALL ON FUNCTION public.retain_care_dose_zone() FROM PUBLIC, med_tracker_app;
