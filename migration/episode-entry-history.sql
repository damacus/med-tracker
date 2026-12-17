ALTER TABLE public.retained_health_event_entries ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.retained_health_event_entries FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.retained_health_event_entries FROM PUBLIC, med_tracker_app;

CREATE POLICY care_history_subject ON public.health_event_entries FOR SELECT TO med_tracker_owner
USING (person_id = (SELECT public.current_care_history_subject()));
CREATE POLICY care_history_subject ON public.retained_health_event_entries FOR SELECT TO med_tracker_owner
USING (person_id = (SELECT public.current_care_history_subject()));
CREATE POLICY retain_episode_entry ON public.retained_health_event_entries FOR INSERT TO med_tracker_owner
WITH CHECK (household_id = med_tracker.current_household_id());

CREATE FUNCTION public.retain_deleted_episode_entry() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
BEGIN
  IF OLD.household_id IS DISTINCT FROM med_tracker.current_household_id() OR NOT EXISTS (
    SELECT 1 FROM public.households
    WHERE id = OLD.household_id AND status = 'archived' AND lifecycle_state = 'purging'
      AND offboarded_at IS NOT NULL
  ) THEN
    RAISE EXCEPTION USING ERRCODE = '23503',
      MESSAGE = 'Health event entries can only be removed during their household purge';
  END IF;
  INSERT INTO public.retained_health_event_entries
    (id, portable_id, household_id, person_id, health_event_id, occurred_on,
     occurred_time, time_zone, body, recorded_by_membership_id, created_at)
  VALUES
    (OLD.id, OLD.portable_id, OLD.household_id, OLD.person_id, OLD.health_event_id, OLD.occurred_on,
     OLD.occurred_time, OLD.time_zone, OLD.body, OLD.recorded_by_membership_id, OLD.created_at);
  RETURN OLD;
END
$body$;

ALTER FUNCTION public.retain_deleted_episode_entry() OWNER TO med_tracker_owner;
REVOKE ALL ON FUNCTION public.retain_deleted_episode_entry() FROM PUBLIC, med_tracker_app;
CREATE TRIGGER retain_deleted_episode_entry BEFORE DELETE ON public.health_event_entries
FOR EACH ROW EXECUTE FUNCTION public.retain_deleted_episode_entry();
