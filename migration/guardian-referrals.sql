ALTER POLICY referral_self ON public.referrals
USING (person_id = (
    SELECT CASE WHEN current_setting('med_tracker.referral_subject_access', true) = 'true'
        THEN public.current_care_history_subject()
        ELSE (SELECT person_id FROM public.accounts
              WHERE id = med_tracker.current_account_id() AND status = 2 AND active)
    END
))
WITH CHECK (person_id = (
    SELECT CASE WHEN current_setting('med_tracker.referral_subject_access', true) = 'true'
        THEN public.current_care_history_subject()
        ELSE (SELECT person_id FROM public.accounts
              WHERE id = med_tracker.current_account_id() AND status = 2 AND active)
    END
));
