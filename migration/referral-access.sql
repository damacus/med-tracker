ALTER TABLE public.referrals ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.referrals FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.referrals FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT ON public.referrals TO med_tracker_app;
GRANT UPDATE (status) ON public.referrals TO med_tracker_app;

CREATE POLICY referral_self ON public.referrals TO med_tracker_app
USING (person_id = (
    SELECT person_id FROM public.accounts
    WHERE id = med_tracker.current_account_id() AND status = 2 AND active
));

ALTER TABLE public.referral_evidence ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.referral_evidence FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.referral_evidence FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT ON public.referral_evidence TO med_tracker_app;

CREATE POLICY referral_evidence_self_read ON public.referral_evidence
FOR SELECT TO med_tracker_app
USING (EXISTS (SELECT 1 FROM public.referrals WHERE id = referral_id));

CREATE POLICY referral_evidence_self_append ON public.referral_evidence
FOR INSERT TO med_tracker_app
WITH CHECK (
    recorded_by_account_id = med_tracker.current_account_id()
    AND EXISTS (SELECT 1 FROM public.referrals WHERE id = referral_id)
);
