package io.damacus.medtracker.ui.medication

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.GeneratedMedTrackerApi
import io.damacus.medtracker.data.api.MedTrackerApi
import io.damacus.medtracker.data.model.CreateMedicationPayload
import io.damacus.medtracker.data.model.MedicationDto
import io.damacus.medtracker.data.model.RecordStockRemovalPayload
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.time.OffsetDateTime

data class MedicationUiState(
    val sessionRevision: String? = null,
    val isLoading: Boolean = false,
    val medications: List<MedicationDto> = emptyList(),
    val searchQuery: String = "",
    val errorMessage: String? = null,
    val successMessage: String? = null
) {
    fun forSession(session: AppSession): MedicationUiState =
        if (sessionRevision == session.revision) this else MedicationUiState(sessionRevision = session.revision)

    val filteredMedications: List<MedicationDto>
        get() = if (searchQuery.isBlank()) {
            medications
        } else {
            val query = searchQuery.trim()
            medications.filter {
                it.displayName?.contains(query, ignoreCase = true) == true ||
                    it.name.contains(query, ignoreCase = true) ||
                    it.category?.contains(query, ignoreCase = true) == true
            }
        }
}

class MedicationViewModel(
    private val sessionManager: SessionManager,
    private val apiClient: MedTrackerApi = GeneratedMedTrackerApi()
) : ViewModel() {

    private val _uiState = MutableStateFlow(MedicationUiState())
    val uiState: StateFlow<MedicationUiState> = _uiState.asStateFlow()
    private var sessionWork: Job = SupervisorJob(viewModelScope.coroutineContext[Job])
    private val sessionObservation: AutoCloseable

    init {
        sessionObservation = sessionManager.observeSession { session ->
            sessionWork.cancel()
            sessionWork = SupervisorJob(viewModelScope.coroutineContext[Job])
            _uiState.value = MedicationUiState(sessionRevision = session.revision)
            loadMedications(session)
        }
    }

    override fun onCleared() {
        sessionObservation.close()
        sessionWork.cancel()
        super.onCleared()
    }

    fun updateSearchQuery(query: String) {
        _uiState.update { it.copy(searchQuery = query) }
    }

    fun clearMessages() {
        _uiState.update { it.copy(errorMessage = null, successMessage = null) }
    }

    fun loadMedications(session: AppSession = sessionManager.sessionState.value) {
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true) }
            when (val result = apiClient.getMedications(session.serverUrl, token, householdId)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { it.copy(isLoading = false, medications = result.data) }
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error loading medications") }
                }
            }
        }
    }

    fun createMedication(payload: CreateMedicationPayload, locationId: Int, onComplete: () -> Unit) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true) }
            when (val result = apiClient.createMedication(session.serverUrl, token, householdId, locationId, payload)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoading = false,
                            medications = current.medications + result.data,
                            successMessage = "Added ${result.data.name}"
                        )
                    }
                    if (isCurrentSession(session, work)) onComplete()
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error creating medication") }
                }
            }
        }
    }

    fun recordStockRemoval(
        medicationId: Long,
        quantity: Double,
        reason: String,
        submissionId: String? = null,
        onComplete: () -> Unit
    ) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true) }
            val payload = RecordStockRemovalPayload(
                medicationId = medicationId,
                quantity = quantity,
                reason = reason,
                removedAt = OffsetDateTime.now().toString(),
                submissionId = submissionId
            )
            when (val result = apiClient.recordStockRemoval(session.serverUrl, token, householdId, payload)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoading = false,
                            medications = current.medications.map { if (it.id == medicationId) result.data else it },
                            successMessage = "Stock updated for ${result.data.name}"
                        )
                    }
                    if (isCurrentSession(session, work)) onComplete()
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error updating stock") }
                }
            }
        }
    }

    fun adjustInventory(medicationId: Long, newQuantity: Double, reason: String? = null, onComplete: () -> Unit = {}) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true, errorMessage = null) }
            when (val result = apiClient.adjustInventory(session.serverUrl, token, householdId, medicationId, newQuantity, reason)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoading = false,
                            medications = current.medications.map { if (it.id == medicationId) result.data else it },
                            successMessage = "Inventory updated for ${result.data.name}"
                        )
                    }
                    if (isCurrentSession(session, work)) onComplete()
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error adjusting inventory") }
                }
            }
        }
    }

    fun markMedicationOrdered(medicationId: Long, onComplete: () -> Unit = {}) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true, errorMessage = null) }
            when (val result = apiClient.markMedicationOrdered(session.serverUrl, token, householdId, medicationId)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoading = false,
                            medications = current.medications.map { if (it.id == medicationId) result.data else it },
                            successMessage = "Marked ${result.data.name} as ordered"
                        )
                    }
                    if (isCurrentSession(session, work)) onComplete()
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error marking medication ordered") }
                }
            }
        }
    }

    fun markMedicationReceived(medicationId: Long, onComplete: () -> Unit = {}) {
        val session = sessionManager.sessionState.value
        val token = session.accessToken ?: return
        val householdId = session.household?.id ?: return

        val work = sessionWork
        CoroutineScope(viewModelScope.coroutineContext + work).launch {
            if (!isCurrentSession(session, work)) return@launch
            updateForSession(session, work) { it.copy(isLoading = true, errorMessage = null) }
            when (val result = apiClient.markMedicationReceived(session.serverUrl, token, householdId, medicationId)) {
                is ApiResult.Success -> {
                    updateForSession(session, work) { current ->
                        current.copy(
                            isLoading = false,
                            medications = current.medications.map { if (it.id == medicationId) result.data else it },
                            successMessage = "Marked ${result.data.name} as received"
                        )
                    }
                    if (isCurrentSession(session, work)) onComplete()
                }
                is ApiResult.Error -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = result.message) }
                }
                is ApiResult.NetworkError -> {
                    updateForSession(session, work) { it.copy(isLoading = false, errorMessage = "Network error marking medication received") }
                }
            }
        }
    }

    private fun isCurrentSession(session: AppSession, work: Job): Boolean =
        work.isActive && sessionManager.sessionState.value.revision == session.revision

    private fun updateForSession(session: AppSession, work: Job, update: (MedicationUiState) -> MedicationUiState) {
        _uiState.update { current ->
            if (isCurrentSession(session, work) && current.sessionRevision == session.revision) update(current) else current
        }
    }

    class Factory(private val sessionManager: SessionManager) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return MedicationViewModel(sessionManager) as T
        }
    }
}
