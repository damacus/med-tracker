package io.damacus.medtracker.ui.dashboard

import io.damacus.medtracker.data.api.DoseOccurrenceDto
import io.damacus.medtracker.data.model.*
import io.damacus.medtracker.notifications.ScheduledReminder
import java.time.Instant
import java.time.ZoneOffset
import org.junit.Assert.*
import org.junit.Test

class TodayWidgetTest {
    private val now = Instant.parse("2026-06-15T08:00:00Z")
    private val first = DoseOccurrenceDto("a", 1, "open", true)
    private val next = first.copy(key = "b", due = false, scheduledAt = "2026-06-15T08:05Z")
    private val state = DashboardUiState(
        timelineLoadedAt = now, widgetEligible = true, failedOccurrenceScheduleIds = emptySet(),
        dashboardData = DashboardData(
            schedules = listOf(ScheduleDto(1, personId = 1, medicationId = 1)),
            people = listOf(PersonDto(1, name = "Private name")),
            medications = listOf(MedicationDto(1, name = "Private medication"))
        ),
        upcomingDoseOccurrences = listOf(first, next, first.copy(key = "c", outcome = "taken"))
    )

    @Test fun summaryContainsOnlyOpenDoseCountAndNextTime() {
        val summary = requireNotNull(state.widgetSummary(now, ZoneOffset.UTC, true))
        assertEquals(2, summary.remaining)
        assertEquals("08:05", summary.nextTime)
        assertEquals(now.plusSeconds(300), summary.expires)
        assertFalse(summary.toString().contains("Private"))
        assertEquals(summary, state.widgetSummary(now, ZoneOffset.UTC, true))
    }

    @Test fun lockExpiryAndFailedReadsClearTheSummary() {
        assertNull(state.widgetSummary(now, ZoneOffset.UTC, false))
        assertNull(state.copy(isRefreshing = true).widgetSummary(now, ZoneOffset.UTC, true))
        assertNull(state.widgetSummary(now.plusSeconds(3600), ZoneOffset.UTC, true))
        assertNull(state.copy(failedOccurrenceScheduleIds = setOf(1L)).widgetSummary(now, ZoneOffset.UTC, true))
        val late = Instant.parse("2026-06-15T23:59:00Z")
        assertEquals(late.plusSeconds(60), state.copy(timelineLoadedAt = late).widgetSummary(late, ZoneOffset.UTC, true)?.expires)
    }

    @Test fun reminderOnlyReviewsTheSpecifiedOpenDoseAfterReload() {
        val target = ScheduledReminder(1, "Medication", null, "", "", 0, occurrenceKey = "a")
        assertEquals("a", state.reviewReminder(target).reminderReview?.occurrence?.key)
        val other = state.copy(dashboardData = state.dashboardData.copy(selectedPersonId = 2))
        assertEquals("a", other.reviewReminder(target).reminderReview?.occurrence?.key)
        assertNull(state.reviewReminder(target.copy(occurrenceKey = "b")).reminderReview)
        assertNull(state.reviewReminder(target.copy(occurrenceKey = "c")).reminderReview)
        assertNull(state.reviewReminder(target.copy(scheduleId = 2)).reminderReview)
    }
}
