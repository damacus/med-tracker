package io.damacus.medtracker.data.offline

import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.api.ApiResult
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import java.time.OffsetDateTime

class MeasurementSync(private val queue: OfflineQueueRepository) {
    enum class Issue { CONFLICT, REJECTED }
    enum class Access { LOADING, DENIED, READ_ONLY, WRITABLE, OFFLINE, UNAVAILABLE }
    data class Receipt(val queueId: String, val applied: Boolean)

    class Scope internal constructor(
        internal val owner: SessionOwner,
        internal val revision: String,
        internal val personId: String,
        internal val queueSessionId: String?,
        internal val includeHistory: Boolean,
        internal val requireWriteAccess: Boolean,
        internal val catalogue: Boolean
    ) {
        internal val drain = Mutex()
        internal var confirmedWrite = false
        internal var comparisonWeights = emptyList<WeightReading>()
        internal var confirmedVersions = emptyMap<String, String>()
    }

    private val scopeLock = Any()
    private var scope: Scope? = null
    private var mayWrite: Boolean? = null
    private val _history = MutableStateFlow<List<WeightReading>>(emptyList())
    val history = _history.asStateFlow()
    private val _issue = MutableStateFlow<Issue?>(null)
    val issue = _issue.asStateFlow()
    private val _access = MutableStateFlow(Access.LOADING)
    val access = _access.asStateFlow()
    private val _timeZone = MutableStateFlow<String?>(null)
    val timeZone = _timeZone.asStateFlow()
    private val _receipt = MutableStateFlow<Receipt?>(null)
    val receipt = _receipt.asStateFlow()

    fun select(
        owner: SessionOwner,
        revision: String,
        personId: String,
        queueSessionId: String? = null,
        includeHistory: Boolean = true,
        requireWriteAccess: Boolean = false,
        catalogue: Boolean = false
    ): Scope =
        synchronized(scopeLock) {
            val selected = Scope(owner, revision, personId, queueSessionId, includeHistory, requireWriteAccess, catalogue)
            scope = selected
            mayWrite = null
            _history.value = emptyList()
            _issue.value = null
            _access.value = Access.LOADING
            _receipt.value = null
            _timeZone.value = null
            selected
        }

    fun invalidate() = synchronized(scopeLock) {
        scope = null
        mayWrite = false
        _history.value = emptyList()
        _issue.value = null
        _access.value = Access.LOADING
        _receipt.value = null
        _timeZone.value = null
    }

    fun offline(selected: Scope) = synchronized(scopeLock) {
        if (scope === selected) {
            if (selected.requireWriteAccess) {
                _history.value = emptyList()
                mayWrite = false
            }
            _access.value = Access.OFFLINE
        }
    }

    fun offlineWeightCheck(selected: Scope, compare: (List<WeightReading>) -> Boolean): Boolean =
        synchronized(scopeLock) {
            scope === selected && selected.catalogue && selected.confirmedWrite &&
                _access.value == Access.OFFLINE && compare(selected.comparisonWeights)
        }

    fun canResumeCatalogueDraft(selected: Scope, original: WeightReading?): Boolean? =
        synchronized(scopeLock) {
            if (scope === selected && selected.catalogue && selected.confirmedWrite && _access.value == Access.WRITABLE) {
                original == null || (original.personId == selected.personId &&
                    selected.confirmedVersions[original.portableId] == original.etag)
            } else null
        }

    suspend fun forgetSession(queueSessionId: String?, owner: SessionOwner?) {
        queue.removeWhere {
            it.type == MutationType.WRITE_WEIGHT && it.offlineQueueSessionId == queueSessionId &&
                (queueSessionId != null || (owner != null && it.owner?.serverUrl == owner.serverUrl &&
                    it.owner.accountId == owner.accountId))
        }
    }

    suspend fun enqueue(selected: Scope, mutation: WeightMutation): Boolean = selected.drain.withLock {
        val samePerson = synchronized(scopeLock) {
            val hasCurrentVersion = when (mutation) {
                is WeightMutation.Create -> true
                is WeightMutation.Update -> selected.confirmedVersions[mutation.portableId] == mutation.ifMatch
                is WeightMutation.Delete -> selected.confirmedVersions[mutation.portableId] == mutation.ifMatch
            }
            val offlineEdit = selected.catalogue && selected.confirmedWrite &&
                _access.value == Access.OFFLINE && hasCurrentVersion
            val authorised = mayWrite != false && (!selected.requireWriteAccess || mayWrite == true)
            val belongsToPerson = mutation is WeightMutation.Create ||
                _history.value.any { it.portableId == mutation.portableId && it.personId == selected.personId }
            scope === selected && (offlineEdit || (authorised && belongsToPerson))
        }
        if (!samePerson) return@withLock false
        val strictCreate = selected.requireWriteAccess && mutation is WeightMutation.Create
        if (strictCreate && queue.pendingMutations.value.any {
                it.id == mutation.portableId && it.personPortableId == selected.personId && it.belongsTo(selected)
            }
        ) return@withLock true
        val upload = OfflineMutation(
            householdId = selected.owner.householdId,
            type = MutationType.WRITE_WEIGHT,
            payloadJson = Json.encodeToString(mutation),
            owner = selected.owner,
            personPortableId = selected.personId,
            offlineQueueSessionId = selected.queueSessionId
        )
        queue.enqueue(if (strictCreate) upload.copy(id = mutation.portableId) else upload)
        true
    }

    suspend fun refresh(selected: Scope, transport: WeightTransport) {
        synchronized(scopeLock) {
            if (scope !== selected) return
            _history.value = emptyList()
            _issue.value = null
            if (selected.requireWriteAccess) mayWrite = null
            _access.value = Access.LOADING
        }
        selected.drain.withLock {
            val state = RefreshState()
            val snapshot = refreshSnapshot(selected, transport, state) ?: return
            val cursor = if (selected.includeHistory) reconcile(selected, transport, snapshot.cursor, state) ?: return
                else snapshot.cursor
            var issue: Issue? = null
            if (state.writable) {
                val pending = queue.pendingMutations.value.filter {
                    it.belongsTo(selected) && it.personPortableId == selected.personId
                }
                var submitted = false
                for (entry in pending) {
                    if (!isCurrent(selected)) return
                    val mutation = Json.decodeFromString<WeightMutation>(entry.payloadJson)
                    when (val result = transport.submit(entry.id, selected.personId, mutation)) {
                        is ApiResult.Success -> {
                            queue.dequeue(entry.id)
                            receipt(selected, entry.id, applied = true)
                            submitted = true
                        }
                        is ApiResult.Error -> {
                            val status = result.statusCode
                            if (status == 401 || status == 403) {
                                deny(selected, household = status == 401)
                                return
                            }
                            if (status == 404) {
                                refreshSnapshot(selected, transport, state) ?: return
                                if (!state.writable) break
                                queue.dequeue(entry.id)
                                receipt(selected, entry.id, applied = false)
                                issue = Issue.REJECTED
                                submitted = true
                                break
                            }
                            if (result.statusCode in setOf(400, 409, 412, 422)) {
                                queue.dequeue(entry.id)
                                receipt(selected, entry.id, applied = false)
                                issue = if (result.statusCode in setOf(409, 412)) Issue.CONFLICT else Issue.REJECTED
                                submitted = true
                                break
                            }
                            queue.markFailed(entry.id, "Weight could not be synced")
                            break
                        }
                        is ApiResult.NetworkError -> break
                    }
                }
                if (submitted && selected.includeHistory && reconcile(selected, transport, cursor, state) == null) return
            }
            synchronized(scopeLock) {
                if (scope !== selected) return
                mayWrite = state.writable
                selected.confirmedWrite = state.writable
                selected.comparisonWeights = if (selected.catalogue && state.writable) {
                    state.readings.values.filter { it.kind == "body_weight" }
                } else emptyList()
                selected.confirmedVersions = if (state.writable) {
                    state.readings.values.associate { it.portableId to it.etag }
                } else emptyMap()
                _access.value = if (state.writable) Access.WRITABLE else Access.READ_ONLY
                _history.value = state.readings.values.sortedWith(
                    compareBy({ OffsetDateTime.parse(it.observedAt).toInstant() }, { it.portableId })
                )
                _issue.value = issue
            }
        }
    }

    private class RefreshState {
        var writable = false
        val readings = mutableMapOf<String, WeightReading>()
    }

    private suspend fun refreshSnapshot(
        selected: Scope,
        transport: WeightTransport,
        state: RefreshState
    ): WeightSnapshot? {
        if (!isCurrent(selected)) return null
        val response = if (selected.includeHistory) transport.snapshot() else transport.permissionsSnapshot()
        val snapshot = when (response) {
            is ApiResult.Success -> response.data
            is ApiResult.Error -> {
                if (response.statusCode in setOf(401, 403, 404)) deny(selected, household = true)
                else unavailable(selected, Access.UNAVAILABLE)
                return null
            }
            is ApiResult.NetworkError -> {
                unavailable(selected, Access.OFFLINE)
                return null
            }
        }
        if (!isCurrent(selected)) return null
        val writable = snapshot.permissions.filter { it.write }.mapTo(mutableSetOf()) { it.personId }
        queue.removeWhere {
            isCurrent(selected) && it.type == MutationType.WRITE_WEIGHT && it.owner == selected.owner &&
                (it.offlineQueueSessionId != selected.queueSessionId || it.personPortableId !in writable)
        }
        val permission = snapshot.permissions.find { it.personId == selected.personId }
        synchronized(scopeLock) {
            if (scope !== selected) return null
            _timeZone.value = snapshot.timeZone
            if (permission?.write != true) {
                mayWrite = false
                selected.confirmedWrite = false
                selected.confirmedVersions = emptyMap()
                selected.comparisonWeights = emptyList()
            }
        }
        if (permission == null) {
            unavailable(selected, Access.DENIED)
            return null
        }
        state.writable = permission.write
        state.readings.clear()
        if (selected.includeHistory) {
            snapshot.readings.filter { it.visibleIn(selected) }
                .associateByTo(state.readings) { it.portableId }
        }
        return snapshot
    }

    private suspend fun reconcile(
        selected: Scope,
        transport: WeightTransport,
        cursor: String,
        state: RefreshState
    ): String? {
        if (!isCurrent(selected)) return null
        val changes = when (val result = transport.changes(cursor)) {
            is ApiResult.Success -> result.data
            is ApiResult.Error -> {
                if (result.statusCode in setOf(401, 403, 404)) deny(selected, household = true)
                else unavailable(selected, Access.UNAVAILABLE)
                return null
            }
            is ApiResult.NetworkError -> {
                unavailable(selected, Access.OFFLINE)
                return null
            }
        }
        val deleted = changes.deletedIds.toSet()
        for (id in changes.changedIds.toSet() - deleted) {
            if (!isCurrent(selected)) return null
            when (val result = transport.get(id)) {
                is ApiResult.Success -> if (result.data.visibleIn(selected) && result.data.portableId == id) {
                    state.readings[id] = result.data
                } else {
                    state.readings.remove(id)
                }
                is ApiResult.Error -> when (result.statusCode) {
                    401, 403 -> {
                        deny(selected, household = result.statusCode == 401)
                        return null
                    }
                    404 -> {
                        refreshSnapshot(selected, transport, state) ?: return null
                    }
                    else -> {
                        unavailable(selected, Access.UNAVAILABLE)
                        return null
                    }
                }
                is ApiResult.NetworkError -> {
                    unavailable(selected, Access.OFFLINE)
                    return null
                }
            }
        }
        deleted.forEach(state.readings::remove)
        return changes.cursor
    }

    private fun WeightReading.visibleIn(selected: Scope) =
        personId == selected.personId && (selected.catalogue || kind == "body_weight")

    private fun isCurrent(selected: Scope): Boolean = synchronized(scopeLock) { scope === selected }

    private fun receipt(selected: Scope, queueId: String, applied: Boolean) = synchronized(scopeLock) {
        if (scope === selected) _receipt.value = Receipt(queueId, applied)
    }

    private fun unavailable(selected: Scope, access: Access) = synchronized(scopeLock) {
        if (scope === selected) {
            mayWrite = false
            if (access != Access.OFFLINE) {
                selected.confirmedWrite = false
                selected.confirmedVersions = emptyMap()
                selected.comparisonWeights = emptyList()
            }
            _history.value = emptyList()
            _access.value = access
        }
    }

    private suspend fun deny(selected: Scope, household: Boolean) {
        synchronized(scopeLock) {
            if (scope !== selected) return
            mayWrite = false
            selected.confirmedWrite = false
            selected.confirmedVersions = emptyMap()
            selected.comparisonWeights = emptyList()
            _history.value = emptyList()
            _issue.value = null
            _access.value = Access.DENIED
        }
        withContext(NonCancellable) {
            queue.removeWhere { it.belongsTo(selected) && (household || it.personPortableId == selected.personId) }
        }
    }

    private fun OfflineMutation.belongsTo(selected: Scope): Boolean =
        type == MutationType.WRITE_WEIGHT && owner == selected.owner && offlineQueueSessionId == selected.queueSessionId
}
