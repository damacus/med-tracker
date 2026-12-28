ALTER TABLE public.connected_service_connections ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.connected_service_connections FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.connected_service_connections FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, DELETE ON public.connected_service_connections TO med_tracker_app;
GRANT UPDATE (credentials, categories, start_date, generation)
ON public.connected_service_connections TO med_tracker_app;

CREATE POLICY connected_service_connection_self ON public.connected_service_connections
TO med_tracker_app
USING (person_id = (
    SELECT account.person_id FROM public.accounts AS account
    WHERE account.id = med_tracker.current_account_id() AND account.status = 2 AND account.active
));

ALTER TABLE public.connected_service_sync_states ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.connected_service_sync_states FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.connected_service_sync_states FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, DELETE ON public.connected_service_sync_states TO med_tracker_app;
GRANT UPDATE (cursor, modified_since, last_success, window_end, high_water, subscription)
ON public.connected_service_sync_states TO med_tracker_app;

CREATE POLICY connected_service_sync_state_self ON public.connected_service_sync_states
TO med_tracker_app
USING (EXISTS (
    SELECT 1 FROM public.connected_service_connections AS connection
    WHERE connection.id = connected_service_sync_states.connection_id
));

ALTER TABLE public.connected_service_observations ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.connected_service_observations FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.connected_service_observations FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, DELETE ON public.connected_service_observations TO med_tracker_app;
GRANT UPDATE (modified, observed_at, payload)
ON public.connected_service_observations TO med_tracker_app;

CREATE POLICY connected_service_observation_self ON public.connected_service_observations
TO med_tracker_app
USING (EXISTS (
    SELECT 1 FROM public.connected_service_connections AS connection
    WHERE connection.id = connected_service_observations.connection_id
));

ALTER TABLE public.connected_service_oauth_attempts ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.connected_service_oauth_attempts FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.connected_service_oauth_attempts FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, DELETE ON public.connected_service_oauth_attempts TO med_tracker_app;
GRANT UPDATE (account_id, state, expires_at)
ON public.connected_service_oauth_attempts TO med_tracker_app;

CREATE POLICY connected_service_oauth_attempt_self ON public.connected_service_oauth_attempts
TO med_tracker_app
USING (
    account_id = med_tracker.current_account_id()
    AND person_id = (
        SELECT account.person_id FROM public.accounts AS account
        WHERE account.id = med_tracker.current_account_id() AND account.status = 2 AND account.active
    )
);
