package io.damacus.medtracker.data.offline

import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.api.HttpWeightTransport
import io.damacus.medtracker.data.network.NetworkMonitor
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

interface WeightRecordTracking {
    val history: StateFlow<List<WeightReading>>
    val access: StateFlow<MeasurementSync.Access>
    val receipt: StateFlow<MeasurementSync.Receipt?>
    val queueChanges: Flow<Unit>
    fun selectPerson(personId: String, includeHistory: Boolean): Boolean
    fun clearPerson()
    fun refresh()
    fun pendingIds(personId: String): Set<String>
    suspend fun enqueue(personId: String, mutation: WeightMutation): Boolean
}

class AndroidWeightTracking(
    private val sessions: SessionManager,
    private val offlineQueue: OfflineQueueRepository,
    network: NetworkMonitor,
    worker: CoroutineScope,
    private val queueDispatcher: CoroutineDispatcher = Dispatchers.IO,
    private val transportFor: (AppSession, Long, String, String) -> WeightTransport = { session, household, token, person ->
        HttpWeightTransport(session.serverUrl, household, token, person)
    }
) : WeightRecordTracking {
    private val sync = MeasurementSync(offlineQueue)
    override val history = sync.history
    val issue = sync.issue
    override val access = sync.access
    override val receipt = sync.receipt
    override val queueChanges = offlineQueue.pendingMutations.map { Unit }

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
                        else sync.offline(selected.scope)
                    }
                }
            }
        }
    }

    @Synchronized
    fun selectPerson(personId: String): Boolean = select(personId, includeHistory = true, requireWriteAccess = false)

    @Synchronized
    override fun selectPerson(personId: String, includeHistory: Boolean): Boolean =
        select(personId, includeHistory, requireWriteAccess = true)

    private fun select(personId: String, includeHistory: Boolean, requireWriteAccess: Boolean): Boolean {
        val session = sessions.sessionState.value
        val owner = session.owner ?: return false
        val token = session.accessToken ?: return false
        signedInOwner = owner
        val scope = sync.select(
            owner, session.revision, personId, session.offlineQueueSessionId,
            includeHistory = includeHistory, requireWriteAccess = requireWriteAccess
        )
        selection.value = Selection(scope, transportFor(session, owner.householdId, token, personId))
        return true
    }

    @Synchronized
    override fun clearPerson() {
        sync.invalidate()
        selection.value = null
    }

    override fun refresh() {
        requested.update { it + 1 }
    }

    override fun pendingIds(personId: String): Set<String> {
        val session = sessions.sessionState.value
        val owner = session.owner ?: return emptySet()
        if (!session.isLoggedIn) return emptySet()
        return offlineQueue.pendingMutations.value.asSequence()
            .filter {
                it.type == MutationType.WRITE_WEIGHT && it.owner == owner &&
                    it.offlineQueueSessionId == session.offlineQueueSessionId && it.personPortableId == personId
            }.map { it.id }.toSet()
    }

    override suspend fun enqueue(personId: String, mutation: WeightMutation): Boolean {
        val active = selection.value ?: return false
        if (active.scope.personId != personId || active.scope.revision != sessions.sessionState.value.revision) return false
        return if (active.scope.requireWriteAccess) {
            withContext(queueDispatcher) { enqueueCurrent(active, mutation) }
        } else enqueueCurrent(active, mutation)
    }

    private suspend fun enqueueCurrent(active: Selection, mutation: WeightMutation): Boolean {
        if (selection.value !== active || active.scope.revision != sessions.sessionState.value.revision) return false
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
