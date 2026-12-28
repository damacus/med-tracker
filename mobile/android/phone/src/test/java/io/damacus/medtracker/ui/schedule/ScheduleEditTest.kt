package io.damacus.medtracker.ui.schedule

import io.medtracker.client.models.ScheduleConfig
import io.medtracker.client.models.ScheduleConfig.DoseSlots.*
import org.junit.Assert.*
import org.junit.Test

class ScheduleEditTest {
    @Test fun requireBothNamesToEdit() {
        val schedule = io.damacus.medtracker.data.model.ScheduleDto(personId = 2, medicationId = 3)
        val people = listOf(io.damacus.medtracker.data.model.PersonDto(2, name = "Alex"))
        val medicines = listOf(io.damacus.medtracker.data.model.MedicationDto(3, name = "Drops"))
        assertNull(scheduleEditorTitle(schedule, emptyList(), medicines))
        assertNull(scheduleEditorTitle(schedule, people, emptyList()))
        assertEquals("Alex · Drops", scheduleEditorTitle(schedule, people, medicines))
    }

    private val dose = DoseFields("2026-12-01", "2026-12-31", "1", "mg", "2", "4", "08:00, 20:00")

    @Test fun intervalValidationDistinguishesBaseFromSteps() {
        for (bad in listOf("2.5", "2147483648", "0", "-1")) assertNotNull(dose.copy(interval = bad).error())
        assertNull(dose.copy(interval = "2.0").error())
        assertNull(dose.copy(interval = "2.5").error(step = true))
    }

    @Test fun optionMustMatchTheReviewedDose() {
        val option = DoseChoice(55, "2.00", "mg", "Adult")
        val draft = ScheduleDraft("daily", dose.copy(times = "08:00"), option = option)
        assertNotNull(draft.error())
        val edited = draft.copy(dose = draft.dose.copy(amount = "2"))
        assertNull(edited.error())
        assertEquals("55", edited.attributes(ScheduleConfig()).sourceDosageOptionId)
        assertTrue(edited.review().contains("Adult"))
        assertNotNull(edited.copy(dose = edited.dose.copy(unit = "ml")).error())
    }

    @Test fun namedTimesAreResolvedOnServer() {
        val draft = ScheduleDraft("multiple_daily", dose, slots = setOf(breakfast, bedtime))
        assertNull(draft.error())
        val config = draft.attributes(ScheduleConfig(remindersEnabled = false)).scheduleConfig!!
        assertNull(config.times)
        assertEquals(false, config.remindersEnabled)
        assertEquals(setOf(breakfast, bedtime), config.doseSlots)
        assertNotNull(draft.copy(slots = setOf(breakfast)).error())
        assertNotNull(draft.copy(kind = "daily").error())
        assertTrue(draft.review().contains("Bedtime"))
    }

    @Test fun taperRequiresOrderedNonOverlappingStepsAndValidLimits() {
        val first = dose.copy(end = "2026-12-10")
        val last = dose.copy(start = "2026-12-11", amount = "0.5")
        val draft = ScheduleDraft("tapering", dose, steps = listOf(first, last))
        assertNull(draft.error())
        assertEquals("0.5", draft.attributes(ScheduleConfig()).scheduleConfig!!.taperSteps!!.last().amount)
        for (value in listOf("2026-12-11", "0.5 mg", "20:00", "2", "4")) assertTrue(draft.review().contains(value))
        for (bad in listOf(last.copy(start = first.end), last.copy(times = "25:10"), last.copy(amount = "0"),
            last.copy(limit = "-1"), last.copy(interval = "x"), last.copy(start = "2026-02-30"))) {
            assertNotNull(draft.copy(steps = listOf(first, bad)).error())
        }
    }

    @Test fun optionalSlotTimesCannotBeMalformed() {
        assertTrue(validSlotTimes(listOf("08:30", "", "16:00", "21:00")))
        assertFalse(validSlotTimes(listOf("08:30", "", "16:00", "24:00")))
    }
}
