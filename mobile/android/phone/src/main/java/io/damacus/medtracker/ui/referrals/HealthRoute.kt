package io.damacus.medtracker.ui.referrals

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.api.PersonalReferrals
import io.damacus.medtracker.data.model.DashboardData

@Composable
internal fun HealthRoute(
    session: AppSession,
    dashboard: DashboardData,
    select: (Long?) -> Unit,
    onMeasurements: () -> Unit,
    onWeight: () -> Unit,
    onExit: () -> Unit,
    referrals: (Long) -> PersonalReferrals,
    loadingPeople: Boolean = false,
    refresh: Int = 0,
    drawerOpen: Boolean = false
) {
    if (!session.isLoggedIn) return
    if (session.owner == null) {
        BackHandler(enabled = !drawerOpen, onBack = onExit)
        Problem("Profile unavailable. Use Refresh to try again.")
        return
    }
    val person = dashboard.selectedPerson
    val ownerId = session.user?.personId
    val colors = MaterialTheme.colorScheme
    val healthColors = if (colors.surface.luminance() < 0.5f) {
        colors.copy(primary = colors.onSurface, onPrimary = colors.surface)
    } else colors
    MaterialTheme(colorScheme = healthColors) {
        key(session.revision, ownerId, person?.id) {
            var open by remember { mutableStateOf(false) }
            if (open && person != null && ownerId != null && person.id == ownerId) {
                ReferralRoute(person.name, remember { referrals(ownerId) }, refresh, drawerOpen) { open = false }
            } else {
                BackHandler(enabled = !drawerOpen, onBack = onExit)
                LazyColumn(
                    Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(20.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    item { Heading("Health") }
                    if (person == null) {
                        item {
                            when {
                                dashboard.people.isNotEmpty() -> Text("Choose a person")
                                loadingPeople -> Text("Loading people…")
                                else -> Problem("No people available. Use Refresh to try again.")
                            }
                        }
                        items(dashboard.people.filter { it.id != null }) {
                            HealthLink(it.name) { select(it.id) }
                        }
                    } else {
                        item {
                            Column {
                                Text(person.name, style = MaterialTheme.typography.titleLarge)
                                TextButton(onClick = { select(null) }) { Text("Change person") }
                            }
                        }
                        if (ownerId == null) {
                            item { Problem("Profile unavailable. Use Refresh to try again.") }
                        } else if (person.id == ownerId) {
                            item { HealthLink("Referrals") { open = true } }
                        }
                        if (person.portableId != null) {
                            item { HealthLink("Measurements", onMeasurements) }
                            item { HealthLink("Weight trends", onWeight) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun HealthLink(text: String, action: () -> Unit) {
    OutlinedButton(onClick = action, modifier = Modifier.fillMaxWidth()) { Text(text) }
}

@Composable
internal fun Heading(text: String) {
    Text(text, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall)
}
