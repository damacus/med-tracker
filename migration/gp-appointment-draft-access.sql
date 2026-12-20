ALTER TABLE public.gp_appointment_drafts ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.gp_appointment_drafts FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.gp_appointment_drafts FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT ON public.gp_appointment_drafts TO med_tracker_app;
GRANT UPDATE (content, revision, saved_at) ON public.gp_appointment_drafts TO med_tracker_app;

CREATE POLICY gp_appointment_draft_owner ON public.gp_appointment_drafts TO med_tracker_app
USING (
    owner_account_id = med_tracker.current_account_id()
    AND med_tracker.sharing_household_actor(med_tracker.current_household_id(), false)
    AND med_tracker.sharing_clinical_authority(person_id)
);
