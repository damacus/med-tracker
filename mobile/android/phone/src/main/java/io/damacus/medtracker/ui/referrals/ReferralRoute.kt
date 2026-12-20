package io.damacus.medtracker.ui.referrals

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.PersonalReferrals
import io.medtracker.client.apis.ReferralsApi.SectionListPersonalReferrals as Section
import io.medtracker.client.models.PersonalReferral
import io.medtracker.client.models.PersonalReferralEvidence
import io.medtracker.client.models.PersonalReferralEvidenceUpdate
import io.medtracker.client.models.PersonalReferralInput
import io.medtracker.client.models.PersonalReferralSummary
import io.medtracker.client.models.ReferralStatus
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.util.Locale
import java.util.UUID
import kotlinx.coroutines.launch

private enum class Page { List, Detail, Form }

private class Read(val section: Section, val id: UUID?, val after: UUID?)

private class Journey(private val api: PersonalReferrals) {
    var page by mutableStateOf(Page.List)
    var section by mutableStateOf(Section.waiting)
    var rows by mutableStateOf(emptyList<PersonalReferralSummary>())
    var cursor by mutableStateOf<UUID?>(null)
    var detail by mutableStateOf<PersonalReferral?>(null)
    var selected by mutableStateOf<UUID?>(null)
    var pending by mutableStateOf<Read?>(null)
    private var saving by mutableStateOf(false)
    val busy get() = saving || pending != null
    var error by mutableStateOf<String?>(null)
    var denied by mutableStateOf(false)
        private set

    private fun clearList(target: Section) {
        denied = false
        section = target
        selected = null
        detail = null
        page = Page.List
        rows = emptyList()
        cursor = null
        error = null
    }

    fun showList(target: Section) {
        clearList(target)
        pending = Read(section, null, null)
    }

    fun open(id: UUID) {
        page = Page.Detail
        selected = id
        detail = null
        error = null
        pending = Read(section, id, null)
    }

    fun refresh() {
        when (page) {
            Page.List -> showList(section)
            Page.Detail -> open(requireNotNull(selected))
            Page.Form -> Unit
        }
    }

    suspend fun load(read: Read) {
        if (read.id == null) {
            val result = api.list(read.section, read.after)
            if (pending !== read) return
            handle(result) {
                rows = rows + it.data
                cursor = it.meta.nextCursor
            }
        } else {
            val result = api.read(read.id)
            if (pending !== read) return
            handle(result) { detail = it }
        }
        pending = null
    }

    suspend fun save(draft: ReferralDraft) {
        if (busy || page != Page.Form) return
        val id = selected
        saving = true
        error = null
        val result = if (id == null) api.create(PersonalReferralInput(draft.title, draft.evidence()))
            else api.update(id, PersonalReferralEvidenceUpdate(draft.kind, draft.evidence()))
        saving = false
        handle(result) {
            section = when (it.status) {
                ReferralStatus.discussed, ReferralStatus.attended, ReferralStatus.closed -> Section.history
                else -> Section.waiting
            }
            selected = it.id
            page = Page.Detail
            detail = it
        }
    }

    private fun <T> handle(result: ApiResult<T>, success: (T) -> Unit) {
        when (result) {
            is ApiResult.Success -> success(result.data)
            is ApiResult.Error -> when (result.statusCode) {
                401, 403, 404 -> {
                    clearList(Section.waiting)
                    denied = true
                    error = "Referrals are unavailable."
                }
                422 -> error = "Check the details and status before saving."
                else -> error = failureMessage()
            }
            is ApiResult.NetworkError -> error = failureMessage()
        }
    }

    private fun failureMessage() = if (page == Page.Form)
        "Save could not be confirmed. Check your referrals before trying again."
    else "Could not load referrals. Check your connection."
}

@Composable
internal fun ReferralRoute(
    person: String,
    api: PersonalReferrals,
    refresh: Int,
    drawerOpen: Boolean,
    onExit: () -> Unit
) {
    val state = remember(api) { Journey(api) }
    val scope = rememberCoroutineScope()
    val history = state.section == Section.history
    val listLabel = if (history) "Past referrals" else "Things I’m waiting for"
    val parent = when (state.page) {
        Page.List -> if (history) "Things I’m waiting for" else "Health"
        Page.Detail -> listLabel
        Page.Form -> if (state.selected == null) listLabel else "Referral details"
    }
    fun back() {
        if (state.busy && state.page == Page.Form) return
        state.error = null
        when {
            state.page == Page.Form && state.selected != null -> state.page = Page.Detail
            state.page != Page.List -> state.showList(state.section)
            history -> state.showList(Section.waiting)
            else -> onExit()
        }
    }
    BackHandler(enabled = !drawerOpen) { back() }
    LaunchedEffect(refresh) { state.refresh() }
    val read = state.pending
    LaunchedEffect(read) { if (read != null) state.load(read) }
    Column(Modifier.fillMaxSize()) {
        TextButton(onClick = { back() }, enabled = !(state.busy && state.page == Page.Form)) {
            Text("Back to $parent")
        }
        Text(person, Modifier.padding(horizontal = 20.dp), style = MaterialTheme.typography.titleMedium)
        key(state.page, state.section) {
            when (state.page) {
                Page.Form -> ReferralForm(state.detail, state.busy, state.error) { draft ->
                    scope.launch { state.save(draft) }
                }
                else -> LazyColumn(
                    Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(20.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    if (state.page == Page.List) {
                        item { Heading(listLabel) }
                        if (!history && !state.denied) {
                            item {
                                Button(onClick = { state.page = Page.Form }, enabled = !state.busy) {
                                    Text("Add referral")
                                }
                            }
                            item {
                                TextButton(onClick = { state.showList(Section.history) }) { Text("Past referrals") }
                            }
                        }
                        if (!state.busy && state.rows.isEmpty() && state.error == null) {
                            item { Text(if (history) "No past referrals." else "No current referrals.") }
                        }
                        items(state.rows, key = { it.id }) { row ->
                            Card(
                                onClick = { state.open(row.id) },
                                enabled = !state.busy,
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Column(Modifier.padding(16.dp)) {
                                    Text(row.title, style = MaterialTheme.typography.titleMedium)
                                    Text(row.status.value.label())
                                }
                            }
                        }
                        if (state.cursor != null && state.error == null) {
                            item {
                                TextButton(onClick = { state.pending = Read(state.section, null, state.cursor) }, enabled = !state.busy) {
                                    Text("Show more referrals")
                                }
                            }
                        }
                    } else {
                        state.detail?.let { record ->
                            item { Heading(record.title) }
                            item { Text("Current status: ${record.status.value.label()}") }
                            item {
                                Button(onClick = { state.page = Page.Form }) { Text("Record update") }
                            }
                            item { Heading("Evidence history") }
                            items(record.evidence, key = { it.id }) { Evidence(it) }
                        }
                    }
                    if (state.busy) item { Text("Loading…") }
                    state.error?.let {
                        item { Problem(it) }
                        item { TextButton(onClick = { state.refresh() }) { Text("Retry") } }
                    }
                }
            }
        }
    }
}

@Composable
private fun Evidence(entry: PersonalReferralEvidence) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("${entry.kind.value.label()} · ${entry.status.value.label()}", style = MaterialTheme.typography.titleMedium)
            Text(eventDateLabel(entry.eventDate))
            Text("Source: ${entry.source}")
            entry.factualUpdate?.let { Text("Factual update: $it") }
            entry.expectedWindow?.let { Text("Expected window: $it") }
            entry.closureReason?.let { Text("Reason: ${it.value.label()}") }
            entry.closureWording?.let { Text("Closure wording: $it") }
            entry.privateNotes?.let { Text("Private notes: $it") }
            Text("Recorded by ${entry.recordedBy.name ?: "Unknown"} · ${entry.recordedAt.format(recordedTime)}",
                style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
internal fun Problem(message: String) {
    Text(message, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, color = MaterialTheme.colorScheme.error)
}

private val recordedTime = DateTimeFormatter.ofPattern("d MMM uuuu, HH:mm xxx", Locale.UK)
private val eventMonth = DateTimeFormatter.ofPattern("MMMM uuuu", Locale.UK)
private val eventDay = DateTimeFormatter.ofPattern("d MMMM uuuu", Locale.UK)

private fun eventDateLabel(value: String?): String = try {
    when {
        value == null -> "Date unknown"
        value.length == 7 -> YearMonth.parse(value).format(eventMonth)
        else -> LocalDate.parse(value).format(eventDay)
    }
} catch (_: DateTimeParseException) {
    value.orEmpty()
}

internal fun String.label() = if (this == "unknown_default_open_api") "Unknown"
    else replace('_', ' ').replaceFirstChar { it.uppercase() }
