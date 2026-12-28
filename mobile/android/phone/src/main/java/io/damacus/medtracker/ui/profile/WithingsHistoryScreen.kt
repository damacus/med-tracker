package io.damacus.medtracker.ui.profile

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.WithingsCursor
import io.damacus.medtracker.data.api.WithingsHistoryClient
import io.damacus.medtracker.data.api.WithingsHistoryPage
import io.damacus.medtracker.data.api.WithingsObservation
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.time.format.FormatStyle

@Composable
internal fun WithingsHistoryScreen(session: AppSession, onBack: () -> Unit) {
    val client = remember { WithingsHistoryClient() }
    WithingsHistoryScreen(onBack) { cursor ->
        client.load(session.serverUrl, session.accessToken, cursor)
    }
}

@Composable
internal fun WithingsHistoryScreen(
    onBack: () -> Unit,
    load: suspend (WithingsCursor?) -> ApiResult<WithingsHistoryPage>
) {
    var cursors by remember { mutableStateOf(listOf<WithingsCursor?>(null)) }
    var attempt by remember { mutableIntStateOf(0) }
    Column(modifier = Modifier.fillMaxSize()) {
        TextButton(onClick = onBack, modifier = Modifier.padding(start = 8.dp)) {
            Text("Back to profile")
        }
        Text(
            "Withings history",
            modifier = Modifier.padding(horizontal = 16.dp).semantics { heading() },
            style = MaterialTheme.typography.headlineSmall
        )
        key(cursors.last(), attempt) {
            val result by produceState<ApiResult<WithingsHistoryPage>?>(initialValue = null) {
                value = load(cursors.last())
            }
            val current = result
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                when (current) {
                    null -> item { CircularProgressIndicator() }
                    is ApiResult.Success -> {
                        if (current.data.observations.isEmpty()) item { Text("No Withings records to show.") }
                        items(current.data.observations, key = { it.id }) { observation ->
                            ObservationCard(observation)
                        }
                    }
                    is ApiResult.Error, is ApiResult.NetworkError -> item {
                        Text("Withings history is unavailable.")
                        val status = (current as? ApiResult.Error)?.statusCode
                        if (current is ApiResult.NetworkError || status == 408 || status == 429 || (status ?: 0) >= 500) {
                            TextButton(onClick = { attempt++ }) { Text("Retry") }
                        }
                    }
                }
                val next = (current as? ApiResult.Success)?.data?.nextCursor
                if (cursors.size > 1 || (next != null && next !in cursors)) item {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (cursors.size > 1) {
                            TextButton(onClick = { cursors = cursors.dropLast(1) }) { Text("Previous page") }
                        }
                        if (next != null && next !in cursors) {
                            TextButton(onClick = { cursors = cursors + next }) { Text("Next page") }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ObservationCard(observation: WithingsObservation) {
    val content = observation.content
    OutlinedCard(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Text(categoryLabel(observation.category), style = MaterialTheme.typography.titleMedium)
            Text(
                content.day ?: displayTimestamp(observation.observedAt),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            val kind = content.kind?.let(::displayLabel)
            when (content.type) {
                "session" -> {
                    kind?.let { Text(it) }
                    content.end?.let { Text("Ended " + displayTimestamp(it)) }
                }
                "series" -> {
                    kind?.let { Text(it) }
                    val count = content.sampleCount ?: content.samples.size
                    val missing = content.missingCount ?: content.samples.count { it.value == null }
                    Text(if (count == 1) "1 sample" else "$count samples")
                    if (missing > 0) Text(if (missing == 1) "1 missing sample" else "$missing missing samples")
                }
                "recording" -> kind?.let { Text(it) }
                "annotation" -> content.text?.let { Text(it) }
            }
            val metrics = if (content.type == "measurement") content.components else content.metrics
            metrics.forEach { metric ->
                val measurement = listOf(metric.value, metric.unit).filter { it.isNotBlank() }.joinToString(" ")
                Text("${displayLabel(metric.code)} · $measurement", style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

private fun categoryLabel(category: String) = when (category) {
    "measurements" -> "Measurements"
    "daily_activity" -> "Daily activity"
    "workouts" -> "Workout"
    "intraday" -> "Activity samples"
    "sleep_summary" -> "Sleep summary"
    "sleep" -> "Sleep session"
    "heart" -> "ECG"
    "stetho" -> "Stethoscope recording"
    else -> displayLabel(category)
}

private fun displayLabel(value: String): String = value.replace('_', ' ').replaceFirstChar { it.uppercase() }

private fun displayTimestamp(value: String): String = try {
    DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT)
        .withZone(ZoneId.systemDefault())
        .format(Instant.parse(value))
} catch (_: DateTimeParseException) {
    value
}
