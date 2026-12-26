package io.damacus.medtracker.ui.measurements

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.data.offline.AndroidWeightTracking
import io.damacus.medtracker.data.offline.MeasurementSync
import io.damacus.medtracker.data.offline.WeightAttributes
import io.damacus.medtracker.data.offline.WeightMutation
import io.damacus.medtracker.data.offline.WeightReading
import kotlinx.coroutines.launch
import java.security.MessageDigest
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.temporal.ChronoUnit
import java.util.UUID
import io.damacus.medtracker.auth.LocalAppPrivacyShielded
import io.damacus.medtracker.auth.LocalRetainAppLockDrafts

private class ReadingPreferences(context: Context, owner: SessionOwner) {
    private val prefs = context.getSharedPreferences("measurement_choices", Context.MODE_PRIVATE)
    private val account = digest("${owner.serverUrl.length}:${owner.serverUrl}:${owner.accountId}")
    fun unit(kind: ReadingKind): Int = prefs.getInt("$account/unit/${kind.wire}", 0).coerceIn(kind.units.indices)
    fun setUnit(kind: ReadingKind, index: Int) = prefs.edit().putInt("$account/unit/${kind.wire}", index).apply()
    fun favourites(): Set<String> = prefs.getStringSet("$account/favourites", emptySet()).orEmpty().toSet()
    fun setFavourites(types: Set<String>) = prefs.edit().putStringSet("$account/favourites", types).apply()
    private fun bmiKey(person: String) = "$account/bmi/${digest(person)}"
    fun hideBmi(person: String) = prefs.getBoolean(bmiKey(person), false)
    fun setHideBmi(person: String, hidden: Boolean) = prefs.edit().putBoolean(bmiKey(person), hidden).apply()

    private fun digest(value: String) = MessageDigest.getInstance("SHA-256").digest(value.toByteArray())
        .joinToString("") { "%02x".format(it) }
}

private data class Entry(
    val id: String,
    val draft: ReadingDraft,
    val original: WeightReading? = null
)

private data class WeightWarning(val attributes: WeightAttributes, val previous: WeightReading?, val another: Boolean)

@Composable
internal fun MeasurementsRoute(
    revision: String,
    owner: SessionOwner?,
    people: List<PersonDto>,
    initialPerson: Long?,
    online: Boolean,
    tracking: AndroidWeightTracking,
    onWeightTrends: () -> Unit
) {
    if (owner == null) return
    val context = LocalContext.current
    val preferences = remember(owner, context) { ReadingPreferences(context, owner) }
    val available = people.filter { it.portableId != null }
    var selected by remember(revision) { mutableStateOf<String?>(null) }
    val person = available.find { it.portableId == selected } ?: available.find { it.id == initialPerson }
        ?: available.firstOrNull()
    val id = person?.portableId
    if (person == null || id == null) {
        Column(Modifier.padding(16.dp)) { Text("No person available for measurements.") }
        return
    }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val retainDrafts = LocalRetainAppLockDrafts.current
    var requiresFreshAccess by remember(revision, id) { mutableStateOf(false) }
    var active by remember(lifecycle, revision, id) { mutableStateOf(false) }
    DisposableEffect(lifecycle, revision, id, tracking) {
        fun update(visible: Boolean) {
            if (!visible && retainDrafts) requiresFreshAccess = true
            active = visible && tracking.selectCatalogue(id)
            if (!visible) tracking.clearPerson()
        }
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> update(true)
                Lifecycle.Event.ON_PAUSE -> update(false)
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        if (lifecycle.currentState == Lifecycle.State.RESUMED && !active) update(true)
        onDispose {
            lifecycle.removeObserver(observer)
            tracking.clearPerson()
        }
    }

    val history by tracking.history.collectAsStateWithLifecycle()
    val access by tracking.access.collectAsStateWithLifecycle()
    val timeZone by tracking.timeZone.collectAsStateWithLifecycle()
    val issue by tracking.issue.collectAsStateWithLifecycle()
    val receipt by tracking.receipt.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var knownZone by remember(revision, id) { mutableStateOf<String?>(null) }
    var confirmed by remember(revision, id) { mutableStateOf(false) }
    var page by remember(revision, id) { mutableStateOf<ReadingKind?>(null) }
    var choiceTime by remember(revision, id) { mutableStateOf<ObservationTime?>(null) }
    var entry by remember(revision, id) { mutableStateOf<Entry?>(null) }
    var deletion by remember(revision, id) { mutableStateOf<WeightReading?>(null) }
    var warning by remember(revision, id) { mutableStateOf<WeightWarning?>(null) }
    var message by remember(revision, id) { mutableStateOf<String?>(null) }
    var pendingId by remember(revision, id) { mutableStateOf<String?>(null) }
    var saving by remember(revision, id) { mutableStateOf(false) }
    var favourites by remember(preferences) { mutableStateOf(preferences.favourites()) }
    var lastAuthority by remember(revision, id) { mutableStateOf<MeasurementSync.Access?>(null) }
    var showWeightFigures by remember(revision, id) { mutableStateOf(false) }
    var hiddenBmi by remember(revision, id) { mutableStateOf(preferences.hideBmi(id)) }
    val readings = if (active && online && access in setOf(MeasurementSync.Access.WRITABLE, MeasurementSync.Access.READ_ONLY)) {
        history.filter { it.personId == id }
    } else emptyList()
    val writable = active && online && access == MeasurementSync.Access.WRITABLE
    val offlineWrite = active && confirmed && access == MeasurementSync.Access.OFFLINE
    val figuresVisible = showWeightFigures && active && online && lastAuthority == access
    val restoredDraftAccess = if (requiresFreshAccess && writable) tracking.canResumeCatalogueDraft(id, entry?.original) else null
    val mayShowDraft = if (requiresFreshAccess) restoredDraftAccess == true else writable || offlineWrite
    val zone = knownZone?.let { runCatching { ZoneId.of(it) }.getOrNull() }

    LaunchedEffect(access, active, online, timeZone) {
        if (!active || !online || access in setOf(MeasurementSync.Access.DENIED, MeasurementSync.Access.UNAVAILABLE)) {
            showWeightFigures = false
        }
        val denied = active && access in setOf(MeasurementSync.Access.DENIED, MeasurementSync.Access.READ_ONLY)
        if (!active || denied || access == MeasurementSync.Access.UNAVAILABLE) {
            confirmed = false
            knownZone = null
            if (!retainDrafts || denied) entry = null
            choiceTime = null
            deletion = null
            warning = null
        }
        if (access in setOf(MeasurementSync.Access.WRITABLE, MeasurementSync.Access.READ_ONLY)) {
            if (lastAuthority != null && lastAuthority != access) showWeightFigures = false
            lastAuthority = access
        }
        if (active && access == MeasurementSync.Access.WRITABLE) confirmed = true
        if (active && access in setOf(MeasurementSync.Access.WRITABLE, MeasurementSync.Access.READ_ONLY)) {
            knownZone = timeZone
        }
    }
    LaunchedEffect(restoredDraftAccess) {
        when (restoredDraftAccess) {
            true -> requiresFreshAccess = false
            false -> {
                entry = null
                message = "This reading changed. Start a new correction."
                requiresFreshAccess = false
            }
            null -> Unit
        }
    }
    LaunchedEffect(receipt, pendingId) {
        if (receipt?.queueId != pendingId || pendingId == null) return@LaunchedEffect
        message = if (receipt?.applied == true) "Reading synced." else "The queued change was refused. The current history was refreshed."
        pendingId = null
    }

    fun save(attributes: WeightAttributes, another: Boolean) {
        val current = entry ?: return
        val original = current.original
        val mutation = if (original == null) WeightMutation.Create(current.id, attributes)
            else WeightMutation.Update(current.id, original.etag, attributes)
        saving = true
        scope.launch {
            try {
                if (tracking.enqueue(id, mutation)) {
                    preferences.setUnit(current.draft.kind, current.draft.unit)
                    if (original == null) pendingId = current.id
                    message = "Reading queued for sync."
                    entry = null
                    if (another) choiceTime = current.draft.observed
                } else {
                    message = "This reading could not be queued. Refresh to check access."
                }
            } finally {
                saving = false
            }
        }
    }

    BackHandler(entry != null || choiceTime != null || page != null) {
        when {
            entry != null -> entry = null
            choiceTime != null -> choiceTime = null
            else -> page = null
        }
    }
    val current = entry
    val choosing = choiceTime
    val historyKind = page
    when {
        current != null && mayShowDraft -> ReadingEditor(
            person.name, current, saving, writable || offlineWrite,
            onChange = { entry = current.copy(draft = it) },
            onSave = { another ->
                current.draft.validate().fold(onSuccess = { attributes ->
                    val previous = weightCheck(attributes, readings, current.original?.portableId)
                    val localWarning = offlineWrite && tracking.offlineWeightCheck(id) { cached ->
                        weightCheck(attributes, cached, current.original?.portableId) != null
                    }
                    if (previous != null || localWarning) warning = WeightWarning(attributes, previous, another)
                    else save(attributes, another)
                }, onFailure = { message = it.message })
            },
            onCancel = {
                entry = null
                message = null
            },
            message = message
        )
        choosing != null && mayShowDraft -> LazyColumn(
            Modifier.fillMaxSize().padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            item { ScreenTitle("Record a reading", person.name) }
            items(ReadingKind.entries) { kind ->
                TextButton(onClick = {
                    message = null
                    entry = Entry(UUID.randomUUID().toString(), ReadingDraft(kind, preferences.unit(kind), choosing))
                    choiceTime = null
                }) { Text(kind.label) }
            }
            item { TextButton(onClick = { choiceTime = null }) { Text("Cancel") } }
        }
        historyKind != null && active -> ReadingHistory(
            kind = historyKind,
            person = person.name,
            readings = readings.filter { it.kind == historyKind.wire },
            showFigures = historyKind != ReadingKind.WEIGHT || figuresVisible,
            onShowWeightFigures = { showWeightFigures = !showWeightFigures },
            writable = writable,
            zone = zone,
            message = message ?: if (!online) "History is available when connected." else null,
            onBack = { page = null; message = null },
            onCorrect = { entry = Entry(it.portableId, ReadingDraft.from(historyKind, it), it); message = null },
            onDelete = { deletion = it; message = null },
            onWeightTrends = onWeightTrends
        )
        else -> MeasurementOverview(
            people = available,
            person = person,
            readings = readings,
            canRecord = (writable || offlineWrite) && zone != null,
            canView = active && online && access in setOf(MeasurementSync.Access.WRITABLE, MeasurementSync.Access.READ_ONLY),
            favourites = favourites,
            bmi = if (hiddenBmi || !figuresVisible) null else latestBmi(readings, person.dateOfBirth),
            showWeightFigures = figuresVisible,
            onShowWeightFigures = { showWeightFigures = !showWeightFigures },
            hiddenBmi = hiddenBmi,
            message = when {
                !active -> null
                issue == MeasurementSync.Issue.CONFLICT -> "This reading changed before your edit was synced. The current history was refreshed."
                issue == MeasurementSync.Issue.REJECTED -> "A queued change was refused. Refresh the reading before trying again."
                access == MeasurementSync.Access.DENIED -> "You do not have access to this person's measurements."
                access == MeasurementSync.Access.UNAVAILABLE -> "Measurements could not be loaded."
                access == MeasurementSync.Access.OFFLINE -> message ?: "Offline. Queued readings sync when you reconnect."
                access == MeasurementSync.Access.LOADING -> message ?: "Checking measurement access…"
                writable && zone == null -> "The household time zone is unavailable. Refresh to try again."
                else -> message
            },
            onPerson = { other ->
                if (other != id) {
                    tracking.clearPerson()
                    selected = other
                }
            },
            onRecord = { zone?.let { choiceTime = ObservationTime.now(it) } },
            onHistory = { page = it; message = null },
            onFavourite = { kind ->
                favourites = if (kind.wire in favourites) favourites - kind.wire else favourites + kind.wire
                preferences.setFavourites(favourites)
            },
            onHideBmi = {
                hiddenBmi = !hiddenBmi
                preferences.setHideBmi(id, hiddenBmi)
            },
            onRetry = tracking::refresh
        )
    }

    warning?.let { check ->
        if (mayShowDraft && !LocalAppPrivacyShielded.current) AlertDialog(
            onDismissRequest = { warning = null },
            title = { Text("Check your reading") },
            text = {
                val entered = check.attributes.components.joinToString(" ") { field ->
                    val unit = when (field.unit) {
                        "[stone_av]" -> "st"
                        "[lb_av]" -> "lb"
                        else -> field.unit
                    }
                    "${field.value} $unit"
                }
                val comparison = if (figuresVisible && check.previous != null) "Your previous reading was ${check.previous.valueLabel()}."
                    else "This differs from your previous reading."
                Text("You entered $entered. $comparison")
            },
            dismissButton = { TextButton(onClick = { warning = null }) { Text("Edit reading") } },
            confirmButton = { Button(onClick = { warning = null; save(check.attributes, check.another) }) { Text("Save anyway") } }
        )
    }
    deletion?.let { target ->
        if (mayShowDraft && !LocalAppPrivacyShielded.current) AlertDialog(
            onDismissRequest = { deletion = null },
            title = { Text("Delete reading?") },
            text = { Text("${person.name} · ${target.valueLabel()} · ${target.localDate}") },
            dismissButton = { TextButton(onClick = { deletion = null }) { Text("Cancel") } },
            confirmButton = {
                Button(enabled = writable || offlineWrite, onClick = {
                    deletion = null
                    scope.launch {
                        val ok = tracking.enqueue(id, WeightMutation.Delete(target.portableId, target.etag))
                        message = if (ok) "Deletion queued for sync." else "Deletion could not be queued. Refresh to check access."
                    }
                }) { Text("Delete reading") }
            }
        )
    }
}

@Composable
private fun ScreenTitle(title: String, person: String) {
    Column(Modifier.padding(vertical = 8.dp)) {
        Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall)
        Text(person, style = MaterialTheme.typography.titleMedium)
    }
}

@Composable
private fun MeasurementOverview(
    people: List<PersonDto>,
    person: PersonDto,
    readings: List<WeightReading>,
    canRecord: Boolean,
    canView: Boolean,
    favourites: Set<String>,
    bmi: BmiReading?,
    showWeightFigures: Boolean,
    onShowWeightFigures: () -> Unit,
    hiddenBmi: Boolean,
    message: String?,
    onPerson: (String) -> Unit,
    onRecord: () -> Unit,
    onHistory: (ReadingKind) -> Unit,
    onFavourite: (ReadingKind) -> Unit,
    onHideBmi: () -> Unit,
    onRetry: () -> Unit
) {
    var search by remember(person.portableId) { mutableStateOf("") }
    val latest = readings.sortedByDescending { OffsetDateTime.parse(it.observedAt).toInstant() }.groupBy { it.kind }
    val kinds = ReadingKind.entries.filter { it.label.contains(search.trim(), ignoreCase = true) }
        .sortedWith(compareByDescending<ReadingKind> { it.wire in favourites }
            .thenByDescending { latest[it.wire]?.firstOrNull()?.let { row -> OffsetDateTime.parse(row.observedAt).toInstant() } })
    LazyColumn(
        Modifier.fillMaxSize().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        item {
            ScreenTitle("Measurements", person.name)
            if (people.size > 1) {
                OptionMenu("Person", person.name, people.map { it.portableId.orEmpty() to it.name }, onPerson)
            }
            Button(onRecord, enabled = canRecord) { Text("Record a reading") }
            if (message != null) {
                Text(message)
                TextButton(onRetry) { Text("Refresh measurements") }
            }
        }
        if (canView) {
            item {
                OutlinedTextField(search, { search = it }, Modifier.fillMaxWidth(), label = { Text("Search measurements") }, singleLine = true)
            }
            if (kinds.isEmpty()) item { Text("No matching measurements.") }
            items(kinds, key = { it.wire }) { kind ->
                val reading = latest[kind.wire]?.firstOrNull()
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(12.dp)) {
                        Text(kind.label, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
                        if (reading == null) Text("No readings")
                        else if (kind == ReadingKind.WEIGHT && !showWeightFigures) Text("Reading recorded · ${reading.localDate}")
                        else Text("${reading.valueLabel()} · ${reading.localDate}")
                        TextButton({ onHistory(kind) }) { Text("${kind.label} history") }
                        if (kind == ReadingKind.WEIGHT && reading != null) WeightDisclosure(showWeightFigures, onShowWeightFigures)
                        val action = if (kind.wire in favourites) "Remove ${kind.label.lowercase()} from favourites"
                            else "Add ${kind.label.lowercase()} to favourites"
                        TextButton({ onFavourite(kind) }) { Text(action) }
                    }
                }
            }
            if (showWeightFigures && (bmi != null || hiddenBmi)) item {
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(12.dp)) {
                        Text("BMI", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
                        if (bmi != null) {
                            Text(bmi.value)
                            Text("Weight: ${bmi.weight.valueLabel()} · ${bmi.weight.localDate}")
                            Text("Height: ${bmi.height.valueLabel()} · ${bmi.height.localDate}")
                            Text("BMI cannot distinguish muscle from fat. It is not suitable during pregnancy or for people with an eating disorder or a condition that affects height.")
                        }
                        TextButton(onHideBmi) { Text(if (hiddenBmi) "Show BMI" else "Hide BMI") }
                    }
                }
            }
        }
    }
}

@Composable
private fun WeightDisclosure(shown: Boolean, onToggle: () -> Unit) {
    TextButton(onToggle) { Text(if (shown) "Hide weight figures" else "Show weight figures") }
}

@Composable
private fun OptionMenu
(label: String, selected: String, options: List<Pair<String, String>>, onSelect: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    androidx.compose.foundation.layout.Box {
        TextButton({ open = true }) { Text("$label: $selected") }
        if (!LocalAppPrivacyShielded.current) DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            options.forEach { (value, text) ->
                DropdownMenuItem(text = { Text(text) }, onClick = {
                    open = false
                    onSelect(value)
                })
            }
        }
    }
}

@Composable
private fun ReadingEditor(
    person: String,
    entry: Entry,
    saving: Boolean,
    allowed: Boolean,
    onChange: (ReadingDraft) -> Unit,
    onSave: (Boolean) -> Unit,
    onCancel: () -> Unit,
    message: String?
) {
    val draft = entry.draft
    val kind = draft.kind
    val observed = draft.observed
    LazyColumn(
        Modifier.fillMaxSize().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        item { ScreenTitle(if (entry.original == null) "Record ${kind.label.lowercase()}" else "Correct ${kind.label.lowercase()}", person) }
        if (kind.units.size > 1) item {
            OptionMenu("Unit", kind.units[draft.unit].label, kind.units.mapIndexed { index, unit -> index.toString() to unit.label }) {
                val chosen = it.toInt()
                if (chosen != draft.unit) onChange(draft.copy(unit = chosen, values = emptyMap()))
            }
        }
        items(kind.units[draft.unit].fields, key = { it.code }) { field ->
            OutlinedTextField(
                value = draft.values[field.code].orEmpty(),
                onValueChange = { onChange(draft.copy(values = draft.values + (field.code to it))) },
                modifier = Modifier.fillMaxWidth(),
                label = { Text(field.label + if (field.optional) " (optional)" else "") },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                singleLine = true
            )
        }
        items(kind.contextFields, key = { it.key }) { field ->
            val value = draft.context[field.key].orEmpty()
            val change: (String) -> Unit = { onChange(draft.copy(context = draft.context + (field.key to it))) }
            if (field.choices.isEmpty()) {
                Column {
                    OutlinedTextField(value, change, Modifier.fillMaxWidth(),
                        label = { Text(field.label + if (!field.required) " (optional)" else "") }, singleLine = true)
                    if (kind == ReadingKind.BODY) OptionMenu("Suggested locations", "Choose", standardBodyLocations.map { it to it }, change)
                }
            } else {
                OptionMenu(field.label, field.choices.find { it.wire == value }?.label ?: "Not specified",
                    listOf("" to "Not specified") + field.choices.map { it.wire to it.label }, change)
            }
        }
        item {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(observed.date, { onChange(draft.copy(observed = observed.copy(date = it, offset = null))) },
                    Modifier.fillMaxWidth(), label = { Text("Observation date (YYYY-MM-DD)") }, singleLine = true)
                OutlinedTextField(observed.time, { onChange(draft.copy(observed = observed.copy(time = it, offset = null))) },
                    Modifier.fillMaxWidth(), label = { Text("Observation time (24-hour)") }, singleLine = true)
                OutlinedTextField(observed.zone, { onChange(draft.copy(observed = observed.copy(zone = it, offset = null))) },
                    Modifier.fillMaxWidth(), label = { Text("Observation time zone") },
                    supportingText = { Text("Named zone, such as Europe/London") }, singleLine = true)
                val offsets = observed.offsets()
                if (offsets.size > 1) OptionMenu("Time offset", observed.offset ?: "Choose", offsets.map { it to it }) {
                    onChange(draft.copy(observed = observed.copy(offset = it)))
                }
                OutlinedTextField(draft.note, { onChange(draft.copy(note = it)) }, Modifier.fillMaxWidth(),
                    label = { Text("Note (optional)") })
                if (message != null) Text(message)
                Button({ onSave(false) }, enabled = allowed && !saving) { Text("Save") }
                if (entry.original == null) TextButton({ onSave(true) }, enabled = allowed && !saving) { Text("Save and record another") }
                TextButton(onCancel, enabled = !saving) { Text("Cancel") }
            }
        }
    }
}

private enum class ReadingPeriod(val label: String) {
    WEEK("7 days"), MONTH("30 days"), QUARTER("90 days"), YEAR("One year"), CUSTOM("Custom dates")
}

@Composable
private fun ReadingHistory(
    kind: ReadingKind,
    person: String,
    readings: List<WeightReading>,
    showFigures: Boolean,
    onShowWeightFigures: () -> Unit,
    writable: Boolean,
    zone: ZoneId?,
    message: String?,
    onBack: () -> Unit,
    onCorrect: (WeightReading) -> Unit,
    onDelete: (WeightReading) -> Unit,
    onWeightTrends: () -> Unit
) {
    val today = if (zone == null) LocalDate.now() else LocalDate.now(zone)
    var period by remember(kind, person) { mutableStateOf(ReadingPeriod.MONTH) }
    var from by remember(kind, person) { mutableStateOf(today.minusDays(29).toString()) }
    var until by remember(kind, person) { mutableStateOf(today.toString()) }
    var group by remember(kind, person) { mutableStateOf<String?>(null) }
    val groups = if (kind in setOf(ReadingKind.BODY, ReadingKind.PAIN, ReadingKind.BLOOD_PRESSURE, ReadingKind.TEMPERATURE)) {
        readings.groupBy { reading ->
            listOfNotNull(reading.context?.get("body_location"), reading.context?.get("side"),
                reading.context?.get("arm"), reading.context?.get("site"))
                .joinToString(" · ") { it.contextLabel() }.ifBlank { "Unspecified" }
        }
    } else emptyMap()
    val selectedGroup = group?.takeIf { it in groups } ?: groups.keys.sorted().firstOrNull()
    val start = when (period) {
        ReadingPeriod.WEEK -> today.minusDays(6)
        ReadingPeriod.MONTH -> today.minusDays(29)
        ReadingPeriod.QUARTER -> today.minusDays(89)
        ReadingPeriod.YEAR -> today.minusYears(1).plusDays(1)
        ReadingPeriod.CUSTOM -> runCatching { LocalDate.parse(from) }.getOrNull()
    }
    val end = if (period == ReadingPeriod.CUSTOM) runCatching { LocalDate.parse(until) }.getOrNull() else today
    val valid = start != null && end != null && start <= end
    val selectedReadings = if (valid && showFigures) {
        (groups[selectedGroup] ?: readings).filter {
            val date = LocalDate.parse(it.localDate)
            date >= requireNotNull(start) && date <= requireNotNull(end)
        }.sortedByDescending { OffsetDateTime.parse(it.observedAt).toInstant() }
    } else emptyList()
    LazyColumn(
        Modifier.fillMaxSize().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        item {
            ScreenTitle("${kind.label} history", person)
            TextButton(onBack) { Text("All measurements") }
            if (kind == ReadingKind.WEIGHT) {
                TextButton(onWeightTrends) { Text("Weight trends") }
                WeightDisclosure(showFigures, onShowWeightFigures)
            }
            if (!showFigures) return@item
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ReadingPeriod.entries.forEach { option ->
                    FilterChip(period == option, onClick = { period = option }, label = { Text(option.label) })
                }
            }
            if (period == ReadingPeriod.CUSTOM) {
                OutlinedTextField(from, { from = it }, Modifier.fillMaxWidth(), label = { Text("From (YYYY-MM-DD)") }, singleLine = true)
                OutlinedTextField(until, { until = it }, Modifier.fillMaxWidth(), label = { Text("Through (YYYY-MM-DD)") }, singleLine = true)
            }
            if (selectedGroup != null && groups.size > 1) {
                OptionMenu("History group", selectedGroup, groups.keys.sorted().map { it to it }) { group = it }
            }
            if (message != null) Text(message)
            if (!valid) Text("Enter a valid start date and end date.")
            else if (selectedReadings.isEmpty()) Text("No readings in this date range.")
            else if (start != null && end != null) HistoryCharts(kind, selectedReadings, start, end)
        }
        items(selectedReadings, key = { it.portableId }) { reading ->
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp)) {
                    Text(reading.valueLabel(), style = MaterialTheme.typography.titleMedium)
                    val timestamp = OffsetDateTime.parse(reading.observedAt)
                    Text("${reading.localDate} · ${timestamp.toLocalTime()} · ${reading.timeZone}")
                    if (!reading.context.isNullOrEmpty()) Text(reading.context.values.joinToString(" · ") { it.contextLabel() })
                    reading.note?.let { Text(it) }
                    Text("Recorded by ${reading.createdBy} · ${reading.createdAt}", style = MaterialTheme.typography.bodySmall)
                    if (reading.version > 1 && reading.updatedAt != reading.createdAt) {
                        Text("Corrected by ${reading.updatedBy} · ${reading.updatedAt}", style = MaterialTheme.typography.bodySmall)
                    }
                    if (writable) {
                        TextButton({ onCorrect(reading) }) { Text("Correct ${reading.valueLabel()} on ${reading.localDate}") }
                        TextButton({ onDelete(reading) }) { Text("Delete ${reading.valueLabel()} on ${reading.localDate}") }
                    }
                }
            }
        }
    }
}

@Composable
private fun HistoryCharts(kind: ReadingKind, readings: List<WeightReading>, from: LocalDate, through: LocalDate) {
    val series = readings.flatMap { row ->
        row.normalisedComponents.mapNotNull { component ->
            component.value.toFloatOrNull()?.takeIf(Float::isFinite)?.let {
                (component.code to component.unit) to (LocalDate.parse(row.localDate) to it)
            }
        }
    }.groupBy({ it.first }, { it.second })
    val color = MaterialTheme.colorScheme.primary
    val span = ChronoUnit.DAYS.between(from, through).coerceAtLeast(1)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("${kind.label} charts", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
        series.forEach { (key, values) ->
            val (code, unit) = key
            val label = when (unit) {
                "mm[Hg]" -> "mmHg"
                "/min" -> "bpm"
                "Cel" -> "°C"
                "1" -> "0–10"
                else -> unit
            }
            val lowest = values.minOf { it.second }
            val highest = values.maxOf { it.second }
            val points = values.asReversed()
            Text("${code.contextLabel()} · $label · $lowest to $highest")
            Canvas(Modifier.fillMaxWidth().height(72.dp)) {
                val inset = 5.dp.toPx()
                val amount = highest - lowest
                val positioned = points.map { (date, value) ->
                    val x = ChronoUnit.DAYS.between(from, date).toFloat() / span.toFloat()
                    val y = if (amount == 0f) .5f else (value - lowest) / amount
                    Offset(inset + x * (size.width - 2 * inset), size.height - inset - y * (size.height - 2 * inset))
                }
                positioned.zipWithNext().forEach { (first, second) -> drawLine(color, first, second, 2.dp.toPx()) }
                positioned.forEach { drawCircle(color, 3.dp.toPx(), it) }
            }
        }
        Text("Readings", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
    }
}
