ALTER TABLE public.health_event_entries
  NO FORCE ROW LEVEL SECURITY;

CREATE OR REPLACE VIEW public.personal_episode_entries WITH (security_barrier=true) AS
  SELECT id, person_id, health_event_id, occurred_on, occurred_time, time_zone,
    COALESCE(NULLIF(body, ''), title, '') AS body, recorded_by_membership_id
  FROM public.health_event_entries
  WHERE entry_kind = 0 AND person_id = (SELECT public.current_care_history_subject())
  UNION ALL
  SELECT id, person_id, health_event_id, occurred_on, occurred_time, time_zone,
    body, recorded_by_membership_id
  FROM public.retained_health_event_entries
  WHERE person_id = (SELECT public.current_care_history_subject());

CREATE OR REPLACE FUNCTION public.retain_deleted_episode_entry() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
BEGIN
  IF OLD.household_id IS DISTINCT FROM med_tracker.current_household_id() OR NOT EXISTS (
    SELECT 1 FROM public.households
    WHERE id = OLD.household_id AND status = 'archived' AND lifecycle_state = 'purging'
      AND offboarded_at IS NOT NULL
  ) THEN
    IF pg_catalog.pg_trigger_depth() > 1 THEN
      RAISE EXCEPTION USING ERRCODE = '23503',
        MESSAGE = 'Episodes with journal entries can only be removed during household purge';
    END IF;
    RETURN OLD;
  END IF;
  IF OLD.entry_kind <> 0 THEN
    RETURN OLD;
  END IF;
  INSERT INTO public.retained_health_event_entries
    (id, portable_id, household_id, person_id, health_event_id, occurred_on,
     occurred_time, time_zone, body, recorded_by_membership_id, created_at)
  VALUES
    (OLD.id, OLD.portable_id, OLD.household_id, OLD.person_id, OLD.health_event_id, OLD.occurred_on,
     OLD.occurred_time, OLD.time_zone, COALESCE(NULLIF(OLD.body, ''), OLD.title, ''), OLD.recorded_by_membership_id,
     OLD.created_at);
  RETURN OLD;
END
$body$;
