package io.damacus.medtracker.ui.dashboard

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.DoseOccurrenceDto
import io.damacus.medtracker.data.api.GeneratedMedTrackerApi
import io.damacus.medtracker.data.api.GeneratedMedicationPauseGateway
import io.damacus.medtracker.data.api.MedTrackerApi
import io.damacus.medtracker.data.api.MedicationPauseGateway
import io.damacus.medtracker.data.model.AsNeededMedicine
import io.damacus.medtracker.data.model.DashboardData
import io.damacus.medtracker.data.model.MedicationTakeDto
import io.damacus.medtracker.data.model.RecordDosePayload
import io.damacus.medtracker.data.model.ScheduleDto
import io.damacus.medtracker.data.offline.MutationType
import io.damacus.medtracker.data.offline.OfflineMutation
import io.damacus.medtracker.data.offline.OfflineQueueRepository
import io.damacus.medtracker.notifications.ScheduledReminder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.time.Instant
import java.time.format.DateTimeFormatter
import java.util.UUID

@Serializable
private data class QueuedDoseMutation(
    val clientUuid: String,
    val scheduleId: Long,
    val takenAt: String,
    val doseAmount: Double? = null,
    val doseUnit: String? = null,
    val occurrenceKey: String? = null,
    val etag: String? = null
)

private val offlineJson = Json { ignoreUnknownKeys = true }

@Serializable
data class UnconfirmedTake(
    val assignment: AsNeededMedicine,
    val request: RecordDosePayload
) {
    fun matches(current: AsNeededMedicine): Boolean =
        assignment.key == current.key && assignment.personId == current.personId && assignment.medicationId == current.medicationId &&
            assignment.amount == current.amount && assignment.unit == current.unit
}

data class DashboardUiState(
    val sessionRevision: String? = null,
    val asNeeded: List<AsNeededMedicine> = emptyList(),
    val reminderReview: TodayDose? = null,
    val asNeededReview: AsNeededMedicine? = null,
    val asNeededSubmitting: Boolean = false,
    val uncertainTakes: Map<Long, UnconfirmedTake> = emptyMap(),
    val stockLocations: Map<Long, String> = emptyMap(),
    val pendingUnavailable: Boolean = false,
    val asNeededUnavailable: Boolean = false,
    val isLoading: Boolean = false,
    val widgetEligible: Boolean = false,
    val timelineLoadedAt: Instant? = null,
    val isRefreshing: Boolean = false,
    val takingScheduleId: Long? = null,
    val dashboardData: DashboardData = DashboardData(),
    val doseOccurrencesByScheduleId: Map<Long, DoseOccurrenceDto> = emptyMap(),
    val upcomingDoseOccurrences: List<DoseOccurrenceDto> = emptyList(),
    val failedOccurrenceScheduleIds: Set<Long>? = null,
    val isLoadingAiSuggestions: Boolean = false,
    val aiSuggestionsRequested: Boolean = false,
    val errorMessage: String? = null,
    val actionSuccessMessage: String? = null,
    val pauseController: MedicationPauseController? = null
) {
    val visibleAsNeeded get() = (asNeeded + dashboardData.activeSchedules.mapNotNull {
        it.asNeededAt(Instant.now())
    }).filter {
        dashboardData.selectedPersonId == null || it.personId == dashboardData.selectedPersonId
    }

    fun supplyLocation(id: Long): String? = dashboardData.medications.singleOrNull { it.id == id }
        ?.locationId?.let(stockLocations::get)?.trim()?.takeIf { it.isNotEmpty() }

    fun needsLocations(medicine: AsNeededMedicine): Boolean {
        val ids = medicine.stockIds ?: return false
        return ids.size > 1 && ids.mapNotNull(::supplyLocation).distinct().size != ids.size
    }

    fun canReview(medicine: AsNeededMedicine): Boolean {
        val previous = uncertainTakes[medicine.key]
        val amount = medicine.amount?.toDoubleOrNull() ?: return false
        return !pendingUnavailable && (previous != null || (medicine.stockIds?.isEmpty() != true && !needsLocations(medicine))) &&
            !isLoading && !isRefreshing && !asNeededSubmitting && takingScheduleId == null &&
            medicine in visibleAsNeeded && medicine.canRecord && amount.isFinite() && amount > 0 &&
            !medicine.unit.isNullOrBlank() &&
            dashboardData.people.any { it.id == medicine.personId } &&
            dashboardData.medications.any { it.id == medicine.medicationId } &&
            (previous == null || previous.matches(medicine))
    }

    fun forSession(session: AppSession): DashboardUiState =
        if (sessionRevision == session.revision) this else DashboardUiState(sessionRevision = session.revision)

    val displayScheduleItems: List<TodayDose>
        get() = timeline(Instant.now())
}

class DashboardViewModel(
    private val sessionManager: SessionManager,
    private val apiClient: MedTrackerApi = GeneratedMedTrackerApi(),
    private val pauseGateway: MedicationPauseGateway? = if (apiClient is GeneratedMedTrackerApi) GeneratedMedicationPauseGateway(apiClient) else null,
    private val offlineQueueRepository: OfflineQueueRepository? = null,
    private val pendingStore: PendingTakeStore = PendingTakeStore()
) : ViewModel() {

    private val _uiState = MutableStateFlow(DashboardUiState())
    val uiState: StateFlow<DashboardUiState> = _uiState.asStateFlow()
    private var sessionWork: Job = SupervisorJob(viewModelScope.coroutineContext[Job])
    private var loadJob: Job? = null
    private val sessionObservation: AutoCloseable

    init {
        sessionObservation = sessionManager.observeSession { session ->
            sessionWork.cancel()
            sessionWork = SupervisorJob(viewModelScope.coroutineContext[Job])
            _uiState.value = DashboardUiState(sessionRevision = session.revision)
            if (session.isLoggedIn && session.household != null) {
                if (pauseGateway != null) {
                    val work = sessionWork
                    val controller = MedicationPauseController(session, pauseGateway, CoroutineScope(viewModelScope.coroutineContext + work),
                        { isCurrentSession(session, work) }, {
                            val live = sessionManager.sessionState.value
                            if (live.revision == session.revision) loadDashboardData(live, isRefresh = true)
                        })
                    _uiState.update { it.copy(pauseController = controller) }
                    controller.refresh()
                }
                loadDashboardData(session)
                if (session.owner == null) {
                    val work = sessionWork
                    CoroutineScope(viewModelScope.coroutineContext + work).launch {
                        val ready = sessionManager.sessionState.first {
                            it.revision != session.revision || it.owner != null
                        }
                        if (isCurrentSession(session, work)) loadDashboardData(ready)
                    }
                }
            }
        }
    }

    override fun onCleared() {
        sessionObservation.close()
        sessionWork.cancel()
        super.onCleared()
    }

    fun refresh(sessionRevision: String = sessionManager.sessionState.value.revision) {
        if (sessionRevision != sessionManager.sessionState.value.revision) return
        loadDashboardData(isRefresh = true)
        _uiState.value.pauseController?.refresh()
    }

    fun selectPerson(personId: Long?, sessionRevision: String = sessionManager.sessionState.value.revision) {
        val session = sessionManager.sessionState.value
        if (sessionRevision != session.revision) return
        updateForSession(session, sessionWork) { current ->
            if (personId != null && current.dashboardData.people.none { it.id == personId }) return@updateForSession current
            current.copy(
                asNeededReview = null,
                dashboardData = current.dashboardData.copy(selectedPersonId = personId)
            )
        }
    }

    fun clearMessages(sessionRevision: String = sessionManager.sessionState.value.revision) {
        val session = sessionManager.sessionState.value
        if (sessionRevision != session.revision) return
        updateForSession(session, sessionWork) { it.copy(errorMessage = null, actionSuccessMessage = null) }
    }

    fun reviewAsNeeded(medicine: AsNeededMedicine?, sessionRevision: String) {
        val session = sessionManager.sessionState.value
        if (session.revision != sessionRevision) return
        updateForSession(session, sessionWork) { state ->
            state.copy(asNeededReview = medicine?.takeIf { state.canReview(it) })
        }
    }

    fun confirmAsNeeded(sessionRevision: String, stockId: Long? = null) {
        val session = sessionManager.sessionState.value
        val household = session.household?.id ?: return
        val token = session.accessToken ?: return
        val state = _uiState.value
        val medicine = state.asNeededReview ?: return
        if (session.revision != sessionRevision || state.sessionRevision != sessionRevision || !state.canReview(medicine)) return
        val owner = session.owner ?: return
        val pending = state.uncertainTakes[medicine.key]
        val supply = pending?.request?.stockId ?: medicine.stockIds?.singleOrNull() ?: stockId
        if (pending == null && medicine.stockIds != null && supply !in medicine.stockIds) return
        val request = pending?.request ?: RecordDosePayload(
            UUID.randomUUID().toString(), medicine.sourceType, medicine.id.toString(),
            Instant.now().toString(), medicine.amount?.toDoubleOrNull(), medicine.unit,
            supply, medicine.personId, medicine.medicationId, medicine.amount
        )
        val work = sessionWork
        val submitting = state.copy(
            asNeededReview = null, asNeededSubmitting = true, errorMessage = null, actionSuccessMessage = null
        )
        if (!_uiState.compareAndSet(state, submitting)) return
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            val marker = pending ?: UnconfirmedTake(medicine, request)
            if (!runCatching { pendingStore.reserve(owner, marker) }.getOrDefault(false)) {
                updateForSession(session, work) {
                    it.copy(asNeededSubmitting = false, pendingUnavailable = true,
                        errorMessage = "Could not verify pending records. Refresh before recording.")
                }
                return@launch
            }
            if (!isCurrentSession(session, work)) return@launch
            val result = try {
                apiClient.recordDose(session.serverUrl, token, household, request)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                ApiResult.NetworkError(error)
            }
            if (!isCurrentSession(session, work)) return@launch
            val confirmed = result is ApiResult.Success
            val uncertain = !confirmed && (pending != null || result is ApiResult.NetworkError ||
                (result is ApiResult.Error && (result.statusCode == 408 || (result.statusCode ?: 500) >= 500)))
            val conflict = result is ApiResult.Error && result.statusCode == 409
            val cleared = uncertain || runCatching {
                pendingStore.reconcile(owner, completed = request.clientUuid)
            }.isSuccess
            updateForSession(session, work) { current ->
                current.copy(
                    pendingUnavailable = !cleared || conflict,
                    asNeededSubmitting = false,
                    uncertainTakes = if (uncertain) current.uncertainTakes + (medicine.key to marker)
                        else current.uncertainTakes - medicine.key,
                    actionSuccessMessage = if (confirmed) "As-needed dose recorded" else null,
                    errorMessage = when {
                        confirmed -> null
                        uncertain -> "Recording unconfirmed. Check the dose before retrying."
                        else -> "Dose not recorded. Check access, stock and dose limits."
                    }
                )
            }
            if (confirmed || conflict) loadDashboardData(session, isRefresh = true, doseConflict = conflict)
        }
    }

    fun requestAiSuggestions(sessionRevision: String = sessionManager.sessionState.value.revision) {
        val session = sessionManager.sessionState.value
        if (sessionRevision != session.revision || _uiState.value.sessionRevision != session.revision) return
        val householdId = session.household?.id ?: return
        val token = session.accessToken ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) {
                it.copy(isLoadingAiSuggestions = true, aiSuggestionsRequested = true, errorMessage = null)
            }
            when (val result = apiClient.getAiMedicationSuggestions(session.serverUrl, token, householdId)) {
                is ApiResult.Success -> {
                    val suggestions = result.data?.let { listOf(it) } ?: emptyList()
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoadingAiSuggestions = false,
                            dashboardData = current.dashboardData.copy(aiSuggestions = suggestions)
                        )
                    }
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) {
                        it.copy(isLoadingAiSuggestions = false, errorMessage = result.message)
                    }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) {
                        it.copy(isLoadingAiSuggestions = false, errorMessage = "Network error loading smart insights")
                    }
                }
            }
        }
    }

    private fun accepts(schedule: ScheduleDto, selection: TodayDose?): Boolean {
        val state = _uiState.value
        if (selection == null) return schedule in state.dashboardData.schedules
        return !state.asNeededSubmitting && !state.isRefreshing && !state.isLoading && state.takingScheduleId == null &&
            state.displayScheduleItems.any {
                it.schedule == schedule && it.occurrence == selection.occurrence && it.canUpdate
            }
    }

    fun recordDose(
        schedule: ScheduleDto,
        sessionRevision: String = sessionManager.sessionState.value.revision,
        selection: TodayDose? = null
    ) {
        val scheduleId = schedule.id ?: return
        val session = sessionManager.sessionState.value
        if (sessionRevision != session.revision || _uiState.value.sessionRevision != session.revision) return
        if (!accepts(schedule, selection)) return
        val householdId = session.household?.id ?: return
        val token = session.accessToken ?: return

        val occurrence = selection?.occurrence ?: _uiState.value.doseOccurrencesByScheduleId[scheduleId]
        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(takingScheduleId = scheduleId, errorMessage = null) }

            val nowIso = DateTimeFormatter.ISO_INSTANT.format(Instant.now())
            val clientUuid = UUID.randomUUID().toString()

            if (occurrence != null) {
                val result = apiClient.takeScheduleDoseOccurrence(
                    baseUrl = session.serverUrl,
                    accessToken = token,
                    householdId = householdId,
                    scheduleId = scheduleId,
                    occurrenceKey = occurrence.key,
                    takenAt = nowIso,
                    clientUuid = clientUuid,
                    doseAmount = schedule.doseAmount,
                    etag = occurrence.etag
                )
                if (!isCurrentSession(session, work)) return@launch
                when (result) {
                    is ApiResult.Success -> {
                        val takeRecord = MedicationTakeDto(
                            clientUuid = clientUuid,
                            scheduleId = scheduleId,
                            personId = schedule.personId,
                            medicationId = schedule.medicationId,
                            doseAmount = schedule.doseAmount,
                            doseUnit = schedule.doseUnit,
                            takenAt = nowIso
                        )
                        updateForSession(session, work) { current ->
                            current.copy(
                                takingScheduleId = null,
                                actionSuccessMessage = "Recorded dose successfully",
                                dashboardData = current.dashboardData.copy(
                                    recentTakes = listOf(takeRecord) + current.dashboardData.recentTakes
                                ),
                                doseOccurrencesByScheduleId = current.doseOccurrencesByScheduleId + (scheduleId to result.data),
                                upcomingDoseOccurrences = current.upcomingDoseOccurrences.map {
                                    if (it.key == result.data.key) result.data else it
                                }
                            )
                        }
                    }
                    is ApiResult.Error -> {
                        updateForSession(session, work) {
                            it.copy(takingScheduleId = null, errorMessage = result.message)
                        }
                    }
                    is ApiResult.NetworkError -> {
                        enqueueOfflineDoseOrError(
                            session = session,
                            work = work,
                            householdId = householdId,
                            queued = QueuedDoseMutation(
                                clientUuid = clientUuid,
                                scheduleId = scheduleId,
                                takenAt = nowIso,
                                doseAmount = schedule.doseAmount,
                                doseUnit = schedule.doseUnit,
                                occurrenceKey = occurrence.key,
                                etag = occurrence.etag
                            ),
                            cause = result.cause
                        )
                    }
                }
            } else {
                val request = RecordDosePayload(
                    clientUuid = clientUuid,
                    sourceType = "schedule",
                    sourceId = scheduleId.toString(),
                    takenAt = nowIso,
                    doseAmount = schedule.doseAmount,
                    doseUnit = schedule.doseUnit
                )

                val result = apiClient.recordDose(
                    baseUrl = session.serverUrl,
                    accessToken = token,
                    householdId = householdId,
                    request = request
                )
                if (!isCurrentSession(session, work)) return@launch

                when (result) {
                    is ApiResult.Success -> {
                        updateForSession(session, work) { current ->
                            val updatedTakes = listOf(result.data) + current.dashboardData.recentTakes
                            current.copy(
                                takingScheduleId = null,
                                actionSuccessMessage = "Recorded dose successfully",
                                dashboardData = current.dashboardData.copy(recentTakes = updatedTakes)
                            )
                        }
                    }
                    is ApiResult.Error -> {
                        updateForSession(session, work) {
                            it.copy(takingScheduleId = null, errorMessage = result.message)
                        }
                    }
                    is ApiResult.NetworkError -> {
                        enqueueOfflineDoseOrError(
                            session = session,
                            work = work,
                            householdId = householdId,
                            queued = QueuedDoseMutation(
                                clientUuid = clientUuid,
                                scheduleId = scheduleId,
                                takenAt = nowIso,
                                doseAmount = schedule.doseAmount,
                                doseUnit = schedule.doseUnit
                            ),
                            cause = result.cause
                        )
                    }
                }
            }
        }
    }

    private suspend fun enqueueOfflineDoseOrError(
        session: AppSession,
        work: Job,
        householdId: Long,
        queued: QueuedDoseMutation,
        cause: Throwable
    ) {
        val queue = offlineQueueRepository
        val owner = session.owner
        if (queue == null || owner == null) {
            updateForSession(session, work) {
                it.copy(
                    takingScheduleId = null,
                    errorMessage = "Network error: ${cause.localizedMessage ?: "Unable to record dose"}"
                )
            }
            return
        }
        try {
            queue.enqueue(
                OfflineMutation(
                    id = queued.clientUuid,
                    householdId = householdId,
                    owner = owner,
                    type = MutationType.RECORD_DOSE,
                    payloadJson = offlineJson.encodeToString(queued)
                )
            )
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            updateForSession(session, work) {
                it.copy(
                    takingScheduleId = null,
                    actionSuccessMessage = null,
                    errorMessage = "Could not save this dose offline. Check its status when you reconnect."
                )
            }
            return
        }
        updateForSession(session, work) {
            it.copy(
                takingScheduleId = null,
                actionSuccessMessage = "Saved dose offline; will sync when reconnected"
            )
        }
    }

    fun flushOfflineQueue(sessionRevision: String = sessionManager.sessionState.value.revision) {
        val queue = offlineQueueRepository ?: return
        val session = sessionManager.sessionState.value
        val owner = session.owner ?: return
        if (sessionRevision != session.revision || _uiState.value.sessionRevision != session.revision) return
        val householdId = session.household?.id ?: return
        val token = session.accessToken ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            val flushResult = queue.flushPending(eligible = {
                it.owner == owner && it.householdId == householdId && it.type == MutationType.RECORD_DOSE
            }) { mutation ->
                if (!isCurrentSession(session, work)) {
                    return@flushPending Result.failure(CancellationException("Session changed"))
                }
                val queued = offlineJson.decodeFromString<QueuedDoseMutation>(mutation.payloadJson)
                val apiResult = if (queued.occurrenceKey != null) {
                    apiClient.takeScheduleDoseOccurrence(
                        baseUrl = session.serverUrl,
                        accessToken = token,
                        householdId = householdId,
                        scheduleId = queued.scheduleId,
                        occurrenceKey = queued.occurrenceKey,
                        takenAt = queued.takenAt,
                        clientUuid = queued.clientUuid,
                        doseAmount = queued.doseAmount,
                        etag = queued.etag
                    )
                } else {
                    apiClient.recordDose(
                        baseUrl = session.serverUrl,
                        accessToken = token,
                        householdId = householdId,
                        request = RecordDosePayload(
                            clientUuid = queued.clientUuid,
                            sourceType = "schedule",
                            sourceId = queued.scheduleId.toString(),
                            takenAt = queued.takenAt,
                            doseAmount = queued.doseAmount,
                            doseUnit = queued.doseUnit
                        )
                    )
                }
                when (apiResult) {
                    is ApiResult.Success -> Result.success(Unit)
                    is ApiResult.Error -> Result.failure(IllegalStateException(apiResult.message))
                    is ApiResult.NetworkError -> Result.failure(apiResult.cause)
                }
            }
            if (!isCurrentSession(session, work)) return@launch
            if (flushResult.succeeded > 0) {
                updateForSession(session, work) {
                    it.copy(actionSuccessMessage = "Synced ${flushResult.succeeded} offline dose(s)")
                }
                loadDashboardData(session, isRefresh = true)
            }
        }
    }

    fun recordDoseNotTaken(
        schedule: ScheduleDto,
        reason: String,
        notes: String,
        sessionRevision: String = sessionManager.sessionState.value.revision,
        selection: TodayDose? = null
    ) {
        val scheduleId = schedule.id ?: return
        val session = sessionManager.sessionState.value
        if (sessionRevision != session.revision || _uiState.value.sessionRevision != session.revision) return
        if (!accepts(schedule, selection)) return
        val householdId = session.household?.id ?: return
        val token = session.accessToken ?: return
        val occurrence = selection?.occurrence ?: _uiState.value.doseOccurrencesByScheduleId[scheduleId]
        if (occurrence == null) {
            updateForSession(session, sessionWork) {
                it.copy(errorMessage = "No scheduled dose occurrence available to mark as not taken.")
            }
            return
        }

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(takingScheduleId = scheduleId, errorMessage = null) }
            val result = apiClient.recordScheduleDoseNotTaken(
                baseUrl = session.serverUrl,
                accessToken = token,
                householdId = householdId,
                scheduleId = scheduleId,
                occurrenceKey = occurrence.key,
                reason = reason,
                note = notes
            )
            if (!isCurrentSession(session, work)) return@launch
            when (result) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            takingScheduleId = null,
                            actionSuccessMessage = "Recorded dose as not taken",
                            doseOccurrencesByScheduleId = current.doseOccurrencesByScheduleId + (scheduleId to result.data),
                            upcomingDoseOccurrences = current.upcomingDoseOccurrences.map {
                                if (it.key == result.data.key) result.data else it
                            }
                        )
                    }
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(takingScheduleId = null, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) {
                        it.copy(takingScheduleId = null, errorMessage = "Network error: ${result.cause.localizedMessage ?: "Unable to record outcome"}")
                    }
                }
            }
        }
    }

    fun reopenDose(
        schedule: ScheduleDto,
        sessionRevision: String = sessionManager.sessionState.value.revision,
        selection: TodayDose? = null
    ) {
        val scheduleId = schedule.id ?: return
        val session = sessionManager.sessionState.value
        if (sessionRevision != session.revision || _uiState.value.sessionRevision != session.revision) return
        if (!accepts(schedule, selection)) return
        val householdId = session.household?.id ?: return
        val token = session.accessToken ?: return
        val occurrence = selection?.occurrence ?: _uiState.value.doseOccurrencesByScheduleId[scheduleId]
        val etag = occurrence?.etag
        if (occurrence == null || etag.isNullOrBlank()) {
            updateForSession(session, sessionWork) {
                it.copy(errorMessage = "Unable to reopen dose without a recorded outcome.")
            }
            return
        }

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(takingScheduleId = scheduleId, errorMessage = null) }
            val result = apiClient.reopenScheduleDoseOccurrence(
                baseUrl = session.serverUrl,
                accessToken = token,
                householdId = householdId,
                scheduleId = scheduleId,
                occurrenceKey = occurrence.key,
                etag = etag
            )
            if (!isCurrentSession(session, work)) return@launch
            when (result) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            takingScheduleId = null,
                            actionSuccessMessage = "Reopened dose occurrence",
                            doseOccurrencesByScheduleId = current.doseOccurrencesByScheduleId + (scheduleId to result.data),
                            upcomingDoseOccurrences = current.upcomingDoseOccurrences.map {
                                if (it.key == result.data.key) result.data else it
                            }
                        )
                    }
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(takingScheduleId = null, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) {
                        it.copy(takingScheduleId = null, errorMessage = "Network error: ${result.cause.localizedMessage ?: "Unable to reopen dose"}")
                    }
                }
            }
        }
    }

    fun openToday(revision: String, target: ScheduledReminder?) {
        val session = sessionManager.sessionState.value
        if (revision != session.revision || (target != null && target.owner != session.owner)) return
        loadDashboardData(session, isRefresh = true, target = target)
    }

    fun consumeReminder() = _uiState.update { it.copy(reminderReview = null) }

    private fun loadDashboardData(
        session: AppSession = sessionManager.sessionState.value,
        isRefresh: Boolean = false,
        target: ScheduledReminder? = null,
        doseConflict: Boolean = false
    ) {
        val work = sessionWork
        if (!isCurrentSession(session, work)) return
        val householdId = session.household?.id
        val token = session.accessToken

        if (householdId == null || token.isNullOrBlank()) {
            return
        }

        loadJob?.cancel()
        loadJob = CoroutineScope(viewModelScope.coroutineContext + work).launch {
            val requestJob = coroutineContext[Job]!!
            if (!isCurrentSession(session, requestJob)) return@launch
            if (isRefresh) {
                updateForSession(session, requestJob) { it.copy(isRefreshing = true, reminderReview = null, asNeededReview = null, errorMessage = null) }
            } else {
                updateForSession(session, requestJob) { it.copy(isLoading = true, errorMessage = null) }
            }

            try {
                coroutineScope {
                    val requestedAt = Instant.now()
                    val peopleDeferred = async { apiClient.getPeople(session.serverUrl, token, householdId) }
                    val medsDeferred = async { apiClient.getMedications(session.serverUrl, token, householdId) }
                    val asNeededDeferred = async { apiClient.getAsNeeded(session.serverUrl, token, householdId) }
                    val schedulesDeferred = async { apiClient.getSchedules(session.serverUrl, token, householdId) }
                    val takesDeferred = async { apiClient.getMedicationTakes(session.serverUrl, token, householdId) }
                    val capabilitiesDeferred = async { apiClient.getCapabilities(session.serverUrl) }

                    val peopleRes = peopleDeferred.await()
                    val medsRes = medsDeferred.await()
                    val asNeededRes = asNeededDeferred.await()
                    val schedulesRes = schedulesDeferred.await()
                    val takesRes = takesDeferred.await()
                    val capabilitiesRes = capabilitiesDeferred.await()

                    val errors = mutableListOf<String>()
                    val peopleList = when (peopleRes) {
                        is ApiResult.Success -> peopleRes.data
                        is ApiResult.Error -> { errors.add("People: ${peopleRes.message}"); emptyList() }
                        is ApiResult.NetworkError -> { errors.add("People: Network error"); emptyList() }
                    }

                    val medsList = when (medsRes) {
                        is ApiResult.Success -> medsRes.data
                        is ApiResult.Error -> { errors.add("Medications: ${medsRes.message}"); emptyList() }
                        is ApiResult.NetworkError -> { errors.add("Medications: Network error"); emptyList() }
                    }

                    val schedulesList = when (schedulesRes) {
                        is ApiResult.Success -> schedulesRes.data
                        is ApiResult.Error -> { errors.add("Schedules: ${schedulesRes.message}"); emptyList() }
                        is ApiResult.NetworkError -> { errors.add("Schedules: Network error"); emptyList() }
                    }

                    val takesList = when (takesRes) {
                        is ApiResult.Success -> takesRes.data
                        is ApiResult.Error -> { errors.add("Takes: ${takesRes.message}"); emptyList() }
                        is ApiResult.NetworkError -> { errors.add("Takes: Network error"); emptyList() }
                    }

                    val capabilities = (capabilitiesRes as? ApiResult.Success)?.data
                    val entries = (asNeededRes as? ApiResult.Success)?.data.orEmpty()
                    val locations = if (entries.any { it.stockIds.orEmpty().isNotEmpty() } ||
                        schedulesList.any { it.isPrn && it.stockIds.orEmpty().isNotEmpty() }) {
                        (apiClient.getLocations(session.serverUrl, token, householdId) as? ApiResult.Success)
                            ?.data.orEmpty().mapNotNull { location -> location.id?.let { it to location.name } }.toMap()
                    } else emptyMap()
                    val perScheduleOccurrences = schedulesList
                        .filter { it.active && !it.paused && !it.isPrn && it.id != null }
                        .map { schedule ->
                            val scheduleId = schedule.id!!
                            val localDay = schedule.dayAt(requestedAt)
                            async {
                                val res = apiClient.getScheduleDoseOccurrences(
                                    session.serverUrl,
                                    token,
                                    householdId,
                                    scheduleId,
                                    localDay.toString(),
                                    localDay.plusDays(7).toString()
                                )
                                val rows = when (res) {
                                    is ApiResult.Success -> res.data
                                    is ApiResult.NetworkError -> null
                                    is ApiResult.Error -> if (res.statusCode in setOf(401, 403, 404)) emptyList() else null
                                }
                                Triple(scheduleId, rows, res is ApiResult.Success)
                            }
                        }
                        .awaitAll()

                    val allUpcoming = perScheduleOccurrences.flatMap { it.second.orEmpty() }
                    val failedIds = if (schedulesRes is ApiResult.Success) {
                        perScheduleOccurrences.filter { it.second == null }.map { it.first }.toSet()
                    } else if (schedulesRes is ApiResult.Error && schedulesRes.statusCode in setOf(401, 403, 404)) {
                        emptySet()
                    } else null
                    val days = schedulesList.associate { it.id to it.dayAt(requestedAt).toString() }
                    val occurrencesByScheduleId = perScheduleOccurrences.mapNotNull { (scheduleId, rows) ->
                        val list = rows ?: return@mapNotNull null
                        val todays = list.filter { occ ->
                            occ.windowStartsOn == null || occ.windowStartsOn == days[scheduleId]
                        }
                        val pool = todays.ifEmpty { list }
                        val selected = pool.firstOrNull { it.outcome == "open" && it.due }
                            ?: pool.firstOrNull { it.outcome == "open" }
                            ?: pool.firstOrNull()
                        selected?.let { scheduleId to it }
                    }.toMap()

                    if (doseConflict) errors.add("Recording conflict. Check the latest dose and history before continuing.")
                    val markers = session.owner?.let { owner ->
                        runCatching { pendingStore.reconcile(owner, takesList) }.getOrNull()
                    }
                    if (markers == null) errors.add("Could not verify pending doses. Refresh before recording.")
                    updateForSession(session, requestJob) { current ->
                        current.copy(
                            isLoading = false,
                            isRefreshing = false,
                            errorMessage = if (errors.isNotEmpty()) errors.joinToString("\n") else null,
                            doseOccurrencesByScheduleId = occurrencesByScheduleId,
                            upcomingDoseOccurrences = allUpcoming,
                            timelineLoadedAt = requestedAt,
                            widgetEligible = schedulesRes is ApiResult.Success && peopleRes is ApiResult.Success &&
                                medsRes is ApiResult.Success && perScheduleOccurrences.all { it.third },
                            asNeeded = entries,
                            stockLocations = locations,
                            pendingUnavailable = markers == null,
                            asNeededUnavailable = asNeededRes !is ApiResult.Success,
                            uncertainTakes = markers ?: current.uncertainTakes,
                            failedOccurrenceScheduleIds = failedIds,
                            dashboardData = current.dashboardData.copy(
                                people = peopleList,
                                medications = medsList,
                                schedules = schedulesList,
                                recentTakes = takesList,
                                capabilities = capabilities
                            )
                        ).let { loaded ->
                            if (target == null) loaded else loaded.reviewReminder(target)
                        }
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                updateForSession(session, requestJob) {
                    it.copy(
                        isLoading = false,
                        isRefreshing = false,
                        failedOccurrenceScheduleIds = null,
                        timelineLoadedAt = null,
                        asNeeded = emptyList(),
                        asNeededUnavailable = true,
                        errorMessage = "Unable to refresh the dashboard."
                    )
                }
            }
        }
    }

    private fun isCurrentSession(session: AppSession, work: Job): Boolean =
        work.isActive && sessionManager.sessionState.value.revision == session.revision

    private fun updateForSession(session: AppSession, work: Job, update: (DashboardUiState) -> DashboardUiState) {
        _uiState.update { current ->
            if (isCurrentSession(session, work) && current.sessionRevision == session.revision) update(current) else current
        }
    }

    class Factory(
        private val sessionManager: SessionManager,
        private val offlineQueueRepository: OfflineQueueRepository? = null,
        private val pendingStore: PendingTakeStore
    ) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return DashboardViewModel(sessionManager, offlineQueueRepository = offlineQueueRepository, pendingStore = pendingStore) as T
        }
    }
}
