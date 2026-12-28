package io.damacus.medtracker.ui.schedule

import io.damacus.medtracker.data.api.ScheduleRevision
import io.medtracker.client.models.DoseSlotTimes
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.GeneratedMedTrackerApi
import io.damacus.medtracker.data.api.MedTrackerApi
import io.damacus.medtracker.data.model.CreateSchedulePayload
import io.damacus.medtracker.data.model.ScheduleDto
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class ScheduleEditor(
    val target: ScheduleDto,
    val personal: Boolean,
    val source: ScheduleRevision? = null,
    val slots: DoseSlotTimes? = null,
    val saving: Boolean = false,
    val failed: Boolean = false,
    val options: List<DoseChoice> = emptyList()
)

data class ScheduleUiState(
    val editor: ScheduleEditor? = null,
    val sessionRevision: String? = null,
    val isLoading: Boolean = false,
    val schedules: List<ScheduleDto> = emptyList(),
    val errorMessage: String? = null,
    val successMessage: String? = null
) {
    fun forSession(session: AppSession): ScheduleUiState =
        if (sessionRevision == session.revision) this else ScheduleUiState(sessionRevision = session.revision)
}

class ScheduleViewModel(
    private val sessionManager: SessionManager,
    private val apiClient: MedTrackerApi = GeneratedMedTrackerApi()
) : ViewModel() {

    private val _uiState = MutableStateFlow(ScheduleUiState())
    val uiState: StateFlow<ScheduleUiState> = _uiState.asStateFlow()
    private var sessionWork: Job = SupervisorJob(viewModelScope.coroutineContext[Job])
    private val sessionObservation: AutoCloseable

    init {
        sessionObservation = sessionManager.observeSession { session ->
            sessionWork.cancel()
            sessionWork = SupervisorJob(viewModelScope.coroutineContext[Job])
            _uiState.value = ScheduleUiState(sessionRevision = session.revision)
            loadSchedules(session)
        }
    }

    override fun onCleared() {
        sessionObservation.close()
        sessionWork.cancel()
        super.onCleared()
    }

    fun openEditor(target: ScheduleDto, personal: Boolean, revision: String?) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val household = session.household?.id ?: return
        val id = target.id ?: return
        val person = target.personId ?: return
        if (session.revision != revision || !target.canManage || _uiState.value.editor?.saving == true) return
        val work = sessionWork
        val pending = ScheduleEditor(target, personal)
        updateForSession(session, work) { it.copy(editor = pending) }
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work) || _uiState.value.editor !== pending) return@launch
            val ready = if (personal) {
                val result = apiClient.readSlots(session.serverUrl, token, household, person)
                (result as? ApiResult.Success)?.let { pending.copy(slots = it.data) }
            } else {
                val result = apiClient.readSchedule(session.serverUrl, token, household, id)
                (result as? ApiResult.Success)?.data?.takeIf {
                    it.schedule.personId.toLong() == person && it.schedule.medicationId.toLong() == target.medicationId &&
                        it.schedule.canManage && it.schedule.scheduleType.value != "unknown_default_open_api"
                }?.let { source ->
                    val choices = if (source.schedule.hasSourceDosageOption == true) {
                        val options = apiClient.dosageOptions(session.serverUrl, token, household, source.schedule.medicationId)
                        (options as? ApiResult.Success)?.data ?: return@let null
                    } else emptyList()
                    pending.copy(source = source, options = choices)
                }
            }
            updateForSession(session, work) {
                if (it.editor !== pending) it else it.copy(editor = ready ?: pending.copy(failed = true))
            }
        }
    }

    fun closeEditor() {
        _uiState.update { if (it.editor?.saving == true) it else it.copy(editor = null) }
    }

    internal fun saveEditor(editor: ScheduleEditor, draft: ScheduleDraft?, times: List<String>, complete: () -> Unit) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val household = session.household?.id ?: return
        val work = sessionWork
        if (_uiState.value.editor !== editor || editor.failed || editor.saving) return
        val saving = editor.copy(saving = true)
        updateForSession(session, work) { if (it.editor === editor) it.copy(editor = saving) else it }
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work) || _uiState.value.editor !== saving) return@launch
            val source = editor.source
            val slots = editor.slots
            val result = when {
                slots != null && validSlotTimes(times) -> apiClient.editSlots(session.serverUrl, token, household,
                    requireNotNull(editor.target.personId), slots.copy(
                        breakfast = times[0], lunch = times[1], teaTime = times[2], bedtime = times[3]))
                source != null && draft != null && draft.error(source.schedule) == null &&
                    (draft.option == null || draft.option in editor.options) ->
                    apiClient.editSchedule(session.serverUrl, token, household, source.schedule.id.toLong(),
                        source.etag, draft.attributes(source.schedule.scheduleConfig))
                else -> null
            }
            updateForSession(session, work) {
                when {
                    it.editor !== saving -> it
                    result is ApiResult.Success -> it.copy(editor = null, schedules = emptyList(),
                        successMessage = if (editor.personal) "Personal times updated" else "Schedule updated")
                    else -> it.copy(editor = editor.copy(failed = true))
                }
            }
            if (isCurrentSession(session, work) && result is ApiResult.Success) {
                loadSchedules(session)
                complete()
            }
        }
    }

    fun clearMessages() {
        _uiState.update { it.copy(errorMessage = null, successMessage = null) }
    }

    fun loadSchedules(session: AppSession = sessionManager.sessionState.value) {
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true) }
            when (val result = apiClient.getSchedules(session.serverUrl, token, householdId)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { it.copy(isLoading = false, schedules = result.data) }
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error loading schedules") }
                }
            }
        }
    }

    fun createSchedule(payload: CreateSchedulePayload, onComplete: () -> Unit) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true) }
            when (val result = apiClient.createSchedule(session.serverUrl, token, householdId, payload)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoading = false,
                            schedules = current.schedules + result.data,
                            successMessage = "Schedule created"
                        )
                    }
                    if (isCurrentSession(session, work)) onComplete()
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error creating schedule") }
                }
            }
        }
    }

    fun togglePauseSchedule(schedule: ScheduleDto) {
        val scheduleId = schedule.id ?: return
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true) }
            val call = if (schedule.paused) {
                apiClient.resumeSchedule(session.serverUrl, token, householdId, scheduleId)
            } else {
                apiClient.pauseSchedule(session.serverUrl, token, householdId, scheduleId)
            }
            when (call) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoading = false,
                            schedules = current.schedules.map { if (it.id == scheduleId) call.data else it },
                            successMessage = if (call.data.paused) "Schedule paused" else "Schedule resumed"
                        )
                    }
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = call.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error updating schedule") }
                }
            }
        }
    }

    private fun isCurrentSession(session: AppSession, work: Job): Boolean =
        work.isActive && sessionManager.sessionState.value.revision == session.revision

    private fun updateForSession(session: AppSession, work: Job, update: (ScheduleUiState) -> ScheduleUiState) {
        _uiState.update { current ->
            if (isCurrentSession(session, work) && current.sessionRevision == session.revision) update(current) else current
        }
    }

    class Factory(private val sessionManager: SessionManager) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return ScheduleViewModel(sessionManager) as T
        }
    }
}
