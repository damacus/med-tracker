ALTER TABLE public.follow_up_reminders ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.follow_up_reminders FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.follow_up_reminders FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, DELETE ON public.follow_up_reminders TO med_tracker_app;

CREATE POLICY follow_up_reminder_read ON public.follow_up_reminders FOR SELECT TO med_tracker_app
USING (
    owner_account_id = med_tracker.current_account_id()
    AND person_id = (SELECT person_id FROM public.accounts WHERE id = med_tracker.current_account_id())
    AND med_tracker.sharing_household_actor(med_tracker.current_household_id(), false)
);

CREATE POLICY follow_up_reminder_insert ON public.follow_up_reminders FOR INSERT TO med_tracker_app
WITH CHECK (
    owner_account_id = med_tracker.current_account_id()
    AND person_id = (SELECT person_id FROM public.accounts WHERE id = med_tracker.current_account_id())
    AND household_id = med_tracker.current_household_id()
    AND med_tracker.sharing_household_actor(household_id, false)
    AND EXISTS (
        SELECT 1 FROM public.follow_up_drafts AS plan
        CROSS JOIN LATERAL jsonb_array_elements(plan.reviewed) AS item(entry)
        WHERE plan.owner_account_id = follow_up_reminders.owner_account_id
          AND plan.person_id = follow_up_reminders.person_id
          AND item.entry ->> 'id' = follow_up_reminders.task_id::text
          AND item.entry ->> 'kind' = 'personal'
          AND NOT COALESCE((item.entry ->> 'completed')::boolean, false)
    )
);

CREATE POLICY follow_up_reminder_remove ON public.follow_up_reminders FOR DELETE TO med_tracker_app
USING (
    owner_account_id = med_tracker.current_account_id()
    AND person_id = (SELECT person_id FROM public.accounts WHERE id = med_tracker.current_account_id())
    AND med_tracker.sharing_household_actor(med_tracker.current_household_id(), false)
);

CREATE FUNCTION public.follow_up_notification_guard() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog AS $body$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF current_user = 'med_tracker_app' AND OLD.event_type = 'follow_up' THEN
            RAISE EXCEPTION 'Reminder history is immutable' USING ERRCODE = '42501';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.event_type = 'follow_up' OR NEW.event_type = 'follow_up' THEN
        IF current_user = 'med_tracker_app'
           AND (NEW.intended_at, NEW.expires_at) IS DISTINCT FROM (OLD.intended_at, OLD.expires_at) THEN
            RAISE EXCEPTION 'Reminder content deadline is immutable' USING ERRCODE = '42501';
        END IF;
        IF (NEW.id, NEW.household_id, NEW.person_id, NEW.event_key, NEW.event_type, NEW.created_at,
            NEW.metadata->'account_id', NEW.metadata->'sharing_approval_id', NEW.metadata->'subject_membership_id',
            NEW.metadata->'subject_permissions_version', NEW.metadata->'sources', NEW.metadata->'base_event_key')
          IS DISTINCT FROM
           (OLD.id, OLD.household_id, OLD.person_id, OLD.event_key, OLD.event_type, OLD.created_at,
            OLD.metadata->'account_id', OLD.metadata->'sharing_approval_id', OLD.metadata->'subject_membership_id',
            OLD.metadata->'subject_permissions_version', OLD.metadata->'sources', OLD.metadata->'base_event_key') THEN
            RAISE EXCEPTION 'Reminder care proof is immutable' USING ERRCODE = '42501';
        END IF;
    END IF;
    RETURN NEW;
END $body$;
REVOKE ALL ON FUNCTION public.follow_up_notification_guard() FROM PUBLIC, med_tracker_app;
CREATE TRIGGER follow_up_notification_guard BEFORE UPDATE OR DELETE ON public.notification_events
FOR EACH ROW EXECUTE FUNCTION public.follow_up_notification_guard();
