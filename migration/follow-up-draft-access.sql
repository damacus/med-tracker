ALTER TABLE public.follow_up_drafts ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.follow_up_drafts FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.follow_up_drafts FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT ON public.follow_up_drafts TO med_tracker_app;
GRANT UPDATE (revision, content, reviewed, editing, last_request_id, saved_at) ON public.follow_up_drafts TO med_tracker_app;

CREATE POLICY follow_up_draft_self ON public.follow_up_drafts TO med_tracker_app
USING (
    owner_account_id = med_tracker.current_account_id()
    AND med_tracker.sharing_household_actor(med_tracker.current_household_id(), false)
    AND person_id = (
        SELECT person_id FROM public.accounts WHERE id = med_tracker.current_account_id()
    )
);
