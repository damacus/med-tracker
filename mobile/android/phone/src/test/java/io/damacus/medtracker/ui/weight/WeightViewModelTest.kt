package io.damacus.medtracker.ui.weight

import androidx.lifecycle.ViewModelStore
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.CredentialStore
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.SessionPayload
import io.damacus.medtracker.data.model.UserDto
import io.damacus.medtracker.data.network.NetworkMonitor
import io.damacus.medtracker.data.offline.AndroidWeightTracking
import io.damacus.medtracker.data.offline.MeasurementSync
import io.damacus.medtracker.data.offline.OfflineQueueRepository
import io.damacus.medtracker.data.offline.WeightChanges
import io.damacus.medtracker.data.offline.WeightMutation
import io.damacus.medtracker.data.offline.WeightPermission
import io.damacus.medtracker.data.offline.WeightReading
import io.damacus.medtracker.data.offline.WeightRecordTracking
import io.damacus.medtracker.data.offline.WeightSnapshot
import io.damacus.medtracker.data.offline.WeightTransport
import java.time.LocalDate
import java.time.Instant
import java.time.ZoneId
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class WeightViewModelTest {
    private val dispatcher = StandardTestDispatcher()
    private val store = ViewModelStore()
    private val sessions = SessionManager(object : CredentialStore {
        private var saved: String? = null
        override fun read() = saved
        override fun write(value: String) { saved = value }
        override fun clear() { saved = null }
    })
    private val today = LocalDate.of(2026, 7, 29)
    private val calls = mutableListOf<Call>()
    private val preferences = mutableMapOf<Pair<SessionOwner, String>, WeightChoices>()

    @Before fun setUp() {
        Dispatchers.setMain(dispatcher)
        signIn(1)
    }

    @After fun tearDown() {
        store.clear()
        Dispatchers.resetMain()
    }

    @Test fun directionByDefaultAndChoiceBelongsToThePersonAndAccount() = runTest(dispatcher) {
        val model = model()
        model.show("alice")
        runCurrent()
        assertEquals(WeightDisplay.DIRECTION, calls.last().query.choices.display)
        assertEquals(today.minusDays(13), calls.last().query.from)
        assertEquals(today.plusDays(1), calls.last().query.until)

        model.choose(WeightChoices(WeightDisplay.AVERAGE, WeightPeriod.CALENDAR))
        runCurrent()
        assertEquals(LocalDate.of(2026, 7, 6), calls.last().query.from)
        assertEquals(today.plusDays(1), calls.last().query.until)
        model.show("bea")
        runCurrent()
        assertEquals(WeightChoices(), calls.last().query.choices)
        model.show("alice")
        runCurrent()
        assertEquals(WeightChoices(WeightDisplay.AVERAGE, WeightPeriod.CALENDAR), calls.last().query.choices)

        signIn(2)
        assertNull(model.state.value.trend)
        model.show("alice")
        runCurrent()
        assertEquals(WeightChoices(), calls.last().query.choices)
        finishAll()
    }

    @Test fun authenticatedProfileDaySetsTrendWindowWhenDeviceDayDiffers() = runTest(dispatcher) {
        val clock = Instant.parse("2026-07-29T15:20:00Z")
        val model = model(
            dateAt = { clock.atZone(it).toLocalDate() },
            profileZone = ZoneId.of("Pacific/Auckland")
        )
        model.show("alice")
        runCurrent()
        assertEquals(LocalDate.of(2026, 7, 17), calls.single().query.from)
        assertEquals(LocalDate.of(2026, 7, 31), calls.single().query.until)
        finishAll()
    }

    @Test fun switchAwayAndBackOrStopDiscardsLateTrendEvenForSamePerson() = runTest(dispatcher) {
        val model = model()
        model.show("alice")
        runCurrent()
        model.show("bea")
        runCurrent()
        model.show("alice")
        runCurrent()
        calls[0].reply.resume(ApiResult.Success(direction(today.minusDays(2))))
        calls[1].reply.resume(ApiResult.Success(direction(today.minusDays(1))))
        runCurrent()
        assertNull(model.state.value.trend)
        calls[2].reply.resume(ApiResult.Success(direction(today)))
        runCurrent()
        assertEquals(direction(today), model.state.value.trend)

        model.hide()
        assertNull(model.state.value.trend)
        model.show("alice")
        runCurrent()
        calls[3].reply.resume(ApiResult.Error(null, "private response from server", 403))
        runCurrent()
        assertNull(model.state.value.trend)
        assertEquals(WeightStatus.DENIED, model.state.value.status)
    }

    @Test fun newReadingRequiresCurrentWriteAccessAndRetriesTheSameDraftOnlyOnce() = runTest(dispatcher) {
        val tracking = Records()
        val model = model(tracking)
        model.show("alice")
        runCurrent()
        calls.single().reply.resume(ApiResult.Success(direction(today)))
        runCurrent()
        assertEquals(emptyList<Pair<String, Boolean>>(), tracking.selections)
        model.openRecord()
        assertEquals(listOf("alice" to false), tracking.selections)

        fun enter(value: String) {
            model.save(value, WeightEntryUnit.LB, "2026-07-29", "08:30", "Fictional note")
        }
        tracking.access.value = MeasurementSync.Access.READ_ONLY
        runCurrent()
        enter("184,01")
        runCurrent()
        assertEquals(0, tracking.writes.size)
        tracking.access.value = MeasurementSync.Access.WRITABLE
        runCurrent()
        enter("-2")
        assertEquals("Enter a positive weight with up to two decimal places and a valid date and time.", model.state.value.recordError)
        assertEquals(0, tracking.writes.size)

        enter("١٬٨٤")
        runCurrent()
        assertEquals(0, tracking.writes.size)

        enter("١٨٤٫٠١")
        enter("١٨٤٫٠١")
        runCurrent()
        val first = tracking.writes.single()
        assertEquals("2026-07-29T08:30:00+01:00", first.mutation.attributes.observedAt)
        assertEquals("184.01", first.mutation.attributes.components.single().value)
        assertEquals("[lb_av]", first.mutation.attributes.components.single().unit)
        first.reply.resume(false)
        runCurrent()
        enter("184,01")
        runCurrent()
        val retry = tracking.writes.last()
        assertEquals(first.mutation.portableId, retry.mutation.portableId)

        model.hide()
        retry.reply.resume(true)
        tracking.receipt.value = MeasurementSync.Receipt(retry.mutation.portableId, applied = true)
        runCurrent()
        assertEquals(WeightSaveStatus.NONE, model.state.value.saveStatus)
        assertEquals(WeightPanel.TREND, model.state.value.panel)
        assertNull(model.state.value.personId)
    }

    @Test fun pendingWriteRevalidatesOnResumeAndReportsReadOnlyRejection() = runTest(dispatcher) {
        val transport = DelayedBatch()
        val queue = OfflineQueueRepository()
        val network = object : NetworkMonitor { override val isOnline = MutableStateFlow(true) }
        val tracking = AndroidWeightTracking(sessions, queue, network, backgroundScope, queueDispatcher = dispatcher) { _, _, _, _ -> transport }
        val model = model(tracking)
        model.show("alice")
        runCurrent()
        calls[0].reply.resume(ApiResult.Success(direction(today)))
        runCurrent()
        model.openRecord()
        runCurrent()
        model.save("82.50", WeightEntryUnit.KG, "2026-07-29", "08:30", "")
        runCurrent()
        assertEquals(WeightSaveStatus.QUEUED, model.state.value.saveStatus)
        assertEquals(1, transport.batches.size)
        assertEquals(1, queue.pendingCount())

        model.hide()
        runCurrent()
        assertEquals(WeightSaveStatus.NONE, model.state.value.saveStatus)
        model.show("alice")
        runCurrent()
        assertEquals(WeightSaveStatus.QUEUED, model.state.value.saveStatus)
        assertEquals(2, transport.batches.size)
        assertEquals(transport.batches[0], transport.batches[1])

        model.hide()
        runCurrent()
        transport.canWrite = false
        model.show("alice")
        runCurrent()
        assertEquals(2, transport.batches.size)
        assertEquals(0, queue.pendingCount())
        assertEquals(WeightSaveStatus.REJECTED, model.state.value.saveStatus)
        assertEquals(emptyList<WeightReading>(), model.state.value.history)
        calls.drop(1).forEach { it.reply.resume(ApiResult.Success(direction(today))) }
        runCurrent()
    }

    @Test fun missingWriteThatRevalidatesToReadOnlyReportsRejection() = runTest(dispatcher) {
        val transport = DelayedBatch()
        val queue = OfflineQueueRepository()
        val network = object : NetworkMonitor { override val isOnline = MutableStateFlow(true) }
        val tracking = AndroidWeightTracking(sessions, queue, network, backgroundScope, queueDispatcher = dispatcher) { _, _, _, _ -> transport }
        val model = model(tracking)
        model.show("alice")
        runCurrent()
        calls[0].reply.resume(ApiResult.Success(direction(today)))
        runCurrent()
        model.openRecord()
        runCurrent()
        model.save("82.50", WeightEntryUnit.KG, "2026-07-29", "08:30", "")
        runCurrent()
        transport.canWrite = false
        transport.reply.complete(ApiResult.Error(null, "Not found", 404))
        runCurrent()
        assertEquals(1, transport.batches.size)
        assertEquals(0, queue.pendingCount())
        assertEquals(WeightSaveStatus.REJECTED, model.state.value.saveStatus)
        calls[1].reply.resume(ApiResult.Success(direction(today)))
        runCurrent()
    }

    @Test fun recoveringTrendAccessRevalidatesPendingWork() = runTest(dispatcher) {
        val transport = DelayedBatch()
        val queue = OfflineQueueRepository()
        val network = object : NetworkMonitor { override val isOnline = MutableStateFlow(true) }
        val tracking = AndroidWeightTracking(sessions, queue, network, backgroundScope, queueDispatcher = dispatcher) { _, _, _, _ -> transport }
        val model = model(tracking)
        model.show("alice")
        runCurrent()
        calls[0].reply.resume(ApiResult.Success(direction(today)))
        runCurrent()
        model.openRecord()
        runCurrent()
        model.save("82.50", WeightEntryUnit.KG, "2026-07-29", "08:30", "")
        runCurrent()
        calls[1].reply.resume(ApiResult.Error(null, "Access denied", 403))
        runCurrent()
        assertEquals(WeightStatus.DENIED, model.state.value.status)
        assertEquals(1, queue.pendingCount())
        model.retry()
        runCurrent()
        calls[2].reply.resume(ApiResult.Success(direction(today)))
        runCurrent()
        assertEquals(WeightSaveStatus.QUEUED, model.state.value.saveStatus)
        assertEquals(2, transport.batches.size)
        assertEquals(transport.batches[0], transport.batches[1])
    }

    private fun signIn(account: Long) {
        sessions.saveSession(
            SessionPayload("token", refreshToken = "refresh", me = UserDto(id = account), household = HouseholdDto(id = 2)),
            "https://one.example/"
        )
    }

    private fun model(
        tracking: WeightRecordTracking? = null,
        dateAt: (ZoneId) -> LocalDate = { today },
        profileZone: ZoneId = ZoneId.of("Europe/London")
    ) = WeightViewModel(
        sessions,
        trendGateway = object : WeightTrendGateway {
            override suspend fun accountZone(session: AppSession) = ApiResult.Success(profileZone)
            override suspend fun load(session: AppSession, query: WeightQuery): ApiResult<WeightTrend> =
                suspendCoroutine { calls += Call(query, it) }
        },
        preferences = object : WeightPreferences {
            override fun read(owner: SessionOwner, person: String) =
                preferences[owner to person] ?: WeightChoices()

            override fun write(owner: SessionOwner, person: String, choices: WeightChoices) {
                preferences[owner to person] = choices
            }
        },
        records = tracking,
        today = dateAt,
        zone = { ZoneId.of("Europe/London") }
    ).also { store.put("weight", it) }

    private fun finishAll() {
        calls.forEach { it.reply.resume(ApiResult.Error(null, "fixture finished", 403)) }
    }

    private fun direction(day: LocalDate) = WeightTrend.Direction(
        listOf(WeightDirectionPoint(WeightCoverage(day, day, 2, 7, false), 0, null))
    )

    private data class Call(val query: WeightQuery, val reply: Continuation<ApiResult<WeightTrend>>)

    private class Records : WeightRecordTracking {
        override val history = MutableStateFlow(emptyList<WeightReading>())
        override val receipt = MutableStateFlow<MeasurementSync.Receipt?>(null)
        override val queueChanges = emptyFlow<Unit>()
        override val access = MutableStateFlow(MeasurementSync.Access.LOADING)
        val selections = mutableListOf<Pair<String, Boolean>>()
        val writes = mutableListOf<Write>()

        override fun selectPerson(personId: String, includeHistory: Boolean): Boolean {
            selections += personId to includeHistory
            return true
        }

        override fun clearPerson() {
            access.value = MeasurementSync.Access.LOADING
            history.value = emptyList()
            receipt.value = null
        }

        override fun refresh() = Unit
        override fun pendingIds(personId: String): Set<String> = emptySet()

        override suspend fun enqueue(personId: String, mutation: WeightMutation): Boolean {
            assertEquals("alice", personId)
            return suspendCoroutine { writes += Write(mutation as WeightMutation.Create, it) }
        }

        data class Write(val mutation: WeightMutation.Create, val reply: Continuation<Boolean>)
    }

    private class DelayedBatch : WeightTransport {
        var canWrite = true
        val batches = mutableListOf<Pair<String, String>>()
        val reply = CompletableDeferred<ApiResult<Unit>>()

        override suspend fun snapshot() = ApiResult.Success(
            WeightSnapshot("cursor", listOf(WeightPermission("alice", canWrite)), emptyList())
        )

        override suspend fun permissionsSnapshot() = snapshot()

        override suspend fun changes(inclusiveCursor: String) = ApiResult.Success(
            WeightChanges("new-cursor", emptyList(), emptyList())
        )

        override suspend fun get(portableId: String) = ApiResult.Error(null, "Unexpected history request")

        override suspend fun submit(key: String, personId: String, mutation: WeightMutation): ApiResult<Unit> {
            assertEquals("alice", personId)
            batches += key to mutation.portableId
            return reply.await()
        }
    }
}
