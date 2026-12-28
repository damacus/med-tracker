package io.damacus.medtracker.ui.dashboard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.damacus.medtracker.auth.LocalAppPrivacyShielded
import io.damacus.medtracker.data.model.AsNeededMedicine
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

private fun localTime(timestamp: String): String = Instant.parse(timestamp)
    .atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT))

@Composable
internal fun AsNeededSection(
    state: DashboardUiState,
    onReview: (AsNeededMedicine?) -> Unit,
    onConfirm: (Long?) -> Unit
) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text("As needed", style = MaterialTheme.typography.titleLarge)
        if (state.asNeededUnavailable) {
            Text("Could not load as-needed medicines. Pull down to retry.", color = MaterialTheme.colorScheme.error)
        }
        state.visibleAsNeeded.forEach { assignment ->
            val person = state.dashboardData.people.find { it.id == assignment.personId }?.name
            val medicine = state.dashboardData.medications.find { it.id == assignment.medicationId }
            val name = medicine?.displayName ?: medicine?.name
            val pending = state.uncertainTakes[assignment.key]
            val retry = pending?.takeIf { it.matches(assignment) }?.request
            val last = state.dashboardData.recentTakes.asSequence()
                .filter(assignment::matches)
                .mapNotNull { it.takenAt }
                .mapNotNull { runCatching { java.time.OffsetDateTime.parse(it).toInstant() }.getOrNull() }
                .maxOrNull()
            val details = buildList {
                add(person ?: "Person unavailable")
                if (assignment.sourceType == "schedule") add("As-needed schedule")
                if (pending == null && state.needsLocations(assignment)) add("Stock locations unavailable. Pull down to retry.")
                if (assignment.stockIds?.isEmpty() == true && pending == null) add("No eligible stock available")
                if (assignment.amount != null && !assignment.unit.isNullOrBlank()) {
                    add("${assignment.amount} ${assignment.unit}")
                } else {
                    add("Dose details unavailable")
                }
                assignment.dailyLimit?.let { add("Daily limit: $it") }
                assignment.intervalHours?.let { add("Minimum interval: $it h") }
                last?.let { add("Last recorded: ${localTime(it.toString())}") }
                if (pending != null && retry == null) add("Assignment changed. Check the previous record before continuing.")
                retry?.let { add("Unconfirmed record from ${localTime(it.takenAt)}") }
            }.joinToString("\n")
            OutlinedCard(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(name ?: "Medicine unavailable", style = MaterialTheme.typography.titleMedium)
                    Text(details, style = MaterialTheme.typography.bodyMedium)
                    if (assignment.canRecord && person != null && name != null && (pending == null || retry != null)) {
                        val action = if (retry == null) "Review dose" else "Review retry"
                        OutlinedButton(
                            onClick = { onReview(assignment) },
                            enabled = state.canReview(assignment),
                            modifier = Modifier.semantics { contentDescription = "$action for $person, $name" }
                        ) { Text(action) }
                    }
                }
            }
            if (state.asNeededReview == assignment && state.canReview(assignment) && !LocalAppPrivacyShielded.current) {
                val supplies = assignment.stockIds.orEmpty()
                var selected by remember(assignment, retry) { mutableStateOf(retry?.stockId ?: supplies.singleOrNull()) }
                fun label(id: Long): String {
                    val source = state.dashboardData.medications.singleOrNull { it.id == id }
                    val location = state.supplyLocation(id)
                    return listOfNotNull(location ?: "Location unavailable", source?.displayName ?: source?.name).joinToString(" · ")
                }
                AlertDialog(
                    onDismissRequest = { onReview(null) },
                    title = { Text(name.orEmpty()) },
                    text = {
                        Column(Modifier.verticalScroll(rememberScrollState())) {
                            Text(details)
                            if (retry == null && supplies.size > 1) {
                                Text("Choose stock location")
                                supplies.forEach { id ->
                                    TextButton(onClick = { selected = id }) {
                                        Text(if (selected == id) "Selected · ${label(id)}" else label(id))
                                    }
                                }
                            } else selected?.let { Text("Stock · ${label(it)}") }
                        }
                    },
                    confirmButton = {
                        Button(onClick = { onConfirm(selected) }, enabled = supplies.size <= 1 || selected != null) {
                            Text(if (retry == null) "Confirm taken" else "Retry original record")
                        }
                    },
                    dismissButton = { TextButton(onClick = { onReview(null) }) { Text("Cancel") } }
                )
            }
        }
    }
}
