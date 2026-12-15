package io.damacus.medtracker.data.offline

import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.api.HttpWeightTransport
import io.damacus.medtracker.data.network.NetworkMonitor
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class AndroidWeightTracking(
    private val sessions: SessionManager,
    offlineQueue: OfflineQueueRepository,
    network: NetworkMonitor,
    worker: CoroutineScope,
    private val transportFor: (AppSession, Long, String, String) -> WeightTransport = { session, household, token, person ->
        HttpWeightTransport(session.serverUrl, household, token, person)
    }
) {
    private val sync = MeasurementSync(offlineQueue)
    val history = sync.history
    val issue = sync.issue

    private data class Selection(val scope: MeasurementSync.Scope, val transport: WeightTransport)

    private val selection = MutableStateFlow<Selection?>(null)
    private val requested = MutableStateFlow(0L)
    private var signedInOwner: SessionOwner? = null
    private var queueSessionId: String? = null

    init {
        sessions.observeSession { session ->
            val prior = synchronized(this) {
                clearPerson()
                val previous = queueSessionId to signedInOwner
                queueSessionId = session.offlineQueueSessionId
                if (!session.isLoggedIn || queueSessionId != previous.first) signedInOwner = session.owner
                previous
            }
            if (!session.isLoggedIn || prior.first != session.offlineQueueSessionId) {
                worker.launch { sync.forgetSession(prior.first, prior.second) }
            }
        }
        worker.launch {
            selection.collectLatest { selected ->
                if (selected != null) {
                    combine(network.isOnline, requested) { online, _ -> online }.collectLatest { online ->
                        if (online) sync.refresh(selected.scope, selected.transport)
                    }
                }
            }
        }
    }

    @Synchronized
    fun selectPerson(personId: String): Boolean {
        val session = sessions.sessionState.value
        val owner = session.owner ?: return false
        val token = session.accessToken ?: return false
        signedInOwner = owner
        val scope = sync.select(owner, session.revision, personId, session.offlineQueueSessionId)
        selection.value = Selection(scope, transportFor(session, owner.householdId, token, personId))
        return true
    }

    @Synchronized
    fun clearPerson() {
        sync.invalidate()
        selection.value = null
    }

    fun refresh() {
        requested.update { it + 1 }
    }

    suspend fun enqueue(personId: String, mutation: WeightMutation): Boolean {
        val active = selection.value ?: return false
        if (active.scope.personId != personId || active.scope.revision != sessions.sessionState.value.revision) return false
        try {
            if (!sync.enqueue(active.scope, mutation)) return false
            if (!hasSession(active.scope)) return false
            refresh()
            return true
        } finally {
            if (!hasSession(active.scope)) {
                withContext(NonCancellable) { sync.forgetSession(active.scope.queueSessionId, active.scope.owner) }
            }
        }
    }

    private fun hasSession(scope: MeasurementSync.Scope): Boolean = sessions.sessionState.value.let {
        it.isLoggedIn && scope.queueSessionId == it.offlineQueueSessionId
    }
}
