DROP POLICY dose_slot_seed ON public.notification_preferences;
ALTER TABLE public.restored_schedule_slot_changes ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.restored_schedule_slot_changes FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.restored_schedule_slot_changes FROM PUBLIC,med_tracker_app;
GRANT SELECT,INSERT ON public.restored_schedule_slot_changes TO med_tracker_app;
CREATE POLICY restored_slot_read ON public.restored_schedule_slot_changes FOR SELECT TO med_tracker_app
USING (household_id=med_tracker.current_household_id() AND EXISTS
  (SELECT 1 FROM public.schedules s WHERE s.id=schedule_id AND s.household_id=restored_schedule_slot_changes.household_id));
CREATE POLICY restored_slot_write ON public.restored_schedule_slot_changes FOR INSERT TO med_tracker_app
WITH CHECK (household_id=med_tracker.current_household_id() AND EXISTS
  (SELECT 1 FROM public.schedules s WHERE s.id=schedule_id AND s.household_id=restored_schedule_slot_changes.household_id
   AND s.execution_ended_at IS NULL AND med_tracker.sharing_clinical_authority(s.person_id)));
ALTER TABLE public.person_dose_slots ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.person_dose_slots FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.person_dose_slots FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, UPDATE ON public.person_dose_slots TO med_tracker_app;
CREATE POLICY person_dose_slot_authority ON public.person_dose_slots TO med_tracker_app
USING (med_tracker.sharing_clinical_authority(person_id))
WITH CHECK (med_tracker.sharing_clinical_authority(person_id));

ALTER TABLE public.schedule_slot_changes ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.schedule_slot_changes FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.schedule_slot_changes FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT ON public.schedule_slot_changes TO med_tracker_app;
CREATE POLICY schedule_slot_read ON public.schedule_slot_changes FOR SELECT TO med_tracker_app
USING (EXISTS (SELECT 1 FROM public.schedules s WHERE s.person_schedule_id = plan_id
  AND s.household_id = med_tracker.current_household_id()
  AND (s.canonical_origin OR s.created_at <= changed_at)
  AND (s.execution_ended_at IS NULL OR changed_at <= s.execution_ended_at))
  OR EXISTS (SELECT 1 FROM public.shared_schedule_states p WHERE p.id = plan_id
    AND med_tracker.sharing_clinical_authority(p.person_id)));
CREATE POLICY schedule_slot_write ON public.schedule_slot_changes FOR INSERT TO med_tracker_app
WITH CHECK (EXISTS (SELECT 1 FROM public.shared_schedule_states p WHERE p.id = plan_id
  AND p.clinical_revision = schedule_slot_changes.clinical_revision
  AND med_tracker.sharing_clinical_authority(p.person_id)));
