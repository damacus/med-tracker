package io.damacus.medtracker.ui.weight

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.offline.MeasurementComponent
import io.damacus.medtracker.data.offline.MeasurementSync
import io.damacus.medtracker.data.offline.WeightAttributes
import io.damacus.medtracker.data.offline.WeightMutation
import io.damacus.medtracker.data.offline.WeightReading
import io.damacus.medtracker.data.offline.WeightRecordTracking
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.TemporalAdjusters
import java.util.UUID
import java.io.IOException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

enum class WeightStatus { LOADING, READY, DENIED, OFFLINE, ERROR }
enum class WeightPanel { TREND, HISTORY, RECORD }
enum class WeightSaveStatus { NONE, QUEUED, CONFIRMED, REJECTED }

data class WeightState(
    val personId: String? = null,
    val choices: WeightChoices = WeightChoices(),
    val status: WeightStatus = WeightStatus.LOADING,
    val trend: WeightTrend? = null,
    val panel: WeightPanel = WeightPanel.TREND,
    val access: MeasurementSync.Access = MeasurementSync.Access.LOADING,
    val history: List<WeightReading> = emptyList(),
    val saving: Boolean = false,
    val recordError: String? = null,
    val saveStatus: WeightSaveStatus = WeightSaveStatus.NONE
)

enum class WeightEntryUnit(val symbol: String, val wire: String) { KG("kg", "kg"), LB("lb", "[lb_av]") }

class WeightViewModel(
    private val sessions: SessionManager,
    private val trendGateway: WeightTrendGateway,
    private val preferences: WeightPreferences,
    private val records: WeightRecordTracking?,
    private val today: (ZoneId) -> LocalDate = LocalDate::now,
    private val zone: () -> ZoneId = ZoneId::systemDefault
) : ViewModel() {
    private val _state = MutableStateFlow(WeightState())
    val state = _state.asStateFlow()
    private var activeSession: AppSession? = null
    private var profileZone: ZoneId? = null
    private var generation = 0L
    private var trendJob: Job? = null
    private var draftId: String? = null
    private var submittedIds = emptySet<String>()
    private val sessionObservation = sessions.observeSession { hide() }

    init {
        if (records != null) {
            viewModelScope.launch {
                combine(records.access, records.history, records.receipt) { _, _, _ -> Unit }
                    .collect { receiveRecords(records) }
            }
            viewModelScope.launch {
                records.queueChanges.collect { onQueueChange(records) }
            }
        }
    }

    @Synchronized
    fun show(
        personId: String,
        expectedRevision: String = sessions.sessionState.value.revision,
        expectedOwner: SessionOwner? = sessions.sessionState.value.owner
    ) {
        val session = sessions.sessionState.value
        val owner = session.owner
        if (session.revision != expectedRevision || owner != expectedOwner) return
        if (!session.isLoggedIn || owner == null) {
            hide()
            return
        }
        if (activeSession?.revision == session.revision && state.value.personId == personId) return
        hide()
        activeSession = session
        _state.value = WeightState(personId, preferences.read(owner, personId))
        loadTrend()
        records?.let(::onQueueChange)
    }

    @Synchronized
    fun hide() {
        invalidateTrend()
        activeSession = null
        profileZone = null
        draftId = null
        submittedIds = emptySet()
        _state.value = WeightState()
        records?.clearPerson()
    }

    @Synchronized
    fun choose(choices: WeightChoices) {
        val owner = activeSession?.owner ?: return
        val person = state.value.personId ?: return
        if (state.value.choices == choices || !isCurrent()) return
        draftId = null
        if (submittedIds.isEmpty()) records?.clearPerson()
        preferences.write(owner, person, choices)
        _state.value = WeightState(person, choices, saveStatus = state.value.saveStatus)
        loadTrend()
    }

    @Synchronized
    fun retry() {
        if (!isCurrent()) return
        if (state.value.panel == WeightPanel.TREND) {
            profileZone = null
            if (submittedIds.isNotEmpty()) records?.refresh()
            loadTrend()
        } else records?.refresh()
    }

    @Synchronized
    fun openHistory() = openRecords(WeightPanel.HISTORY)

    @Synchronized
    fun openRecord() = openRecords(WeightPanel.RECORD)

    @Synchronized
    fun returnToTrend() {
        if (!isCurrent()) return
        draftId = null
        if (submittedIds.isEmpty()) records?.clearPerson()
        else records?.selectPerson(state.value.personId ?: return, includeHistory = false)
        val current = state.value
        _state.value = WeightState(current.personId, current.choices, saveStatus = current.saveStatus)
        loadTrend()
        records?.let(::onQueueChange)
    }

    @Synchronized
    fun save(value: String, unit: WeightEntryUnit, day: String, time: String, note: String) {
        val current = state.value
        val person = current.personId ?: return
        val id = draftId ?: return
        val tracking = records ?: return
        if (!isCurrent() || current.panel != WeightPanel.RECORD || current.saving ||
            current.access != MeasurementSync.Access.WRITABLE || tracking.access.value != MeasurementSync.Access.WRITABLE
        ) return
        val timeZone = zone()
        val attributes = entryAttributes(value, unit, day, time, note, timeZone)
        if (attributes == null) {
            val local = runCatching { LocalDateTime.parse("${day}T$time") }.getOrNull()
            val message = if (local != null && timeZone.rules.getValidOffsets(local).size != 1) {
                "That local time skips or repeats when the clocks change. Choose a different time."
            } else "Enter a positive weight with up to two decimal places and a valid date and time."
            _state.value = current.copy(recordError = message)
            return
        }
        _state.value = current.copy(saving = true, recordError = null)
        val writeGeneration = generation
        viewModelScope.launch {
            if (!currentGeneration(writeGeneration)) return@launch
            val queued = try {
                tracking.enqueue(person, WeightMutation.Create(id, attributes))
            } catch (_: IOException) {
                false
            }
            finishSave(writeGeneration, id, queued)
        }
    }

    private fun openRecords(panel: WeightPanel) {
        val current = state.value
        val person = current.personId ?: return
        val tracking = records ?: return
        if (!isCurrent() || current.status != WeightStatus.READY || current.panel != WeightPanel.TREND ||
            (panel == WeightPanel.RECORD && submittedIds.isNotEmpty())
        ) return
        invalidateTrend()
        draftId = if (panel == WeightPanel.RECORD) UUID.randomUUID().toString() else null
        _state.value = WeightState(person, current.choices, current.status, panel = panel, saveStatus = current.saveStatus)
        if (!tracking.selectPerson(person, includeHistory = panel == WeightPanel.HISTORY)) {
            _state.value = state.value.copy(access = MeasurementSync.Access.DENIED)
        }
    }

    private fun loadTrend() {
        val session = activeSession ?: return
        val current = state.value
        val person = current.personId ?: return
        invalidateTrend()
        val requestGeneration = generation
        _state.value = current.copy(status = WeightStatus.LOADING, trend = null)
        val cachedZone = profileZone
        trendJob = viewModelScope.launch {
            val accountZone = cachedZone ?: when (val result = trendGateway.accountZone(session)) {
                is ApiResult.Success -> {
                    if (!cacheProfileZone(requestGeneration, result.data)) return@launch
                    result.data
                }
                is ApiResult.Error -> {
                    finishTrend(requestGeneration, result)
                    return@launch
                }
                is ApiResult.NetworkError -> {
                    finishTrend(requestGeneration, result)
                    return@launch
                }
            }
            if (!currentGeneration(requestGeneration)) return@launch
            val last = today(accountZone)
            val from = if (current.choices.period == WeightPeriod.ROLLING) last.minusDays(13)
                else last.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)).minusWeeks(3)
            val query = WeightQuery(person, from, last.plusDays(1), current.choices)
            finishTrend(requestGeneration, trendGateway.load(session, query))
        }
    }

    private fun invalidateTrend() {
        generation++
        trendJob?.cancel()
        trendJob = null
    }

    private fun isCurrent() = activeSession?.revision == sessions.sessionState.value.revision &&
        activeSession?.owner == sessions.sessionState.value.owner

    @Synchronized
    private fun currentGeneration(expected: Long) = generation == expected && isCurrent()

    @Synchronized
    private fun cacheProfileZone(expected: Long, confirmed: ZoneId): Boolean {
        if (!currentGeneration(expected)) return false
        profileZone = confirmed
        return true
    }

    @Synchronized
    private fun finishTrend(expected: Long, result: ApiResult<WeightTrend>) {
        if (generation != expected || !isCurrent()) return
        val current = state.value
        _state.value = when (result) {
            is ApiResult.Success -> current.copy(trend = result.data, status = WeightStatus.READY)
            is ApiResult.NetworkError -> current.copy(status = WeightStatus.OFFLINE)
            is ApiResult.Error -> {
                val status = if (result.statusCode in setOf(401, 403, 404)) WeightStatus.DENIED else WeightStatus.ERROR
                if (status == WeightStatus.DENIED) {
                    records?.clearPerson()
                    submittedIds = emptySet()
                }
                current.copy(status = status, saveStatus = if (status == WeightStatus.DENIED) WeightSaveStatus.NONE else current.saveStatus)
            }
        }
        if (result is ApiResult.Success) records?.let(::onQueueChange)
    }

    @Synchronized
    private fun finishSave(expected: Long, id: String, queued: Boolean) {
        if (generation != expected || !isCurrent()) return
        if (!queued) {
            _state.value = state.value.copy(saving = false, recordError = "Weight could not be queued. Try again.")
            return
        }
        val receipt = records?.receipt?.value
        val status = if (receipt?.queueId == id) receipt.status() else WeightSaveStatus.QUEUED
        if (status == WeightSaveStatus.QUEUED) submittedIds = setOf(id)
        draftId = null
        val current = state.value
        _state.value = WeightState(current.personId, current.choices, saveStatus = status)
        if (submittedIds.isEmpty()) records?.clearPerson()
        loadTrend()
    }

    @Synchronized
    private fun onQueueChange(tracking: WeightRecordTracking) {
        val current = state.value
        val person = current.personId ?: return
        if (!isCurrent() || current.panel != WeightPanel.TREND || current.status == WeightStatus.DENIED ||
            submittedIds.isNotEmpty()
        ) return
        val pending = tracking.pendingIds(person)
        if (pending.isEmpty()) return
        submittedIds = pending
        _state.value = current.copy(saveStatus = WeightSaveStatus.QUEUED)
        if (!tracking.selectPerson(person, includeHistory = false)) {
            submittedIds = emptySet()
            _state.value = current.copy(saveStatus = WeightSaveStatus.NONE)
        }
    }

    @Synchronized
    private fun receiveRecords(tracking: WeightRecordTracking) {
        if (!isCurrent()) return
        val access = tracking.access.value
        val receipt = tracking.receipt.value
        val current = state.value
        if (submittedIds.isNotEmpty()) {
            if (access == MeasurementSync.Access.DENIED) {
                submittedIds = emptySet()
                invalidateTrend()
                _state.value = WeightState(current.personId, current.choices, WeightStatus.DENIED,
                    saveStatus = WeightSaveStatus.REJECTED)
                tracking.clearPerson()
                return
            }
            if (access == MeasurementSync.Access.READ_ONLY) {
                submittedIds = emptySet()
                _state.value = current.copy(saveStatus = WeightSaveStatus.REJECTED)
                if (current.panel == WeightPanel.TREND) tracking.clearPerson()
            } else if (receipt != null && receipt.queueId in submittedIds) {
                submittedIds = tracking.pendingIds(current.personId ?: return)
                if (submittedIds.isEmpty()) {
                    _state.value = current.copy(saveStatus = receipt.status())
                    if (current.panel == WeightPanel.TREND) {
                        tracking.clearPerson()
                        if (receipt.applied) loadTrend()
                    }
                }
            }
        }
        if (current.panel == WeightPanel.TREND) {
            return
        }
        val shown = if (current.panel == WeightPanel.HISTORY &&
            access in setOf(MeasurementSync.Access.READ_ONLY, MeasurementSync.Access.WRITABLE)
        ) tracking.history.value.filter { it.personId == current.personId } else emptyList()
        _state.value = state.value.copy(access = access, history = shown)
    }

    override fun onCleared() {
        sessionObservation.close()
        hide()
    }
}

private fun MeasurementSync.Receipt.status() =
    if (applied) WeightSaveStatus.CONFIRMED else WeightSaveStatus.REJECTED

private val weightNumber = Regex("[0-9]{1,16}(\\.[0-9]{1,2})?")
private val weightTime = Regex("[0-9]{2}:[0-9]{2}")

internal fun entryAttributes(value: String, unit: WeightEntryUnit, day: String, time: String, note: String, zone: ZoneId): WeightAttributes? {
    val amount = buildString {
        value.trim().codePoints().forEach { character ->
            val digit = Character.digit(character, 10)
            when {
                digit >= 0 -> append(digit)
                character == ','.code || character == '٫'.code -> append('.')
                else -> appendCodePoint(character)
            }
        }
    }
    if (!amount.matches(weightNumber) || amount.count { it != '.' } > 16 ||
        amount.toBigDecimal().signum() <= 0 || !time.matches(weightTime) ||
        note.codePointCount(0, note.length) > 1000 || '\u0000' in note
    ) return null
    val timestamp = runCatching {
        val date = LocalDate.parse(day)
        require(date.year in 1..9999)
        val local = LocalDateTime.parse("${date}T$time")
        val offsets = zone.rules.getValidOffsets(local)
        require(offsets.size == 1)
        local.atOffset(offsets.single()).withNano(0).format(DateTimeFormatter.ISO_OFFSET_DATE_TIME)
    }.getOrNull() ?: return null
    return WeightAttributes(timestamp, zone.id, listOf(MeasurementComponent("mass", amount, unit.wire)), note.trim().ifEmpty { null })
}
