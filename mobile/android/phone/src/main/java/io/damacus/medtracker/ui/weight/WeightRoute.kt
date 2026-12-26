package io.damacus.medtracker.ui.weight

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.auth.LocalAppPrivacyShielded
import io.damacus.medtracker.auth.LocalRetainAppLockDrafts
import io.damacus.medtracker.data.offline.MeasurementSync

@Composable
internal fun WeightRoute(
    revision: String,
    owner: SessionOwner?,
    people: List<PersonDto>,
    initialPerson: Long?,
    online: Boolean,
    model: WeightViewModel
) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val available = people.filter { it.portableId != null }
    var picked by remember(revision, owner) { mutableStateOf<String?>(null) }
    val person = when {
        picked != null -> available.find { it.portableId == picked }
        initialPerson != null -> available.find { it.id == initialPerson }
        else -> available.firstOrNull()
    }
    val id = person?.portableId
    val shielded = LocalAppPrivacyShielded.current
    val retainDrafts = LocalRetainAppLockDrafts.current
    var entry by remember(revision, owner, id) { mutableStateOf(WeightEntryInput()) }
    var resumeRecord by remember(revision, owner, id) { mutableStateOf(false) }
    var resumed by remember(lifecycle, revision, owner) { mutableStateOf(lifecycle.currentState == Lifecycle.State.RESUMED) }
    DisposableEffect(lifecycle, revision, owner, id, online, retainDrafts) {
        fun update(active: Boolean) {
            val previous = model.state.value
            if (!active && retainDrafts && previous.panel == WeightPanel.RECORD && !previous.saving &&
                previous.access == MeasurementSync.Access.WRITABLE
            ) resumeRecord = true
            resumed = active
            if (active && online && owner != null && id != null) model.show(id, revision, owner) else model.hide()
        }
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> update(true)
                Lifecycle.Event.ON_PAUSE -> update(false)
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        update(lifecycle.currentState == Lifecycle.State.RESUMED)
        onDispose {
            lifecycle.removeObserver(observer)
            model.hide()
        }
    }
    val state by model.state.collectAsStateWithLifecycle()
    LaunchedEffect(resumeRecord, shielded, resumed, state) {
        if (state.personId != id) return@LaunchedEffect
        if (state.status == WeightStatus.DENIED || state.access == MeasurementSync.Access.DENIED ||
            state.access == MeasurementSync.Access.READ_ONLY
        ) {
            resumeRecord = false
            entry = WeightEntryInput()
            return@LaunchedEffect
        }
        if (!resumeRecord || shielded || !resumed) return@LaunchedEffect
        when {
            state.status == WeightStatus.READY && state.panel == WeightPanel.TREND -> model.openRecord()
            state.panel == WeightPanel.RECORD && state.access == MeasurementSync.Access.WRITABLE -> resumeRecord = false
        }
    }
    val visibleState = when {
        !resumed || owner == null -> WeightState()
        !online -> WeightState(id, status = WeightStatus.OFFLINE)
        state.personId != id -> WeightState(id)
        else -> state
    }
    WeightScreen(
        people = available,
        state = visibleState,
        onPerson = { personId ->
            if (personId != id) {
                model.hide()
                picked = personId
            }
        },
        onChoices = model::choose,
        onRetry = model::retry,
        onHistory = model::openHistory,
        onRecord = {
            resumeRecord = false
            entry = WeightEntryInput()
            model.openRecord()
        },
        onBack = {
            resumeRecord = false
            entry = WeightEntryInput()
            model.returnToTrend()
        },
        onSave = model::save,
        entry = entry
    )
}
