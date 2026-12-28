package io.damacus.medtracker.ui.schedule

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
internal fun ScheduleEditDialog(
    editor: ScheduleEditor, title: String, onClose: () -> Unit, onReload: () -> Unit,
    onSave: (ScheduleDraft?, List<String>) -> Unit
) {
    val original = editor.source?.schedule
    val initial = remember(original) { original?.draft() }
    var draft by remember(initial) { mutableStateOf(initial) }
    val initialTimes = editor.slots?.values().orEmpty()
    var times by remember(initialTimes) { mutableStateOf(initialTimes) }
    var review by remember(editor.source, editor.slots) { mutableStateOf(false) }
    val loaded = original != null || editor.slots != null
    val error = if (editor.personal && !validSlotTimes(times)) "Use HH:mm or leave unused times blank." else draft?.error(original)
    val changed = draft != initial || times != initialTimes
    AlertDialog(
        onDismissRequest = { if (!editor.saving) onClose() },
        title = { Text(when {
            editor.failed -> "Reload before editing"
            review -> "Review changes"
            editor.personal -> "Personal times"
            else -> "Edit schedule"
        }) },
        text = {
            key(review, loaded, editor.failed) {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    when {
                        editor.failed -> Text("Couldn’t confirm the latest settings. Check your connection and access, then reload before trying again.")
                        !loaded -> CircularProgressIndicator()
                        else -> {
                            Text(title, style = MaterialTheme.typography.titleMedium)
                            if (editor.personal) {
                                Text("Times apply to all medicines using these slots. Open doses and reminders can move. Recorded doses stay in history.")
                                namedSlots.forEachIndexed { i, slot ->
                                    if (review) Text("${slot.label} · ${initialTimes[i].ifEmpty { "Unset" }} → ${times[i].ifEmpty { "Unset" }}")
                                    else Field(slot.label, times[i]) { value -> times = times.toMutableList().also { it[i] = value } }
                                }
                            } else if (original != null) {
                                Text(listOfNotNull(original.scheduleType.value.replace('_', ' '), original.originTimeZone).joinToString(" · "))
                                original.scheduleConfig.taperingPlan?.let { Text(it) }
                                if (review) {
                                    Text("Current", style = MaterialTheme.typography.titleSmall)
                                    Text(requireNotNull(initial).review())
                                    Text("After saving", style = MaterialTheme.typography.titleSmall)
                                    Text(requireNotNull(draft).review())
                                } else {
                                    val current = requireNotNull(draft)
                                    if (original.hasSourceDosageOption == true) {
                                        Text("Linked dosage", style = MaterialTheme.typography.titleSmall)
                                        editor.options.forEach { option ->
                                            TextButton(onClick = {
                                                draft = current.copy(option = option, dose = current.dose.copy(
                                                    amount = option.amount, unit = option.unit
                                                ))
                                            }) { Text("${option.label} · ${option.amount} ${option.unit}") }
                                        }
                                    }
                                    ScheduleForm(current) {
                                        draft = it.copy(option = it.option?.takeIf { option -> option.matches(it.dose) })
                                    }
                                }
                            }
                            error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                        }
                    }
                }
            }
        },
        confirmButton = {
            if (editor.failed) Button(onClick = onReload) { Text("Reload") }
            else Button(
                enabled = loaded && changed && error == null && !editor.saving,
                onClick = { if (review) onSave(draft, times) else review = true }
            ) { Text(if (editor.saving) "Saving…" else if (review) "Save" else "Review") }
        },
        dismissButton = {
            TextButton(enabled = !editor.saving, onClick = { if (review && !editor.failed) review = false else onClose() }) {
                Text(if (review && !editor.failed) "Back" else "Cancel")
            }
        }
    )
}

@Composable
private fun Field(label: String, value: String, change: (String) -> Unit) {
    OutlinedTextField(value, change, label = { Text(label) }, modifier = Modifier.fillMaxWidth(), singleLine = true)
}

@Composable
private fun DoseForm(dose: DoseFields, explicit: Boolean, change: (DoseFields) -> Unit) {
    Field("Start · YYYY-MM-DD", dose.start) { change(dose.copy(start = it)) }
    Field("End · YYYY-MM-DD", dose.end) { change(dose.copy(end = it)) }
    Field("Dose", dose.amount) { change(dose.copy(amount = it)) }
    Field("Unit", dose.unit) { change(dose.copy(unit = it)) }
    Field("Daily limit", dose.limit) { change(dose.copy(limit = it)) }
    Field("Minimum hours apart", dose.interval) { change(dose.copy(interval = it)) }
    if (explicit) Field("Times · HH:mm, HH:mm", dose.times) { change(dose.copy(times = it)) }
}

@Composable
private fun ScheduleForm(draft: ScheduleDraft, change: (ScheduleDraft) -> Unit) {
    if (draft.supportsSlots) {
        Text("Use personal times or deselect all to set clock times.")
        namedSlots.chunked(2).forEach { pair ->
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                pair.forEach { slot ->
                    val selected = slot in draft.slots
                    FilterChip(selected, onClick = {
                        change(draft.copy(slots = when {
                            selected -> draft.slots - slot
                            draft.kind == "daily" -> setOf(slot)
                            else -> draft.slots + slot
                        }))
                    }, label = { Text(slot.label) })
                }
            }
        }
    }
    if (draft.kind == "weekly" || draft.kind == "specific_dates") {
        Field(if (draft.kind == "weekly") "Weekdays · Mon, Wed" else "Dates · YYYY-MM-DD, …", draft.days) {
            change(draft.copy(days = it))
        }
    }
    DoseForm(draft.dose, draft.slots.isEmpty()) { change(draft.copy(dose = it)) }
    OutlinedTextField(draft.notes, { change(draft.copy(notes = it)) }, label = { Text("Notes") })
    if (draft.kind == "tapering") {
        draft.steps.forEachIndexed { i, step ->
            Text("Step ${i + 1}", style = MaterialTheme.typography.titleMedium)
            DoseForm(step, true) { value ->
                change(draft.copy(steps = draft.steps.toMutableList().also { it[i] = value }))
            }
            TextButton(onClick = { change(draft.copy(steps = draft.steps.filterIndexed { n, _ -> n != i })) }) {
                Text("Remove step ${i + 1}")
            }
        }
        OutlinedButton(onClick = {
            change(draft.copy(steps = draft.steps + DoseFields("", "", "", draft.dose.unit, "", "", "")))
        }) { Text("Add step") }
    }
}
