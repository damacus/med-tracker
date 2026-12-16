ALTER TABLE public.health_event_entries ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.health_event_entries FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.health_event_entries FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT ON public.health_event_entries TO med_tracker_app;
GRANT USAGE ON SEQUENCE public.health_event_entries_id_seq TO med_tracker_app;

CREATE POLICY health_event_entries_household_select ON public.health_event_entries FOR SELECT TO med_tracker_app
USING (public.measurement_household_access(household_id, person_id));

CREATE POLICY health_event_entries_household_insert ON public.health_event_entries FOR INSERT TO med_tracker_app
WITH CHECK (
  public.measurement_household_access(household_id, person_id)
  AND (recorded_by_membership_id IS NULL OR recorded_by_membership_id = med_tracker.current_membership_id())
);
