package io.damacus.medtracker.data.offline

import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.CredentialStore
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.SessionPayload
import io.damacus.medtracker.data.model.UserDto
import io.damacus.medtracker.data.network.NetworkMonitor
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MeasurementSyncTest {
    private val owner = SessionOwner("https://medtracker.example/", 1, 2)
    private val person = "276bff14-dd94-41e8-b300-102de072dc81"
    private val otherPerson = "7159163f-d323-4e06-b35b-d888deb21022"
    private val id = "2410c17c-6763-4b21-973e-84e50d9d27d7"
    private val time = "2026-07-08T08:32:00+01:00"
    private val pounds = MeasurementComponent("mass", "182.1", "[lb_av]")
    private val fields = WeightAttributes(time, "Europe/London", listOf(pounds))
    private val reading = WeightReading(
        id, person, time, "Europe/London", "2026-07-08", listOf(pounds),
        listOf(MeasurementComponent("mass", "82.599170577", "kg")), 1, "\"v1\"",
        time, time, "recording-account", "recording-account"
    )

    @Test
    fun reconnectPurgesRevokedWritesEvenWithoutChangeOrTombstone() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val api = FakeTransport()
        val scope = service.select(owner, "signed-in", person)
        service.refresh(scope, api)
        assertEquals(listOf(reading), service.history.value)
        service.enqueue(scope, WeightMutation.Create(id, fields))
        api.snapshot = WeightSnapshot(time, emptyList(), emptyList())

        service.refresh(scope, api)

        assertTrue(service.history.value.isEmpty())
        assertTrue(queue.pendingMutations.value.isEmpty())
        assertTrue(api.sent.isEmpty())
    }

    @Test
    fun changeFeedDenialPurgesHouseholdWorkAndRestoredAccessCannotReplayIt() = runBlocking {
        for (status in listOf(401, 403)) {
            val queue = OfflineQueueRepository()
            val service = MeasurementSync(queue)
            val api = FakeTransport().apply {
                snapshot = snapshot.copy(permissions = snapshot.permissions + WeightPermission(otherPerson, true))
            }
            val other = service.select(owner, "signed-in", otherPerson, "login")
            assertTrue(service.enqueue(other, WeightMutation.Create(id, fields)))
            val selected = service.select(owner, "signed-in", person, "login")
            assertTrue(service.enqueue(selected, WeightMutation.Create(id, fields)))
            api.changeError = ApiResult.Error(null, "Denied", status)

            service.refresh(selected, api)

            assertEquals(0, queue.pendingCount())
            assertTrue(service.history.value.isEmpty())
            assertFalse(service.enqueue(selected, WeightMutation.Create(id, fields)))
            api.changeError = null
            service.refresh(selected, api)
            assertEquals(listOf(reading), service.history.value)
            assertTrue(api.sent.isEmpty())
        }
    }

    @Test
    fun submitDenialAbortsDrainAndPurgesEveryPendingWriteForThePerson() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val api = FakeTransport().apply {
            snapshot = snapshot.copy(permissions = snapshot.permissions + WeightPermission(otherPerson, true))
            submissions += listOf(ApiResult.Success(Unit), ApiResult.Error(null, "Denied", 403))
        }
        val other = service.select(owner, "signed-in", otherPerson, "login")
        assertTrue(service.enqueue(other, WeightMutation.Create(id, fields)))
        val selected = service.select(owner, "signed-in", person, "login")
        repeat(3) { assertTrue(service.enqueue(selected, WeightMutation.Create(attributes = fields))) }

        service.refresh(selected, api)

        assertEquals(2, api.sent.size)
        assertTrue(service.history.value.isEmpty())
        assertEquals(listOf(otherPerson), queue.pendingMutations.value.map { it.personPortableId })
        service.refresh(selected, api)
        assertEquals(2, api.sent.size)
        assertEquals(listOf(reading), service.history.value)
    }

    @Test
    fun deniedRecordFetchDiscardsTheSnapshotAndAllQueuedWritesForThePerson() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val api = FakeTransport().apply {
            feed = WeightChanges(time, listOf(id), emptyList())
            getError = ApiResult.Error(null, "Denied", 403)
        }
        val selected = service.select(owner, "signed-in", person, "login")
        assertTrue(service.enqueue(selected, WeightMutation.Create(id, fields)))
        api.snapshot = api.snapshot.copy(readings = listOf(reading, reading.copy(portableId = otherPerson)))

        service.refresh(selected, api)

        assertTrue(api.sent.isEmpty())
        assertTrue(service.history.value.isEmpty())
        assertEquals(0, queue.pendingCount())
    }

    @Test
    fun aMissingRecordRevalidatesAccessBeforeRenderingTheRestOfTheSnapshot() = runBlocking {
        val api = FakeTransport().apply {
            feed = WeightChanges(time, listOf(id), emptyList())
            current = emptyMap()
        }
        val survivor = reading.copy(portableId = otherPerson)
        val original = api.snapshot.copy(readings = listOf(reading, survivor))
        api.snapshots += listOf(original, original.copy(readings = listOf(survivor)))
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val selected = service.select(owner, "signed-in", person, "login")
        service.refresh(selected, api)
        assertEquals(listOf(survivor), service.history.value)
        assertEquals(2, api.snapshotCalls)

        assertTrue(service.enqueue(selected, WeightMutation.Create(id, fields)))
        api.snapshots += listOf(original, WeightSnapshot(time, emptyList(), emptyList()))
        service.refresh(selected, api)

        assertTrue(api.sent.isEmpty())
        assertTrue(service.history.value.isEmpty())
        assertEquals(0, queue.pendingCount())
    }

    @Test
    fun inclusiveChangesApplyBothEqualTimestampIdsAndTombstones() = runBlocking {
        val second = reading.copy(portableId = "cba692e3-dfa5-4452-9f33-64c19670e9a8")
        val deleted = reading.copy(portableId = "02ca1d2c-3f1e-4d4b-9a5d-92d09fc66996")
        val api = FakeTransport()
        api.snapshot = api.snapshot.copy(readings = listOf(deleted))
        api.feed = WeightChanges(time, listOf(id, id, second.portableId), listOf(deleted.portableId))
        api.current = mapOf(id to reading, second.portableId to second)
        val service = MeasurementSync(OfflineQueueRepository())
        val scope = service.select(owner, "signed-in", person)

        service.refresh(scope, api)

        assertEquals(setOf(reading, second), service.history.value.toSet())
        assertEquals(listOf(time), api.cursors)
    }

    @Test
    fun historicalReceiptDoesNotRestoreADeletedReadingAndRetryUsesOriginalKey() = runBlocking {
        val api = FakeTransport()
        api.submitResult = ApiResult.NetworkError(IllegalStateException("connection interrupted"))
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val scope = service.select(owner, "signed-in", person)
        service.refresh(scope, api)
        service.enqueue(scope, WeightMutation.Create(id, fields))
        service.refresh(scope, api)
        val key = queue.pendingMutations.value.single().id
        api.submitResult = ApiResult.Success(Unit)
        api.snapshot = api.snapshot.copy(readings = emptyList())

        service.refresh(scope, api)

        assertEquals(listOf(key, key), api.sent.map { it.first })
        assertEquals(listOf(id, id), api.sent.map { it.second.portableId })
        assertTrue(service.history.value.isEmpty())
        assertTrue(queue.pendingMutations.value.isEmpty())
    }

    @Test
    fun earlierPersonResponseCannotReplaceCurrentHistoryOrReassignPendingWork() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val api = FakeTransport()
        val first = service.select(owner, "signed-in", person)
        service.refresh(first, api)
        service.enqueue(first, WeightMutation.Create(id, fields))
        val pendingSnapshot = CompletableDeferred<Unit>()
        api.snapshotGate = pendingSnapshot
        val oldRequest = launch(start = CoroutineStart.UNDISPATCHED) { service.refresh(first, api) }
        val secondReading = reading.copy(portableId = "cba692e3-dfa5-4452-9f33-64c19670e9a8", personId = otherPerson)
        val secondApi = FakeTransport().apply {
            snapshot = WeightSnapshot(
                time, listOf(WeightPermission(person, true), WeightPermission(otherPerson, true)), listOf(secondReading)
            )
        }
        val second = service.select(owner, "signed-in", otherPerson)
        val secondRequest = launch { service.refresh(second, secondApi) }
        secondRequest.join()
        assertEquals(listOf(secondReading), service.history.value)
        assertFalse(service.enqueue(second, WeightMutation.Delete(id, reading.etag)))
        pendingSnapshot.complete(Unit)
        oldRequest.join()

        assertEquals(listOf(secondReading), service.history.value)
        assertTrue(api.sent.isEmpty())
        assertTrue(secondApi.sent.isEmpty())
        assertEquals(1, queue.pendingCount())
    }

    @Test
    fun newLoginCannotSendOldQueuedWritesEvenIfLogoutCleanupWasInterrupted() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val first = service.select(owner, "signed-in", person, "old-session")
        assertTrue(service.enqueue(first, WeightMutation.Create(id, fields)))
        service.invalidate()
        val second = service.select(owner, "signed-in-again", person, "new-session")
        val api = FakeTransport()
        service.refresh(second, api)

        assertTrue(api.sent.isEmpty())
        assertTrue(queue.pendingMutations.value.isEmpty())
    }

    @Test
    fun staleEditReconcilesAndRequiresAFreshExplicitCorrection() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val scope = service.select(owner, "signed-in", person)
        val api = FakeTransport()
        service.refresh(scope, api)
        val stale = WeightMutation.Update(id, reading.etag, fields)
        assertTrue(service.enqueue(scope, stale))
        val updated = reading.copy(version = 2, etag = "\"v2\"")
        api.snapshot = api.snapshot.copy(readings = listOf(updated))
        api.submitResult = ApiResult.Error(null, "Precondition failed", 412)

        service.refresh(scope, api)

        assertEquals(stale, api.sent.single().second)
        assertEquals(listOf(updated), service.history.value)
        assertEquals(MeasurementSync.Issue.CONFLICT, service.issue.value)
        assertTrue(queue.pendingMutations.value.isEmpty())
    }

    @Test
    fun catalogueReconnectClearsPreviouslyVisibleReadingsWhenAccessIsRevokedWithoutPendingWrites() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val scope = service.select(owner, "signed-in", person, requireWriteAccess = true, catalogue = true)
        val api = FakeTransport()
        service.refresh(scope, api)
        assertEquals(listOf(reading), service.history.value)

        service.offline(scope)
        assertTrue(service.history.value.isEmpty())
        assertTrue(service.offlineWeightCheck(scope) { it == listOf(reading) })
        api.snapshot = api.snapshot.copy(permissions = emptyList())
        service.refresh(scope, api)

        assertEquals(MeasurementSync.Access.DENIED, service.access.value)
        assertTrue(service.history.value.isEmpty())
        assertTrue(api.sent.isEmpty())
        assertTrue(!service.offlineWeightCheck(scope) { error("Revoked comparison was exposed") })
        assertTrue(!service.enqueue(scope, WeightMutation.Create(id, fields)))
    }

    @Test
    fun catalogueQueuesAnOfflineCorrectionWithItsOriginalVersionAndRechecksAccessBeforeReplay() = runBlocking {
        val queue = OfflineQueueRepository()
        val service = MeasurementSync(queue)
        val scope = service.select(owner, "signed-in", person, requireWriteAccess = true, catalogue = true)
        val api = FakeTransport()
        service.refresh(scope, api)
        service.offline(scope)

        val edit = WeightMutation.Update(id, reading.etag, fields)
        assertTrue(service.history.value.isEmpty())
        assertTrue(service.enqueue(scope, edit))
        assertTrue(!service.enqueue(scope, edit.copy(ifMatch = "different-version")))
        assertTrue(!service.enqueue(scope, edit.copy(portableId = otherPerson)))
        assertEquals(edit, Json.decodeFromString<WeightMutation>(queue.pendingMutations.value.single().payloadJson))

        api.snapshot = WeightSnapshot(time, emptyList(), emptyList())
        service.refresh(scope, api)

        assertTrue(api.sent.isEmpty())
        assertTrue(queue.pendingMutations.value.isEmpty())
        assertEquals(MeasurementSync.Access.DENIED, service.access.value)
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    @Test
    fun appRevalidatesBeforeReplayingOnReconnectAndInvalidatesOnLogout() = runTest {
        val sessions = signedInSession()
        val online = MutableStateFlow(true)
        val network = object : NetworkMonitor { override val isOnline = online }
        val api = FakeTransport()
        val queue = OfflineQueueRepository()
        val tracking = AndroidWeightTracking(sessions, queue, network, backgroundScope) { _, _, _, _ -> api }
        assertTrue(tracking.selectPerson(person))
        runCurrent()
        assertEquals(listOf(reading), tracking.history.value)

        online.value = false
        runCurrent()
        assertTrue(tracking.enqueue(person, WeightMutation.Create(id, fields)))
        runCurrent()
        assertEquals(1, queue.pendingCount())
        api.snapshot = WeightSnapshot(time, emptyList(), emptyList())
        online.value = true
        runCurrent()

        assertTrue(api.sent.isEmpty())
        assertTrue(tracking.history.value.isEmpty())
        assertTrue(queue.pendingMutations.value.isEmpty())
        sessions.clearSession()
        runCurrent()
        assertTrue(tracking.history.value.isEmpty())
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    @Test
    fun logoutRacingWithACancelledEnqueueLeavesNoOldSessionWrite() = runTest {
        val sessions = signedInSession()
        val network = object : NetworkMonitor { override val isOnline = MutableStateFlow(false) }
        lateinit var writer: Job
        val disk = InMemoryOfflineQueueStore()
        val store = object : OfflineQueueStore {
            override fun load() = disk.load()
            override fun save(mutations: List<OfflineMutation>) {
                if (mutations.isNotEmpty()) {
                    sessions.clearSession()
                    writer.cancel()
                }
                disk.save(mutations)
            }
        }
        val queue = OfflineQueueRepository(store)
        val tracking = AndroidWeightTracking(sessions, queue, network, backgroundScope) { _, _, _, _ -> FakeTransport() }
        assertTrue(tracking.selectPerson(person))
        writer = launch { tracking.enqueue(person, WeightMutation.Create(id, fields)) }
        runCurrent()

        assertTrue(tracking.history.value.isEmpty())
        assertTrue(queue.pendingMutations.value.isEmpty())
        assertTrue(disk.load().isEmpty())
    }

    private fun signedInSession(): SessionManager {
        val credentials = object : CredentialStore {
            var value: String? = null
            override fun read(): String? = value
            override fun write(value: String) { this.value = value }
            override fun clear() { value = null }
        }
        return SessionManager(credentials).apply {
            saveSession(
                SessionPayload(
                    accessToken = "token", refreshToken = "refresh", household = HouseholdDto(owner.householdId, "Home"),
                    me = UserDto(owner.accountId, "viewer@example.org", "Viewer", "member")
                ),
                owner.serverUrl
            )
        }
    }

    private inner class FakeTransport : WeightTransport {
        var snapshot = WeightSnapshot(time, listOf(WeightPermission(person, true)), listOf(reading))
        var feed = WeightChanges(time, emptyList(), emptyList())
        var current = mapOf(id to reading)
        val cursors = mutableListOf<String>()
        val sent = mutableListOf<Pair<String, WeightMutation>>()
        var submitResult: ApiResult<Unit> = ApiResult.Success(Unit)
        val submissions = ArrayDeque<ApiResult<Unit>>()
        val snapshots = ArrayDeque<WeightSnapshot>()
        var snapshotCalls = 0
        var changeError: ApiResult.Error? = null
        var getError: ApiResult.Error? = null
        var snapshotGate: CompletableDeferred<Unit>? = null

        override suspend fun snapshot(): ApiResult<WeightSnapshot> {
            snapshotGate?.await()
            snapshotCalls++
            return ApiResult.Success(snapshots.removeFirstOrNull() ?: snapshot)
        }

        override suspend fun permissionsSnapshot() = ApiResult.Success(snapshot.copy(readings = emptyList()))

        override suspend fun changes(inclusiveCursor: String): ApiResult<WeightChanges> {
            cursors += inclusiveCursor
            return changeError ?: ApiResult.Success(feed)
        }
        override suspend fun get(portableId: String): ApiResult<WeightReading> =
            getError ?: current[portableId]?.let { ApiResult.Success(it) } ?: ApiResult.Error(null, "Unavailable", 404)
        override suspend fun submit(key: String, personId: String, mutation: WeightMutation): ApiResult<Unit> {
            sent += key to mutation
            return submissions.removeFirstOrNull() ?: submitResult
        }
    }
}
