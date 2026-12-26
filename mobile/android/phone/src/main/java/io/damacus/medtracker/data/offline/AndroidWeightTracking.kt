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
    private val catalogueTransportFor: (AppSession, Long, String, String) -> WeightTransport = { session, household, token, person ->
        HttpWeightTransport(session.serverUrl, household, token, person, catalogue = true)
    },
    private val transportFor: (AppSession, Long, String, String) -> WeightTransport = { session, household, token, person ->
        HttpWeightTransport(session.serverUrl, household, token, person)
    }
) : WeightRecordTracking {
    private val sync = MeasurementSync(offlineQueue)
    override val history = sync.history
    val issue = sync.issue
    val timeZone = sync.timeZone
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
            refresh()
            if (!session.isLoggedIn || prior.first != session.offlineQueueSessionId) {
                worker.launch { sync.forgetSession(prior.first, prior.second) }
            }
        }
        worker.launch {
            combine(network.isOnline, requested, selection) { online, _, selected -> online to selected }
                .collectLatest { (online, selected) ->
                    if (selected != null) {
                        if (online) sync.refresh(selected.scope, selected.transport)
                        else sync.offline(selected.scope)
                    } else if (online) {
                        drainPending()
                    }
                }
        }
    }

    private suspend fun drainPending() {
        val session = sessions.sessionState.value
        val owner = session.owner ?: return
        val token = session.accessToken ?: return
        val people = offlineQueue.pendingMutations.value.filter {
            it.type == MutationType.WRITE_WEIGHT && it.owner == owner &&
                it.offlineQueueSessionId == session.offlineQueueSessionId
        }.mapNotNull { it.personPortableId }.distinct()
        for (person in people) {
            val candidate = synchronized(this) {
                if (selection.value == null && sessions.sessionState.value.revision == session.revision) {
                    sync.select(owner, session.revision, person, session.offlineQueueSessionId,
                        includeHistory = false, requireWriteAccess = true, catalogue = true)
                } else null
            } ?: return
            sync.refresh(candidate, catalogueTransportFor(session, owner.householdId, token, person))
        }
    }

    @Synchronized
    fun selectPerson(personId: String): Boolean = select(personId, includeHistory = true, requireWriteAccess = false)

    @Synchronized
    override fun selectPerson(personId: String, includeHistory: Boolean): Boolean =
        select(personId, includeHistory, requireWriteAccess = true)

    @Synchronized
    fun selectCatalogue(personId: String): Boolean =
        select(personId, includeHistory = true, requireWriteAccess = true, catalogue = true)

    private fun select(
        personId: String,
        includeHistory: Boolean,
        requireWriteAccess: Boolean,
        catalogue: Boolean = false
    ): Boolean {
        val session = sessions.sessionState.value
        val owner = session.owner ?: return false
        val token = session.accessToken ?: return false
        signedInOwner = owner
        val scope = sync.select(
            owner, session.revision, personId, session.offlineQueueSessionId,
            includeHistory = includeHistory, requireWriteAccess = requireWriteAccess, catalogue = catalogue
        )
        val transport = if (catalogue) {
            catalogueTransportFor(session, owner.householdId, token, personId)
        } else {
            transportFor(session, owner.householdId, token, personId)
        }
        selection.value = Selection(scope, transport)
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

    fun offlineWeightCheck(personId: String, compare: (List<WeightReading>) -> Boolean): Boolean {
        val active = selection.value ?: return false
        if (active.scope.personId != personId || active.scope.revision != sessions.sessionState.value.revision) return false
        return sync.offlineWeightCheck(active.scope, compare)
    }

    fun canResumeCatalogueDraft(personId: String, original: WeightReading?): Boolean? {
        val active = selection.value ?: return null
        if (active.scope.personId != personId || active.scope.revision != sessions.sessionState.value.revision) return null
        return sync.canResumeCatalogueDraft(active.scope, original)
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
