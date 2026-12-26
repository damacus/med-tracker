package io.damacus.medtracker.ui.referrals

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.medtracker.client.models.PersonalReferral
import io.medtracker.client.models.PersonalReferralEvidenceUpdate.Kind
import io.medtracker.client.models.ReferralClosureReason
import io.medtracker.client.models.ReferralStatus
import io.damacus.medtracker.auth.LocalAppPrivacyShielded

@Composable
internal fun ReferralForm(record: PersonalReferral?, busy: Boolean, error: String?, save: (ReferralDraft) -> Unit) {
    var draft by remember { mutableStateOf(ReferralDraft()) }
    var attempted by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Heading(if (record == null) "Add referral" else "Record update")
        if (record == null) {
            Field("What is the referral for?", draft.title, busy) { draft = draft.copy(title = it) }
        } else {
            Text(record.title)
            Text("Current status: ${record.status.value.label()}")
            Choice("Update type", draft.kind, Kind.entries, busy) { draft = draft.copy(kind = it) }
            Text(when (draft.kind) {
                Kind.historical -> "Adds dated evidence without changing the current status."
                Kind.correction -> "Corrects the current status and keeps the original evidence."
                else -> "Records the current status."
            })
        }
        Choice("Status", draft.status, ReferralStatus.entries, busy) { draft = draft.copy(status = it) }
        if (draft.status == ReferralStatus.closed) {
            Choice("Closure reason (optional)", draft.reason, ReferralClosureReason.entries, busy, clear = {
                draft = draft.copy(reason = null)
            }) { draft = draft.copy(reason = it) }
            Field("Closure wording (optional)", draft.wording, busy) { draft = draft.copy(wording = it) }
        }
        Field("Source", draft.source, busy) { draft = draft.copy(source = it) }
        Text("Personal recollection can be a source.")
        Field("Event date", draft.date, busy) { draft = draft.copy(date = it) }
        Text(if (draft.kind == Kind.historical) "YYYY-MM or YYYY-MM-DD"
            else "YYYY-MM or YYYY-MM-DD. Leave blank if unknown.")
        Field("Factual update (optional)", draft.facts, busy) { draft = draft.copy(facts = it) }
        Field("Expected window (optional)", draft.window, busy) { draft = draft.copy(window = it) }
        Field("Private notes (optional)", draft.notes, busy) { draft = draft.copy(notes = it) }
        val problem = draft.problem(record?.status)
        if (attempted && problem != null) Problem(problem) else error?.let { Problem(it) }
        Button(onClick = {
            attempted = true
            if (problem == null) save(draft)
        }, enabled = !busy) {
            Text(if (busy) "Saving…" else if (record == null) "Save referral" else "Save update")
        }
    }
}

@Composable
private fun Field(label: String, value: String, busy: Boolean, change: (String) -> Unit) {
    OutlinedTextField(value, change, Modifier.fillMaxWidth(), enabled = !busy, label = { Text(label) })
}

@Composable
private fun <T : Enum<T>> Choice(
    label: String,
    selected: T?,
    options: List<T>,
    busy: Boolean,
    clear: (() -> Unit)? = null,
    change: (T) -> Unit
) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        OutlinedButton(onClick = { expanded = true }, enabled = !busy) {
            Text("$label: ${selected?.name?.label() ?: "Choose"}")
        }
        if (!LocalAppPrivacyShielded.current) DropdownMenu(expanded, onDismissRequest = { expanded = false }) {
            if (clear != null) {
                DropdownMenuItem(text = { Text("None") }, onClick = { clear(); expanded = false })
            }
            options.filterNot { it.name == "unknown_default_open_api" }.forEach { option ->
                DropdownMenuItem(text = { Text(option.name.label()) }, onClick = {
                    change(option)
                    expanded = false
                })
            }
        }
    }
}
