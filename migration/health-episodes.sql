-- SeaQuery schema builders cannot express PostgreSQL CHECK constraints with
-- jsonb_typeof or cross-column comparisons via ALTER TABLE, expression unique
-- indexes using LEAST/GREATEST, ROW LEVEL SECURITY policies, role/sequence
-- GRANT/REVOKE statements, PL/pgSQL trigger functions accessing OLD/TG_TABLE_NAME,
-- or CREATE VIEW ... WITH (security_barrier=true).

ALTER TABLE public.health_events
  ADD CONSTRAINT chk_health_events_ended_time_requires_date
    CHECK (ended_time IS NULL OR ended_on IS NOT NULL),
  ADD CONSTRAINT chk_health_events_date_order
    CHECK (ended_on IS NULL OR started_on <= ended_on),
  ADD CONSTRAINT chk_health_events_time_order
    CHECK (
      ended_on IS NULL
      OR started_on < ended_on
      OR started_time IS NULL
      OR ended_time IS NULL
      OR started_time <= ended_time
    ),
  ADD CONSTRAINT chk_health_events_tags_array
    CHECK (pg_catalog.jsonb_typeof(tags) = 'array'),
  ADD CONSTRAINT chk_health_events_source
    CHECK (source IS NULL OR source IN ('patient', 'carer', 'clinician', 'pharmacy', 'imported'));

ALTER TABLE public.health_event_entries
  ADD CONSTRAINT chk_health_event_entries_kind CHECK (entry_kind IN (0, 1, 2)),
  ADD CONSTRAINT chk_health_event_entries_severity CHECK (severity IN (0, 1, 2)),
  ADD CONSTRAINT chk_health_event_entries_tags_array
    CHECK (pg_catalog.jsonb_typeof(tags) = 'array');

ALTER TABLE public.health_event_summaries
  ADD CONSTRAINT chk_health_event_summaries_source_entry_ids_array
    CHECK (pg_catalog.jsonb_typeof(source_entry_ids) = 'array'),
  ADD CONSTRAINT chk_health_event_summaries_source_dose_link_ids_array
    CHECK (pg_catalog.jsonb_typeof(source_dose_link_ids) = 'array');

CREATE UNIQUE INDEX uq_health_event_relations_pair
  ON public.health_event_relations (
    LEAST(health_event_id, related_health_event_id),
    GREATEST(health_event_id, related_health_event_id)
  );

GRANT UPDATE (entry_kind, occurred_on, occurred_time, time_zone, title, body,
  severity, measurement_kind, measurement_value, measurement_unit, measurement_source,
  contact_kind, clinician_name, practice_name, action_taken, source, tags, updated_at)
  ON public.health_event_entries TO med_tracker_app;
GRANT DELETE ON public.health_event_entries TO med_tracker_app;
CREATE POLICY health_event_entries_household_update ON public.health_event_entries
  FOR UPDATE TO med_tracker_app
  USING (public.measurement_household_access(household_id, person_id))
  WITH CHECK (public.measurement_household_access(household_id, person_id));
CREATE POLICY health_event_entries_household_delete ON public.health_event_entries
  FOR DELETE TO med_tracker_app
  USING (public.measurement_household_access(household_id, person_id));

ALTER TABLE public.conditions ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.conditions FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.conditions FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.conditions TO med_tracker_app;
GRANT SELECT, USAGE ON SEQUENCE public.conditions_id_seq TO med_tracker_app;
CREATE POLICY household_tenant_isolation ON public.conditions
  USING (household_id = med_tracker.current_household_id())
  WITH CHECK (household_id = med_tracker.current_household_id());
CREATE POLICY care_history_subject ON public.conditions FOR SELECT TO med_tracker_owner
  USING (person_id = (SELECT public.current_care_history_subject()));

ALTER TABLE public.health_event_conditions ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.health_event_conditions FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.health_event_conditions FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.health_event_conditions TO med_tracker_app;
GRANT SELECT, USAGE ON SEQUENCE public.health_event_conditions_id_seq TO med_tracker_app;
CREATE POLICY household_tenant_isolation ON public.health_event_conditions
  USING (household_id = med_tracker.current_household_id())
  WITH CHECK (household_id = med_tracker.current_household_id());
CREATE POLICY care_history_subject ON public.health_event_conditions FOR SELECT TO med_tracker_owner
  USING (person_id = (SELECT public.current_care_history_subject()));

ALTER TABLE public.health_event_relations ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.health_event_relations FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.health_event_relations FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.health_event_relations TO med_tracker_app;
GRANT SELECT, USAGE ON SEQUENCE public.health_event_relations_id_seq TO med_tracker_app;
CREATE POLICY household_tenant_isolation ON public.health_event_relations
  USING (household_id = med_tracker.current_household_id())
  WITH CHECK (household_id = med_tracker.current_household_id());

ALTER TABLE public.health_event_dose_links ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.health_event_dose_links FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.health_event_dose_links FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.health_event_dose_links TO med_tracker_app;
GRANT SELECT, USAGE ON SEQUENCE public.health_event_dose_links_id_seq TO med_tracker_app;
CREATE POLICY household_tenant_isolation ON public.health_event_dose_links
  USING (household_id = med_tracker.current_household_id())
  WITH CHECK (household_id = med_tracker.current_household_id());
CREATE POLICY care_history_subject ON public.health_event_dose_links FOR SELECT TO med_tracker_owner
  USING (person_id = (SELECT public.current_care_history_subject()));

ALTER TABLE public.health_event_summaries ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.health_event_summaries FORCE ROW LEVEL SECURITY;
REVOKE ALL ON public.health_event_summaries FROM PUBLIC, med_tracker_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.health_event_summaries TO med_tracker_app;
GRANT SELECT, USAGE ON SEQUENCE public.health_event_summaries_id_seq TO med_tracker_app;
CREATE POLICY household_tenant_isolation ON public.health_event_summaries
  USING (household_id = med_tracker.current_household_id())
  WITH CHECK (household_id = med_tracker.current_household_id());

-- Extend ADR 0023 retention triggers for episode fields, condition_titles, entries (kind = 3), and dose links (kind = 4).
CREATE OR REPLACE FUNCTION public.retain_deleted_care_event() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
DECLARE
  v_condition_titles text;
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM public.households
    WHERE id = OLD.household_id AND status = 'archived' AND lifecycle_state = 'purging'
      AND offboarded_at IS NOT NULL
  ) THEN
    RETURN OLD;
  END IF;

  IF TG_TABLE_NAME = 'health_events' THEN
    SELECT pg_catalog.string_agg(c.title, ', ' ORDER BY c.title, c.id)
    INTO v_condition_titles
    FROM public.health_event_conditions hec
    JOIN public.conditions c
      ON c.id = hec.condition_id
      AND c.household_id = hec.household_id
      AND c.person_id = hec.person_id
    WHERE hec.health_event_id = OLD.id
      AND hec.household_id = OLD.household_id
      AND hec.person_id = OLD.person_id;

    INSERT INTO public.retained_care_events
      (id, kind, person_id, origin_household_id, occurred_at, recorded_at,
       title, notes, detail, recorded_by, ended_on,
       health_event_id, started_time, ended_time, time_zone, clinician_name, practice_name, condition_titles)
    VALUES (OLD.id, 2, OLD.person_id, OLD.household_id, OLD.started_on::timestamp, OLD.created_at,
      OLD.title, OLD.notes, OLD.action_taken,
      (SELECT whodunnit FROM public.versions
        WHERE item_type = 'HealthEvent' AND item_id = OLD.id AND event = 'create'
        ORDER BY id LIMIT 1),
      OLD.ended_on,
      OLD.id, OLD.started_time, OLD.ended_time, OLD.time_zone, OLD.clinician_name, OLD.practice_name, v_condition_titles);
  ELSIF OLD.resolved_at IS NOT NULL THEN
    INSERT INTO public.retained_care_events
      (id, kind, person_id, origin_household_id, occurred_at, recorded_at,
       title, notes, detail, reason, recorded_by, recorder_membership_id)
    SELECT OLD.id, 1, COALESCE(schedule.person_id, assignment.person_id), OLD.household_id,
      OLD.resolved_at, OLD.created_at, medication.name, OLD.note, OLD.outcome, OLD.reason,
      (SELECT whodunnit FROM public.versions
        WHERE item_type = 'MedicationDoseOccurrence' AND item_id = OLD.id
          AND event IN ('create', 'update') ORDER BY id DESC LIMIT 1),
      OLD.resolved_by_membership_id
    FROM (SELECT OLD.schedule_id, OLD.person_medication_id) AS source
    LEFT JOIN public.schedules schedule ON schedule.id = source.schedule_id
      AND schedule.household_id = OLD.household_id
    LEFT JOIN public.person_medications assignment ON assignment.id = source.person_medication_id
      AND assignment.household_id = OLD.household_id
    LEFT JOIN public.medications medication ON medication.id =
      COALESCE(schedule.medication_id, assignment.medication_id);
  END IF;

  RETURN OLD;
END
$body$;

ALTER FUNCTION public.retain_deleted_care_event() OWNER TO med_tracker_owner;

CREATE OR REPLACE FUNCTION public.retain_deleted_care_event_entry() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
DECLARE
  v_entry_kind text;
  v_title text;
  v_measurement_summary text;
BEGIN
  IF OLD.entry_kind = 0 OR NOT EXISTS (
    SELECT 1 FROM public.households
    WHERE id = OLD.household_id AND status = 'archived' AND lifecycle_state = 'purging'
      AND offboarded_at IS NOT NULL
  ) THEN
    RETURN OLD;
  END IF;

  v_entry_kind := CASE OLD.entry_kind
    WHEN 0 THEN 'note'
    WHEN 1 THEN 'observation'
    WHEN 2 THEN 'care_contact'
    ELSE NULL
  END;

  v_title := COALESCE(
    NULLIF(OLD.title, ''),
    (SELECT title FROM public.retained_care_events WHERE kind = 2 AND id = OLD.health_event_id),
    (SELECT title FROM public.health_events WHERE id = OLD.health_event_id AND household_id = OLD.household_id)
  );

  v_measurement_summary := CASE
    WHEN OLD.measurement_kind IS NOT NULL AND OLD.measurement_value IS NOT NULL THEN
      pg_catalog.btrim(pg_catalog.concat_ws(' ', OLD.measurement_kind || ':', OLD.measurement_value, OLD.measurement_unit))
    ELSE NULL
  END;

  INSERT INTO public.retained_care_events
    (id, kind, person_id, origin_household_id, occurred_at, recorded_at,
     title, notes, detail, recorded_by, recorder_membership_id,
     health_event_id, started_time, time_zone, entry_kind, clinician_name, practice_name, measurement_summary, contact_kind, entry_source)
  VALUES (
    OLD.id,
    3,
    OLD.person_id,
    OLD.household_id,
    OLD.occurred_on::timestamp,
    OLD.created_at AT TIME ZONE 'UTC',
    v_title,
    OLD.body,
    OLD.action_taken,
    (SELECT whodunnit FROM public.versions
      WHERE item_type = 'HealthEventEntry' AND item_id = OLD.id AND event = 'create'
      ORDER BY id LIMIT 1),
    OLD.recorded_by_membership_id,
    OLD.health_event_id,
    OLD.occurred_time,
    OLD.time_zone,
    v_entry_kind,
    OLD.clinician_name,
    OLD.practice_name,
    v_measurement_summary,
    OLD.contact_kind,
    OLD.source
  );

  RETURN OLD;
END
$body$;

ALTER FUNCTION public.retain_deleted_care_event_entry() OWNER TO med_tracker_owner;
REVOKE ALL ON FUNCTION public.retain_deleted_care_event_entry() FROM PUBLIC, med_tracker_app;
CREATE TRIGGER retain_deleted_care_event_entry BEFORE DELETE ON public.health_event_entries
FOR EACH ROW WHEN (OLD.household_id = med_tracker.current_household_id())
EXECUTE FUNCTION public.retain_deleted_care_event_entry();

CREATE OR REPLACE FUNCTION public.retain_deleted_dose_link() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog AS $body$
DECLARE
  v_occurred_at timestamp;
  v_medicine text;
  v_episode_title text;
  v_recorded_by text;
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM public.households
    WHERE id = OLD.household_id AND status = 'archived' AND lifecycle_state = 'purging'
      AND offboarded_at IS NOT NULL
  ) THEN
    RETURN OLD;
  END IF;

  SELECT
    COALESCE(mt.taken_at, ra.taken_at, OLD.created_at),
    COALESCE(med.name, ra.medicine),
    COALESCE(he.title, rce.title),
    (SELECT whodunnit FROM public.versions
      WHERE item_type = 'HealthEventDoseLink' AND item_id = OLD.id AND event = 'create'
      ORDER BY id LIMIT 1)
  INTO v_occurred_at, v_medicine, v_episode_title, v_recorded_by
  FROM (SELECT OLD.medication_take_id, OLD.health_event_id) AS src
  LEFT JOIN public.medication_takes mt
    ON mt.id = src.medication_take_id AND mt.household_id = OLD.household_id
  LEFT JOIN public.schedules sched
    ON sched.id = mt.schedule_id AND sched.household_id = OLD.household_id
  LEFT JOIN public.person_medications pm
    ON pm.id = mt.person_medication_id AND pm.household_id = OLD.household_id
  LEFT JOIN public.medications med
    ON med.id = COALESCE(mt.taken_from_medication_id, sched.medication_id, pm.medication_id)
  LEFT JOIN public.retained_administrations ra
    ON ra.id = src.medication_take_id
    AND ra.person_id = OLD.person_id
    AND ra.origin_household_id = OLD.household_id
  LEFT JOIN public.health_events he
    ON he.id = src.health_event_id AND he.household_id = OLD.household_id
  LEFT JOIN public.retained_care_events rce
    ON rce.kind = 2 AND rce.id = src.health_event_id AND rce.person_id = OLD.person_id;

  INSERT INTO public.retained_care_events
    (id, kind, person_id, origin_household_id, occurred_at, recorded_at,
     title, detail, reason, recorded_by, health_event_id)
  VALUES (
    OLD.id,
    4,
    OLD.person_id,
    OLD.household_id,
    v_occurred_at,
    OLD.created_at,
    v_medicine,
    v_episode_title,
    OLD.reason,
    v_recorded_by,
    OLD.health_event_id
  );

  RETURN OLD;
END
$body$;

ALTER FUNCTION public.retain_deleted_dose_link() OWNER TO med_tracker_owner;
REVOKE ALL ON FUNCTION public.retain_deleted_dose_link() FROM PUBLIC, med_tracker_app;
CREATE TRIGGER retain_deleted_dose_link BEFORE DELETE ON public.health_event_dose_links
FOR EACH ROW WHEN (OLD.household_id = med_tracker.current_household_id())
EXECUTE FUNCTION public.retain_deleted_dose_link();
