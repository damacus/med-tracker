package io.damacus.medtracker.ui.measurements

import io.damacus.medtracker.data.offline.MeasurementComponent
import io.damacus.medtracker.data.offline.WeightReading
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MeasurementCatalogueTest {
    private val observed = ObservationTime("2026-10-25", "00:00", "Europe/London")

    @Test
    fun recordsPairedPressureAndKeepsItsOptionalPulseInTheSameReading() {
        val draft = ReadingDraft(ReadingKind.BLOOD_PRESSURE, 0, observed,
            mapOf("systolic" to "120", "diastolic" to "80", "pulse" to "62"), mapOf("arm" to "left"))
        val encoded = draft.validate().getOrThrow()
        assertEquals("2026-10-25T00:00:00+01:00", encoded.observedAt)
        assertEquals("Europe/London", encoded.timeZone)
        assertEquals(listOf("systolic", "diastolic", "pulse"), encoded.components.map { it.code })
        assertEquals(mapOf("arm" to "left"), encoded.context)
        assertTrue(draft.copy(values = mapOf("systolic" to "120")).validate().isFailure)
    }

    @Test
    fun namedTimeZoneOverlapRequiresAnOffsetAndGapCannotBeSaved() {
        val repeated = ObservationTime("2026-10-25", "01:30", "Europe/London")
        assertEquals(listOf("+01:00", "Z"), repeated.offsets())
        assertNull(repeated.asOffsetDateTime())
        assertEquals("+01:00", repeated.copy(offset = "+01:00").asOffsetDateTime()?.offset?.id)
        assertNull(ObservationTime("2026-03-29", "01:30", "Europe/London").asOffsetDateTime())
    }

    @Test
    fun compoundWeightKeepsBothEnteredValuesAndRejectsAnOutOfRangeMinorComponent() {
        val weight = ReadingDraft(ReadingKind.WEIGHT, 2, observed, mapOf("mass" to "10", "pounds" to "2.5"))
        assertEquals(listOf(MeasurementComponent("mass", "10", "[stone_av]"),
            MeasurementComponent("pounds", "2.5", "[lb_av]")), weight.validate().getOrThrow().components)
        assertTrue(weight.copy(values = mapOf("mass" to "10", "pounds" to "14")).validate().isFailure)
    }

    @Test
    fun weightCheckIncludesTenPercentAtOneCalendarMonthAndSkipsSmallerOrOlderChanges() {
        val date = ObservationTime("2026-11-01", "12:00", "Europe/London")
        val draft = ReadingDraft(ReadingKind.WEIGHT, 0, date, mapOf("mass" to "63"))
        val prior = reading("2026-10-01")
        assertEquals(prior, weightCheck(draft.validate().getOrThrow(), listOf(prior), null))
        assertNull(weightCheck(draft.copy(values = mapOf("mass" to "63.1")).validate().getOrThrow(), listOf(prior), null))
        assertNull(weightCheck(draft.validate().getOrThrow(), listOf(reading("2026-09-30")), null))
    }

    @Test
    fun valueOnlyCorrectionPreservesFractionalSecondsAndNamedOffset() {
        val original = reading("2026-10-25").copy(observedAt = "2026-10-25T01:30:00.123456+01:00")
        val updated = ReadingDraft.from(ReadingKind.WEIGHT, original)
            .copy(values = mapOf("mass" to "71")).validate().getOrThrow()
        assertEquals(original.observedAt, updated.observedAt)
        assertEquals(original.timeZone, updated.timeZone)
    }

    private fun reading(date: String) = WeightReading(
        portableId = "weight", personId = "person", observedAt = "${date}T12:00:00+01:00",
        timeZone = "Europe/London", localDate = date,
        components = listOf(MeasurementComponent("mass", "70", "kg")),
        normalisedComponents = listOf(MeasurementComponent("mass", "70", "kg")),
        version = 1, etag = "v1", createdAt = "", updatedAt = "", createdBy = "", updatedBy = ""
    )
}
