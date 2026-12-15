CREATE FUNCTION public.measurement_household_access(origin bigint, subject bigint) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog AS $body$
  SELECT origin = med_tracker.current_household_id()
    AND EXISTS (
      SELECT 1 FROM public.households h
      JOIN public.household_memberships actor ON actor.household_id = h.id
      JOIN public.accounts a ON a.person_id = actor.person_id
      WHERE h.id = origin AND h.status = 'active' AND h.lifecycle_state = 'active'
        AND actor.id = med_tracker.current_membership_id()
        AND actor.status = 'active' AND actor.revoked_at IS NULL
        AND a.id = med_tracker.current_account_id() AND a.active AND a.status = 2
        AND NOT EXISTS (SELECT 1 FROM public.account_lockouts lockout
          WHERE lockout.account_id = a.id
            AND lockout.deadline > pg_catalog.timezone('UTC', pg_catalog.clock_timestamp()))
    )
    AND EXISTS (
      SELECT 1 FROM public.household_memberships membership
      WHERE membership.household_id = origin AND membership.person_id = subject
        AND membership.status = 'active' AND membership.revoked_at IS NULL
    )
$body$;
REVOKE ALL ON FUNCTION public.measurement_household_access(bigint, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION public.measurement_household_access(bigint, bigint) TO med_tracker_app;

ALTER TABLE public.measurements ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.measurements FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.measurements FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT ON public.measurements TO med_tracker_app;
GRANT UPDATE (observed_at, offset_seconds, time_zone, local_date, value, unit, kg, note,
  version, updated_at, deleted_at, updated_by_account_id, updated_by) ON public.measurements TO med_tracker_app;
GRANT USAGE ON SEQUENCE public.measurements_internal_id_seq TO med_tracker_app;

CREATE POLICY measurement_household_select ON public.measurements FOR SELECT TO med_tracker_app
USING (public.measurement_household_access(household_id, person_id));
CREATE POLICY measurement_personal_history ON public.measurements FOR SELECT TO med_tracker_app
USING (deleted_at IS NULL AND person_id = (SELECT public.current_care_history_subject()));
CREATE POLICY measurement_household_insert ON public.measurements FOR INSERT TO med_tracker_app
WITH CHECK (
  public.measurement_household_access(household_id, person_id)
  AND created_by_account_id = med_tracker.current_account_id()
  AND updated_by_account_id = created_by_account_id
  AND person_portable_id = (SELECT p.portable_id FROM public.people p WHERE p.id = measurements.person_id)
);
CREATE POLICY measurement_household_update ON public.measurements FOR UPDATE TO med_tracker_app
USING (deleted_at IS NULL AND public.measurement_household_access(household_id, person_id))
WITH CHECK (
  public.measurement_household_access(household_id, person_id)
  AND updated_by_account_id = med_tracker.current_account_id()
);

ALTER TABLE public.measurement_preferences ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.measurement_preferences FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.measurement_preferences FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, UPDATE ON public.measurement_preferences TO med_tracker_app;
CREATE POLICY measurement_preference_owner ON public.measurement_preferences TO med_tracker_app
USING (account_id = med_tracker.current_account_id())
WITH CHECK (account_id = med_tracker.current_account_id());
