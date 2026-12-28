package io.damacus.medtracker.ui.dashboard

import java.time.Instant
import java.time.ZoneId

data class TodaySummary(val remaining: Int, val nextTime: String?, val expires: Instant)

fun DashboardUiState.widgetSummary(now: Instant, zone: ZoneId, unlocked: Boolean): TodaySummary? {
    val loaded = timelineLoadedAt ?: return null
    if (!unlocked || !widgetEligible || isRefreshing || failedOccurrenceScheduleIds?.isEmpty() != true || isLoading || errorMessage != null) return null
    val midnight = loaded.atZone(zone).toLocalDate().plusDays(1).atStartOfDay(zone).toInstant()
    val expiry = minOf(midnight, loaded.plusSeconds(900))
    if (now < loaded || now >= expiry) return null
    val all = copy(dashboardData = dashboardData.copy(selectedPersonId = null))
    val open = all.timeline(now, zone).filter { it.status == DoseStatus.UPCOMING || it.isDueNow }
    val next = open.firstOrNull { it.scheduled?.isAfter(now) == true }
    return TodaySummary(open.size, next?.timeLabel, minOf(expiry, next?.scheduled ?: expiry))
}
