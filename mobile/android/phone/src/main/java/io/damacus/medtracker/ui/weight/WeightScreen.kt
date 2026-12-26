package io.damacus.medtracker.ui.weight

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DatePickerState
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimeInput
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerState
import androidx.compose.material3.isInputValid
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.LocalSaveableStateRegistry
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.data.offline.MeasurementSync
import java.math.BigDecimal
import java.math.RoundingMode
import java.text.NumberFormat
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.Instant
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import io.damacus.medtracker.auth.LocalAppPrivacyShielded

@Composable
internal fun WeightScreen(
    people: List<PersonDto>,
    state: WeightState,
    onPerson: (String) -> Unit,
    onChoices: (WeightChoices) -> Unit,
    onRetry: () -> Unit,
    onHistory: () -> Unit,
    onRecord: () -> Unit,
    onBack: () -> Unit = {},
    onSave: (String, WeightEntryUnit, String, String, String) -> Unit = { _, _, _, _, _ -> },
    entry: WeightEntryInput = remember(state.personId, state.panel) { WeightEntryInput() }
) {
    val person = people.firstOrNull { it.portableId == state.personId }
    val safeState = if (person == null) WeightState() else state
    val scroll = key(safeState.personId, safeState.panel) { rememberLazyListState() }
    var reveal by remember(state.personId, safeState.choices, safeState.status, safeState.panel, people) { mutableStateOf(false) }
    BackHandler(safeState.panel != WeightPanel.TREND, onBack = onBack)

    LazyColumn(
        modifier = Modifier.fillMaxSize().testTag("weight-screen").padding(horizontal = 16.dp),
        state = scroll,
        verticalArrangement = Arrangement.spacedBy(12.dp),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(vertical = 16.dp)
    ) {
        item {
            Text(
                when (safeState.panel) {
                    WeightPanel.TREND -> "Weight trends"
                    WeightPanel.HISTORY -> "Reading history"
                    WeightPanel.RECORD -> "Record weight"
                },
                style = MaterialTheme.typography.headlineMedium,
                modifier = Modifier.semantics { heading() }
            )
        }

        if (safeState.panel == WeightPanel.TREND) {
            item {
                ChoiceMenu(
                    label = "Person",
                    selectedValue = person?.portableId,
                    options = people.mapNotNull { it.portableId?.let { id -> id to it.name } },
                    placeholder = "Choose a person",
                    onChoice = onPerson
                )
            }
            if (person == null) return@LazyColumn
            item {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        onClick = onRecord,
                        enabled = safeState.status == WeightStatus.READY && safeState.saveStatus != WeightSaveStatus.QUEUED,
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("Record weight")
                    }
                    OutlinedButton(
                        modifier = Modifier.weight(1f),
                        colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface),
                        onClick = {
                            if (safeState.choices.display == WeightDisplay.READINGS) onHistory() else reveal = true
                        },
                        enabled = safeState.status == WeightStatus.READY
                    ) { Text("Reading history") }
                }
            }
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Box(Modifier.weight(1f)) {
                        ChoiceMenu("Display", safeState.choices.display,
                            WeightDisplay.entries.map { it to it.label }) { onChoices(safeState.choices.copy(display = it)) }
                    }
                    Box(Modifier.weight(1f)) {
                        ChoiceMenu("Average", safeState.choices.period,
                            WeightPeriod.entries.map { it to it.label }) { onChoices(safeState.choices.copy(period = it)) }
                    }
                }
            }
            if (safeState.saveStatus != WeightSaveStatus.NONE) item {
                Text(
                    when (safeState.saveStatus) {
                        WeightSaveStatus.QUEUED -> "Weight queued for sync."
                        WeightSaveStatus.CONFIRMED -> "Weight saved."
                        WeightSaveStatus.REJECTED -> "Weight was rejected and did not save."
                        WeightSaveStatus.NONE -> ""
                    }
                )
                if (safeState.saveStatus == WeightSaveStatus.QUEUED) {
                    WeightTextButton("Retry sync", onRetry)
                }
            }
            item {
                when (safeState.status) {
                    WeightStatus.LOADING -> Loading("Loading weight trends")
                    WeightStatus.DENIED -> Failure("You do not have access to weight trends.", onRetry)
                    WeightStatus.OFFLINE -> Failure("Connect to the internet to load weight trends.", onRetry)
                    WeightStatus.ERROR -> Failure("Weight trends could not be loaded.", onRetry)
                    WeightStatus.READY -> safeState.trend?.let { trend ->
                        if (trend.display == safeState.choices.display) TrendDetails(trend)
                    }
                }
            }
        } else {
            item { Text(person?.name.orEmpty(), style = MaterialTheme.typography.titleMedium) }
            when (safeState.access) {
                MeasurementSync.Access.LOADING -> item { Loading("Checking access") }
                MeasurementSync.Access.DENIED -> item { Failure("You do not have access to these readings.", onRetry) }
                MeasurementSync.Access.OFFLINE -> item { Failure("Connect to the internet to check access.", onRetry) }
                MeasurementSync.Access.UNAVAILABLE -> item { Failure("Weight could not be loaded.", onRetry) }
                MeasurementSync.Access.READ_ONLY -> if (safeState.panel == WeightPanel.RECORD) item {
                    Text("You can view weight for this person. Recording requires permission.")
                }
                MeasurementSync.Access.WRITABLE -> if (safeState.panel == WeightPanel.RECORD) item {
                    CompositionLocalProvider(LocalSaveableStateRegistry provides null) {
                        WeightEntryForm(safeState, entry, onSave)
                    }
                }
            }
            if (safeState.panel == WeightPanel.HISTORY && safeState.access in setOf(
                    MeasurementSync.Access.READ_ONLY, MeasurementSync.Access.WRITABLE
                )
            ) {
                if (safeState.history.isEmpty()) item { Text("No readings recorded.") }
                items(safeState.history.asReversed(), key = { it.portableId }) { reading ->
                    val mass = reading.components.firstOrNull { it.code == "mass" }
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            val timeFormatter = localTimeFormatter()
                            val day = runCatching { LocalDate.parse(reading.localDate).label() }.getOrNull()
                            val time = runCatching {
                                OffsetDateTime.parse(reading.observedAt).atZoneSameInstant(ZoneId.of(reading.timeZone))
                                    .format(timeFormatter)
                            }.getOrNull()
                            day?.let { Text(listOfNotNull(it, time).joinToString(" · "), style = MaterialTheme.typography.titleSmall) }
                            mass?.let {
                                it.value.toBigDecimalOrNull()?.let { value ->
                                    Text("${value.massLabel()} ${if (it.unit == WeightEntryUnit.LB.wire) "lb" else "kg"}")
                                }
                            }
                            reading.note?.let { Text(it) }
                        }
                    }
                }
            }
            item { WeightTextButton("Back to weight trends", onBack) }
        }
    }

    if (reveal && !LocalAppPrivacyShielded.current) AlertDialog(
        onDismissRequest = { reveal = false },
        title = { Text("Show individual weight readings?") },
        text = { Text("Reading history shows recorded weights and notes for ${person?.name.orEmpty()}.") },
        confirmButton = { Button(onClick = { reveal = false; onHistory() }) { Text("Show readings") } },
        dismissButton = { WeightTextButton("Cancel") { reveal = false } }
    )
}

@Composable
private fun <T> ChoiceMenu(
    label: String,
    selectedValue: T?,
    options: List<Pair<T, String>>,
    placeholder: String = "",
    onChoice: (T) -> Unit
) {
    var expanded by remember(options) { mutableStateOf(false) }
    val current = options.firstOrNull { it.first == selectedValue }?.second ?: placeholder
    Column {
        Text(label, style = MaterialTheme.typography.labelMedium, modifier = Modifier.clearAndSetSemantics {})
        OutlinedButton(
            onClick = { expanded = true },
            enabled = options.isNotEmpty(),
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 12.dp, vertical = 8.dp),
            modifier = Modifier.fillMaxWidth().semantics { contentDescription = "$label, $current" }
        ) {
            Text(current, modifier = Modifier.weight(1f).clearAndSetSemantics {})
            Icon(Icons.Default.ArrowDropDown, contentDescription = null)
        }
        if (!LocalAppPrivacyShielded.current) DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            options.forEach { (option, name) ->
                DropdownMenuItem(
                    text = { Text(name) },
                    onClick = { expanded = false; onChoice(option) },
                    modifier = Modifier.semantics { selected = option == selectedValue }
                )
            }
        }
    }
}

@Composable
private fun Loading(message: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        CircularProgressIndicator(modifier = Modifier.height(24.dp))
        Text(message)
    }
}

@Composable
private fun Failure(message: String, onRetry: () -> Unit) {
    Column {
        Text(message)
        WeightTextButton("Try again", onRetry)
    }
}

@Composable
private fun WeightTextButton(label: String, onClick: () -> Unit) {
    TextButton(
        onClick = onClick,
        colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.onSurface)
    ) { Text(label) }
}

internal class WeightEntryInput(now: LocalDateTime = LocalDateTime.now(ZoneId.systemDefault())) {
    var amount by mutableStateOf("")
    var unit by mutableStateOf(WeightEntryUnit.KG)
    var day by mutableStateOf(now.toLocalDate())
    var time by mutableStateOf(now.toLocalTime().withSecond(0).withNano(0))
    var note by mutableStateOf("")
}

@Composable
private fun WeightEntryForm(
    state: WeightState,
    entry: WeightEntryInput,
    onSave: (String, WeightEntryUnit, String, String, String) -> Unit
) {
    var picker by remember { mutableStateOf<EntryPicker?>(null) }
    val editable = !state.saving
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        OutlinedTextField(
            value = entry.amount, onValueChange = { entry.amount = it }, label = { Text("Weight") },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
            singleLine = true, enabled = editable, modifier = Modifier.fillMaxWidth()
        )
        ChoiceMenu("Unit", entry.unit, WeightEntryUnit.entries.map { it to it.symbol }) { entry.unit = it }
        ObservationField("Date", entry.day.label(), "Change date", editable) { picker = EntryPicker.DATE }
        ObservationField("Time", entry.time.format(localTimeFormatter()), "Change time", editable) { picker = EntryPicker.TIME }
        OutlinedTextField(
            value = entry.note, onValueChange = { entry.note = it }, label = { Text("Note (optional)") },
            enabled = editable, modifier = Modifier.fillMaxWidth()
        )
        state.recordError?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        Button(onClick = { onSave(entry.amount, entry.unit, entry.day.toString(), entry.time.toString(), entry.note) }, enabled = editable) {
            Text(if (editable) "Save weight" else "Queuing weight")
        }
    }
    when (picker) {
        EntryPicker.DATE -> ObservationDatePicker(entry.day, { picker = null }) { entry.day = it; picker = null }
        EntryPicker.TIME -> ObservationTimePicker(entry.time, { picker = null }) { entry.time = it; picker = null }
        null -> Unit
    }
}

private enum class EntryPicker { DATE, TIME }

@Composable
private fun ObservationField(label: String, value: String, action: String, enabled: Boolean, onEdit: () -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Column {
            Text(label, style = MaterialTheme.typography.labelMedium)
            Text(value, style = MaterialTheme.typography.bodyLarge)
        }
        OutlinedButton(
            onClick = onEdit,
            enabled = enabled,
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface)
        ) { Text(action) }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ObservationDatePicker(day: LocalDate, onDismiss: () -> Unit, onChoice: (LocalDate) -> Unit) {
    val locale = LocalLocale.current.platformLocale
    val selection = remember(day, locale) {
        DatePickerState(locale, initialSelectedDateMillis = day.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli())
    }
    if (!LocalAppPrivacyShielded.current) DatePickerDialog(
        onDismissRequest = onDismiss,
        dismissButton = { WeightTextButton("Cancel", onDismiss) },
        confirmButton = {
            val millis = selection.selectedDateMillis
            Button(enabled = millis != null, onClick = {
                millis?.let { onChoice(Instant.ofEpochMilli(it).atOffset(ZoneOffset.UTC).toLocalDate()) }
            }) { Text("Use date") }
        }
    ) { DatePicker(state = selection) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ObservationTimePicker(time: LocalTime, onDismiss: () -> Unit, onChoice: (LocalTime) -> Unit) {
    val clock24Hour = uses24HourTime()
    val selection = remember(time, clock24Hour) { TimePickerState(time.hour, time.minute, clock24Hour) }
    var keyboard by remember { mutableStateOf(false) }
    if (!LocalAppPrivacyShielded.current) Dialog(onDismissRequest = onDismiss) {
        Card {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Select time", style = MaterialTheme.typography.titleLarge)
                CompositionLocalProvider(LocalSaveableStateRegistry provides null) {
                    if (keyboard) TimeInput(selection) else TimePicker(selection)
                }
                WeightTextButton(if (keyboard) "Use clock" else "Use keyboard") { keyboard = !keyboard }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    WeightTextButton("Cancel", onDismiss)
                    Button(
                        enabled = !keyboard || selection.isInputValid,
                        onClick = {
                            if (!keyboard || selection.isInputValid) {
                                onChoice(LocalTime.of(selection.hour, selection.minute))
                            }
                        }
                    ) { Text("Use time") }
                }
            }
        }
    }
}

private val WeightTrend.display: WeightDisplay get() = when (this) {
    is WeightTrend.Direction -> WeightDisplay.DIRECTION
    is WeightTrend.Averages -> WeightDisplay.AVERAGE
    is WeightTrend.Readings -> WeightDisplay.READINGS
}

private val WeightDisplay.label: String get() = when (this) {
    WeightDisplay.DIRECTION -> "Direction only"
    WeightDisplay.AVERAGE -> "Average only"
    WeightDisplay.READINGS -> "Readings and average"
}

private val WeightPeriod.label: String get() = when (this) {
    WeightPeriod.ROLLING -> "Rolling seven days"
    WeightPeriod.CALENDAR -> "Calendar weeks"
}

private data class ChartPoint(
    val coverage: WeightCoverage,
    val graphValue: BigDecimal?,
    val direction: WeightDirection? = null
)

@Composable
private fun TrendDetails(trend: WeightTrend) {
    val points = remember(trend) {
        when (trend) {
            is WeightTrend.Direction -> trend.points.map { ChartPoint(it.coverage, it.position?.toBigDecimal(), it.direction) }
            is WeightTrend.Averages -> trend.points.map { ChartPoint(it.coverage, it.average) }
            is WeightTrend.Readings -> trend.points.map { ChartPoint(it.coverage, it.average) }
        }
    }
    if (points.isEmpty()) {
        Text("No readings recorded.")
        return
    }
    var index by remember(trend) { mutableIntStateOf(points.lastIndex) }
    val raw = (trend as? WeightTrend.Readings)?.readings.orEmpty()
    val isDirection = trend is WeightTrend.Direction
    val selected = points[index]
    val window = selected.coverage
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val scale = if (isDirection) null else chartScale(points.mapNotNull { it.graphValue })
            if (points.none { it.graphValue != null }) {
                Text(if (points.any { it.coverage.recorded > 0 }) "Not enough readings to show a direction." else "No readings recorded.")
            } else {
                if (!isDirection) Text(if (raw.isEmpty()) "Average weight (kg)" else "Average line · Individual reading dots")
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (scale != null) {
                        Column(Modifier.height(132.dp), verticalArrangement = Arrangement.SpaceBetween) {
                            scale.labels.forEach { Text("${it.massLabel()} kg", style = MaterialTheme.typography.labelSmall) }
                        }
                    }
                    WeightPlot(points, index, isDirection, raw, scale, Modifier.weight(1f))
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(points.first().coverage.end.shortLabel(), style = MaterialTheme.typography.labelSmall)
                    if (points.size > 1) Text(points.last().coverage.end.shortLabel(), style = MaterialTheme.typography.labelSmall)
                }
                if (scale != null && raw.any { it.value < scale.low || it.value > scale.high }) {
                    Text("Triangles mark readings outside the chart scale.", style = MaterialTheme.typography.bodySmall)
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                val colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface)
                OutlinedButton(onClick = { index-- }, enabled = index > 0, colors = colors) { Text("Earlier") }
                OutlinedButton(onClick = { index++ }, enabled = index < points.lastIndex, colors = colors) { Text("Later") }
            }
            Text(dateRange(window.start, window.end), style = MaterialTheme.typography.titleMedium)
            Text("${window.recorded} of ${window.possible} days recorded")
            if (window.partial) Text("Week in progress", style = MaterialTheme.typography.labelMedium)
            if (isDirection) {
                Text(
                    when (selected.direction) {
                        WeightDirection.UP -> "Up from the previous period"
                        WeightDirection.DOWN -> "Down from the previous period"
                        WeightDirection.STEADY -> "Steady from the previous period"
                        null -> "No comparison for this period"
                    }
                )
            } else {
                Text(selected.graphValue?.let { "${it.massLabel()} kg average" } ?: "No average")
            }
            if (trend is WeightTrend.Readings) {
                val shown = raw.filter { it.date in window.start..window.end }
                if (shown.isNotEmpty()) RawReadingList(shown)
            }
        }
    }
}

@Composable
private fun RawReadingList(readings: List<WeightRawPoint>) {
    var expanded by remember(readings) { mutableStateOf(false) }
    WeightTextButton("Show individual readings") { expanded = true }
    if (expanded) {
        if (!LocalAppPrivacyShielded.current) AlertDialog(
            onDismissRequest = { expanded = false },
            title = { Text("Individual readings") },
            text = {
                LazyColumn(Modifier.height(208.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(readings) { reading ->
                        Text("${reading.date.label()} · ${reading.value.massLabel()} kg")
                    }
                }
            },
            confirmButton = { WeightTextButton("Done") { expanded = false } }
        )
    }
}

@Composable
private fun WeightPlot(
    points: List<ChartPoint>,
    selected: Int,
    directions: Boolean,
    raw: List<WeightRawPoint>,
    scale: WeightScale?,
    modifier: Modifier
) {
    val theme = MaterialTheme.colorScheme
    val line = if (theme.surface.luminance() < .5f) theme.onSurface else theme.primary
    val values = points.mapNotNull { it.graphValue }
    val low = scale?.low ?: values.minOrNull() ?: return
    val high = scale?.high ?: values.maxOrNull() ?: return
    val range = high - low
    Canvas(modifier.height(132.dp).clearAndSetSemantics {
        contentDescription = if (directions) "Direction chart. Use Earlier and Later for the dated trend summary."
            else "Weight chart. Use Earlier and Later for the dated average."
    }) {
        val pad = 9.dp.toPx()
        fun x(fraction: Float) = pad + fraction * (size.width - 2 * pad)
        fun xAt(index: Int) = x(if (points.size == 1) .5f else index.toFloat() / points.lastIndex)
        fun y(value: BigDecimal): Float {
            val fraction = if (range.signum() == 0) .5f else (value - low).divide(range, 6, RoundingMode.HALF_UP).toFloat()
            return size.height - pad - fraction * (size.height - 2 * pad)
        }
        for (step in 0..2) {
            val row = pad + step * (size.height - 2 * pad) / 2
            drawLine(theme.outlineVariant, Offset(pad, row), Offset(size.width - pad, row), 1.dp.toPx())
        }
        drawLine(theme.outline, Offset(xAt(selected), pad), Offset(xAt(selected), size.height - pad), 1.dp.toPx())
        points.forEachIndexed { index, point ->
            val value = point.graphValue ?: return@forEachIndexed
            val here = Offset(xAt(index), y(value))
            val previous = points.getOrNull(index - 1)?.graphValue
            if (previous != null && (!directions || point.direction != null)) {
                drawLine(line, Offset(xAt(index - 1), y(previous)), here, 3.dp.toPx())
            }
            drawCircle(line, if (selected == index) 5.dp.toPx() else 3.dp.toPx(), here)
        }
        raw.forEach { reading ->
            val index = points.indexOfFirst { reading.date <= it.coverage.end }.takeIf { it >= 0 } ?: points.lastIndex
            val clamped = reading.value.coerceIn(low, high)
            val point = Offset(xAt(index), y(clamped))
            if (reading.value == clamped) {
                drawCircle(theme.surface, 5.dp.toPx(), point)
                drawCircle(theme.onSurface, 3.dp.toPx(), point)
            } else {
                val edge = 5.dp.toPx()
                val base = if (reading.value > high) point.y + edge else point.y - edge
                val path = androidx.compose.ui.graphics.Path().apply {
                    moveTo(point.x, point.y)
                    lineTo(point.x - edge, base)
                    lineTo(point.x + edge, base)
                    close()
                }
                drawPath(path, theme.onSurface)
            }
        }
    }
}

private data class WeightScale(val low: BigDecimal, val middle: BigDecimal, val high: BigDecimal) {
    val labels get() = listOf(high, middle, low)
}

private fun chartScale(averages: List<BigDecimal>): WeightScale? {
    val least = averages.minOrNull() ?: return null
    val most = averages.maxOrNull() ?: return null
    val middle = ((least + most) / BigDecimal.valueOf(2)).setScale(0, RoundingMode.HALF_UP)
    val radius = (most - middle).max(middle - least).setScale(0, RoundingMode.CEILING) + BigDecimal.ONE
    return WeightScale(middle - radius, middle, middle + radius)
}

private fun BigDecimal.massLabel(): String = NumberFormat.getNumberInstance().apply {
    maximumFractionDigits = 2
    roundingMode = RoundingMode.HALF_UP
}.format(this)

private fun LocalDate.label() = format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM))
@Composable
private fun uses24HourTime() = android.text.format.DateFormat.is24HourFormat(LocalContext.current)

@Composable
private fun localTimeFormatter(): DateTimeFormatter {
    val locale = LocalLocale.current.platformLocale
    val skeleton = if (uses24HourTime()) "Hm" else "hm"
    return remember(locale, skeleton) {
        DateTimeFormatter.ofPattern(android.text.format.DateFormat.getBestDateTimePattern(locale, skeleton), locale)
    }
}

private fun LocalDate.shortLabel() = format(
    DateTimeFormatter.ofPattern(android.text.format.DateFormat.getBestDateTimePattern(java.util.Locale.getDefault(), "MMMd"))
)
private fun dateRange(start: LocalDate, end: LocalDate) = if (start == end) start.label() else "${start.label()} – ${end.label()}"
