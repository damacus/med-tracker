ALTER TABLE public.follow_up_task_shares ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.follow_up_task_shares FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.follow_up_task_shares FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, DELETE ON public.follow_up_task_shares TO med_tracker_app;

CREATE FUNCTION public.follow_up_current_recipient(p_share public.follow_up_task_shares)
RETURNS boolean LANGUAGE sql VOLATILE SET search_path = pg_catalog AS $body$
  SELECT EXISTS (
    SELECT 1 FROM public.person_access_grants AS access_grant
    JOIN public.carer_relationships AS care
      ON care.id = access_grant.carer_relationship_id AND care.household_id = access_grant.household_id
    JOIN public.household_memberships AS recipient
      ON recipient.id = access_grant.household_membership_id AND recipient.household_id = access_grant.household_id
    JOIN public.household_memberships AS subject
      ON subject.person_id = care.patient_id AND subject.household_id = access_grant.household_id
    WHERE access_grant.id = p_share.grant_id AND access_grant.household_id = p_share.household_id
      AND access_grant.person_id = p_share.person_id AND access_grant.updated_at = p_share.grant_updated_at
      AND access_grant.revoked_at IS NULL AND access_grant.access_level IN ('view', 'record', 'manage')
      AND (access_grant.expires_at IS NULL OR access_grant.expires_at > timezone('UTC', clock_timestamp()))
      AND care.active AND care.updated_at = p_share.relationship_updated_at
      AND care.carer_id = recipient.person_id AND care.patient_id = p_share.person_id
      AND care.carer_id <> care.patient_id
      AND (
          care.guardian_declaration_id IS NULL
          OR EXISTS (
              SELECT 1 FROM public.guardian_declarations AS declaration
              WHERE declaration.id = care.guardian_declaration_id
                AND declaration.guardian_person_id = care.carer_id
                AND declaration.subject_person_id = care.patient_id
                AND declaration.withdrawn_at IS NULL AND declaration.superseded_at IS NULL
          )
      )
      AND recipient.id = p_share.recipient_id AND recipient.joined_at = p_share.recipient_joined_at
      AND recipient.status = 'active' AND recipient.revoked_at IS NULL
      AND subject.status = 'active' AND subject.revoked_at IS NULL
  )
$body$;
REVOKE ALL ON FUNCTION public.follow_up_current_recipient(public.follow_up_task_shares) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION public.follow_up_current_recipient(public.follow_up_task_shares) TO med_tracker_app;

CREATE POLICY follow_up_share_read ON public.follow_up_task_shares FOR SELECT TO med_tracker_app
USING (
    med_tracker.sharing_household_actor(med_tracker.current_household_id(), false)
    AND (
        (owner_account_id = med_tracker.current_account_id()
            AND person_id = (SELECT person_id FROM public.accounts WHERE id = med_tracker.current_account_id()))
        OR (household_id = med_tracker.current_household_id()
            AND recipient_id = med_tracker.current_membership_id()
            AND public.follow_up_current_recipient(follow_up_task_shares))
    )
);

CREATE POLICY follow_up_share_insert ON public.follow_up_task_shares FOR INSERT TO med_tracker_app
WITH CHECK (
    owner_account_id = med_tracker.current_account_id()
    AND household_id = med_tracker.current_household_id()
    AND person_id = (SELECT person_id FROM public.accounts WHERE id = med_tracker.current_account_id())
    AND med_tracker.sharing_household_actor(household_id, false)
    AND public.follow_up_current_recipient(follow_up_task_shares)
    AND EXISTS (
        SELECT 1 FROM public.follow_up_drafts AS plan
        CROSS JOIN LATERAL jsonb_array_elements(plan.reviewed) AS item(entry)
        WHERE plan.owner_account_id = follow_up_task_shares.owner_account_id
          AND plan.person_id = follow_up_task_shares.person_id
          AND item.entry ->> 'id' = follow_up_task_shares.task_id::text
          AND item.entry ->> 'kind' IN ('personal', 'practice')
          AND item.entry -> 'evidence' ->> 'wording' = follow_up_task_shares.wording
    )
);

CREATE POLICY follow_up_share_remove ON public.follow_up_task_shares FOR DELETE TO med_tracker_app
USING (
    owner_account_id = med_tracker.current_account_id()
    AND person_id = (SELECT person_id FROM public.accounts WHERE id = med_tracker.current_account_id())
    AND med_tracker.sharing_household_actor(med_tracker.current_household_id(), false)
);
