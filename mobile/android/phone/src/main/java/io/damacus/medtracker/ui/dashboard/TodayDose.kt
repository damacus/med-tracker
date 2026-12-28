package io.damacus.medtracker.ui.dashboard

import io.damacus.medtracker.data.api.DoseOccurrenceDto
import io.damacus.medtracker.data.model.DashboardScheduleItem
import io.damacus.medtracker.data.model.ScheduleDto
import io.damacus.medtracker.data.model.AsNeededMedicine
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

enum class DoseStatus(val label: String) {
    TAKEN("Taken"), NOT_TAKEN("Not taken"), OVERDUE("Overdue"),
    DUE("Due now"), UPCOMING("Upcoming"), UNKNOWN("Status unavailable")
}

data class TodayDose(
    val source: DashboardScheduleItem,
    val occurrence: DoseOccurrenceDto,
    val status: DoseStatus,
    val scheduled: Instant?,
    val timeLabel: String?
) {
    val schedule get() = source.schedule
    val person get() = source.person
    val medication get() = source.medication
    val isDueNow get() = status == DoseStatus.DUE || status == DoseStatus.OVERDUE
    val canUpdate get() = schedule.canRecord != false && (isDueNow ||
        (status == DoseStatus.NOT_TAKEN && !occurrence.etag.isNullOrBlank()))
}

private fun ScheduleDto.forOccurrence(day: String): ScheduleDto {
    val step = taperSteps.firstOrNull { day in it.startDate.toString()..it.endDate.toString() } ?: return this
    return copy(
        doseAmount = (step.amount ?: step.doseAmount)?.toDoubleOrNull() ?: doseAmount,
        doseUnit = step.unit ?: step.doseUnit ?: doseUnit,
        maxDailyDoses = step.maxDailyDoses ?: maxDailyDoses,
        minHoursBetweenDoses = step.minHoursBetweenDoses?.toDoubleOrNull() ?: minHoursBetweenDoses
    )
}

private val timeFormat = DateTimeFormatter.ofPattern("HH:mm")
private const val MISSED_DOSE_GRACE_SECONDS = 30L * 60

internal fun ScheduleDto.calendarZone(fallback: ZoneId) =
    executionZone?.let { runCatching { ZoneId.of(it) }.getOrNull() } ?: fallback

internal fun ScheduleDto.dayAt(now: Instant, fallback: ZoneId = ZoneId.systemDefault()) =
    now.atZone(calendarZone(fallback)).toLocalDate()

internal fun ScheduleDto.asNeededAt(now: Instant, fallback: ZoneId = ZoneId.systemDefault()): AsNeededMedicine? {
    if (!isPrn || !active || paused) return null
    val day = dayAt(now, fallback).toString()
    if (startDate != null && day < startDate || endDate != null && day > endDate) return null
    return AsNeededMedicine(
        id ?: return null, personId ?: return null, medicationId ?: return null,
        exactAmount ?: doseAmount?.toString(), doseUnit, maxDailyDoses, minHoursBetweenDoses?.toString(),
        canRecord == true, stockIds, "schedule"
    )
}

fun DashboardUiState.timeline(now: Instant, zone: ZoneId = ZoneId.systemDefault()): List<TodayDose> {
    val bySchedule = upcomingDoseOccurrences.groupBy { it.scheduleId }
    return dashboardData.displayScheduleItems.flatMap { source ->
        val id = source.schedule.id ?: return@flatMap emptyList()
        if (source.schedule.isPrn) return@flatMap emptyList()
        val calendar = source.schedule.calendarZone(zone)
        val today = source.schedule.dayAt(now, zone).toString()
        val slots = bySchedule[id] ?: listOfNotNull(doseOccurrencesByScheduleId[id])
        slots.distinctBy { it.key }.mapNotNull { dose ->
            val at = dose.scheduledAt?.let { runCatching { java.time.OffsetDateTime.parse(it).toInstant() }.getOrNull() }
            val start = dose.windowStartsOn ?: at?.atZone(calendar)?.toLocalDate()?.toString() ?: today
            val end = dose.windowEndsOn ?: start
            if (today !in start..end || dose.scheduleId != id || dose.key.isBlank()) return@mapNotNull null
            if (!dose.expected && dose.outcome == "open") return@mapNotNull null
            val status = when {
                dose.outcome == "taken" -> DoseStatus.TAKEN
                dose.outcome == "not_taken" -> DoseStatus.NOT_TAKEN
                dose.outcome != "open" -> DoseStatus.UNKNOWN
                !dose.due -> DoseStatus.UPCOMING
                at != null && !at.plusSeconds(MISSED_DOSE_GRACE_SECONDS).isAfter(now) -> DoseStatus.OVERDUE
                else -> DoseStatus.DUE
            }
            val effective = source.schedule.forOccurrence(start)
            TodayDose(source.copy(schedule = effective), dose, status, at, at?.atZone(zone)?.format(timeFormat))
        }
    }.sortedWith(compareBy({ it.scheduled ?: Instant.MAX }, { it.occurrence.position }, { it.occurrence.key }))
}

internal fun DashboardUiState.needsTimelineRefresh(now: Instant, zone: ZoneId): Boolean {
    val loaded = timelineLoadedAt ?: return false
    if (isLoading || isRefreshing || takingScheduleId != null) return false
    if (loaded.atZone(zone).toLocalDate() != now.atZone(zone).toLocalDate()) return true
    if (dashboardData.schedules.any { it.dayAt(loaded, zone) != it.dayAt(now, zone) }) return true
    return timeline(now, zone).any {
        it.status == DoseStatus.UPCOMING && it.scheduled != null && it.scheduled > loaded && it.scheduled <= now
    }
}

internal fun DashboardUiState.reviewReminder(target: io.damacus.medtracker.notifications.ScheduledReminder): DashboardUiState {
    val all = copy(dashboardData = dashboardData.copy(selectedPersonId = null))
    val dose = all.displayScheduleItems.singleOrNull {
        it.schedule.id == target.scheduleId && it.occurrence.key == target.occurrenceKey &&
            it.schedule.portableId == target.schedulePortableId && it.isDueNow && it.canUpdate &&
            it.person != null && it.medication != null &&
            (it.scheduled == null || it.scheduled.toEpochMilli() == (target.snoozedFrom ?: target.triggerAtMillis))
    }
    return if (dose == null) copy(errorMessage = "This reminder is no longer available.")
    else all.copy(reminderReview = dose)
}
