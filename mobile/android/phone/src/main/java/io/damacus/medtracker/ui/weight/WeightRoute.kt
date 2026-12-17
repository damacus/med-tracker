package io.damacus.medtracker.ui.weight

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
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
    var resumed by remember(lifecycle, revision, owner) { mutableStateOf(lifecycle.currentState == Lifecycle.State.RESUMED) }
    DisposableEffect(lifecycle, revision, owner, id, online) {
        fun update(active: Boolean) {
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
        onRecord = model::openRecord,
        onBack = model::returnToTrend,
        onSave = model::save
    )
}
