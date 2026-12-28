package io.damacus.medtracker.ui.dashboard

import io.damacus.medtracker.data.api.DoseOccurrenceDto
import io.damacus.medtracker.data.model.DashboardData
import io.damacus.medtracker.data.model.ScheduleDto
import java.time.Instant
import java.time.ZoneId
import org.junit.Assert.*
import org.junit.Test

class TodayDoseTest {
    private val now = Instant.parse("2026-06-24T11:00:00Z")
    private val zone = ZoneId.of("Europe/London")
    private val source = ScheduleDto(id = 1, personId = 1)
    private val slot = DoseOccurrenceDto("one", 1, "open", true, scheduledAt = "2026-06-24T10:30Z")
    private fun today(vararg slots: DoseOccurrenceDto) = DashboardUiState(
        dashboardData = DashboardData(
            schedules = listOf(source, source.copy(id = 2, personId = 2), source.copy(id = 3, paused = true)),
            selectedPersonId = 1
        ),
        upcomingDoseOccurrences = slots.toList()
    ).timeline(now, zone)

    @Test fun scheduleDayControlsFetchDisplayAndRollover() {
        val instant = Instant.parse("2026-06-24T04:30:00Z")
        val phone = ZoneId.of("America/New_York")
        val west = source.copy(executionZone = "America/Los_Angeles")
        val east = source.copy(id = 2, executionZone = "Pacific/Kiritimati")
        assertEquals("2026-06-23", west.dayAt(instant, phone).toString())
        assertEquals("2026-06-24", east.dayAt(instant, phone).toString())
        val state = DashboardUiState(
            dashboardData = DashboardData(schedules = listOf(west, east)),
            upcomingDoseOccurrences = listOf(slot.copy(windowStartsOn = "2026-06-23", scheduledAt = "2026-06-24T04:00Z")),
            timelineLoadedAt = instant
        )
        assertTrue(state.timeline(instant, phone).single().isDueNow)
        assertTrue(state.needsTimelineRefresh(instant.plusSeconds(10800), phone))
    }

    @Test fun prnIsReviewedWithoutAnOccurrenceAndUsesItsOwnSource() {
        val prn = source.copy(isPrn = true, medicationId = 1, doseAmount = 1.0, doseUnit = "ml",
            canRecord = true, startDate = "2026-06-24", endDate = "2026-06-24")
        val entry = prn.asNeededAt(now, zone)!!
        assertEquals("schedule", entry.sourceType)
        assertNotEquals(entry.key, entry.copy(sourceType = "person_medication").key)
        assertNull(prn.copy(paused = true).asNeededAt(now, zone))
        assertNull(prn.asNeededAt(now.plusSeconds(86400), zone))
        assertNull(source.asNeededAt(now, zone))
    }

    @Test fun ordersVisibleDosesAndUsesTheThirtyMinuteBoundary() {
        val rows = today(
            slot.copy(key = "later", scheduledAt = "2026-06-24T13:00+01:00", due = false),
            slot.copy(key = "recent", scheduledAt = "2026-06-24T10:30:01Z"),
            slot, slot, slot.copy(scheduleId = 2), slot.copy(scheduleId = 3),
            slot.copy(key = "removed", expected = false),
            slot.copy(key = "earlier", scheduledAt = "2026-06-24T08:00:00Z", outcome = "taken")
        )
        assertEquals(listOf("09:00", "11:30", "11:30", "13:00"), rows.map { it.timeLabel })
        assertEquals(listOf(DoseStatus.TAKEN, DoseStatus.OVERDUE, DoseStatus.DUE, DoseStatus.UPCOMING), rows.map { it.status })
        assertEquals(listOf(false, true, true, false), rows.map { it.canUpdate })
    }

    @Test fun includesUntimedWindowsWithoutInventingTimesOrActions() {
        val flexible = slot.copy(scheduledAt = null, windowStartsOn = "2026-06-23", windowEndsOn = "2026-06-25")
        val rows = today(flexible, flexible.copy(key = "past", windowEndsOn = "2026-06-23"))
        assertNull(rows.single().timeLabel)
        assertEquals(DoseStatus.DUE, rows.single().status)
        assertFalse(today(slot.copy(outcome = "unknown")).single().canUpdate)
        assertFalse(today(slot.copy(due = false)).single().canUpdate)
    }

    @Test fun returningAfterADueTimeOrMidnightRefreshesOnceIdle() {
        val state = DashboardUiState(
            dashboardData = DashboardData(schedules = listOf(source)),
            upcomingDoseOccurrences = listOf(slot.copy(due = false)),
            timelineLoadedAt = now.minusSeconds(3600)
        )
        assertTrue(state.needsTimelineRefresh(now, zone))
        assertFalse(state.copy(takingScheduleId = 1).needsTimelineRefresh(now, zone))
        assertFalse(state.copy(timelineLoadedAt = now).needsTimelineRefresh(now, zone))
        assertTrue(state.needsTimelineRefresh(now.plusSeconds(86400), zone))
    }
}
