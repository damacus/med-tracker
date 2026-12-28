package io.damacus.medtracker.ui.dashboard

import androidx.lifecycle.ViewModelStore
import io.damacus.medtracker.data.CredentialStore
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.DoseOccurrenceDto
import io.damacus.medtracker.data.api.MedTrackerApi
import io.damacus.medtracker.data.api.MedicationPauseGateway
import io.damacus.medtracker.data.model.AiSuggestionDto
import io.damacus.medtracker.data.model.HouseholdSelection
import io.damacus.medtracker.data.model.PausePeriod
import io.damacus.medtracker.data.model.PauseReason
import io.damacus.medtracker.data.model.PauseSource
import io.damacus.medtracker.data.model.CreateMedicationPayload
import io.damacus.medtracker.data.model.CreateSchedulePayload
import io.damacus.medtracker.data.model.AsNeededMedicine
import io.damacus.medtracker.data.model.DashboardData
import io.damacus.medtracker.data.model.HouseholdChoice
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.HouseholdInvitationDto
import io.damacus.medtracker.data.model.LocationDto
import io.damacus.medtracker.data.model.MedicationDto
import io.damacus.medtracker.data.model.MedicationTakeDto
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.data.model.RecordDosePayload
import io.damacus.medtracker.data.model.RecordStockRemovalPayload
import io.damacus.medtracker.data.model.ScheduleDto
import io.damacus.medtracker.data.model.SessionPayload
import io.damacus.medtracker.data.model.UserDto
import io.damacus.medtracker.data.offline.OfflineMutation
import io.damacus.medtracker.data.offline.OfflineQueueRepository
import io.damacus.medtracker.data.offline.OfflineQueueStore
import io.damacus.medtracker.ui.MainViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import kotlin.coroutines.Continuation
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine

@OptIn(ExperimentalCoroutinesApi::class)
class DashboardSessionTest {
    private val dispatcher = StandardTestDispatcher()
    private val store = ViewModelStore()
    private val sessions = SessionManager(object : CredentialStore {
        private var saved: String? = null
        override fun read() = saved
        override fun write(value: String) { saved = value }
        override fun clear() { saved = null }
    })
    private val api = ControlledApi()

    @Before fun setUp() { Dispatchers.setMain(dispatcher) }
    @After fun tearDown() {
        store.clear()
        Dispatchers.resetMain()
    }

    @Test fun `signed out launch automatically loads after sign in`() = runTest(dispatcher) {
        val model = model()
        runCurrent()
        assertEquals(DashboardData(), model.uiState.value.dashboardData)
        assertTrue(api.peopleRequests.isEmpty())

        signIn(1)
        runCurrent()

        assertEquals(listOf(1L), model.uiState.value.dashboardData.people.map { it.id })
        assertFalse(model.uiState.value.isLoading)
        assertNull(model.uiState.value.errorMessage)
    }

    @Test fun `logout clears data selection and messages before another account signs in`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        model.selectPerson(1)
        model.recordDose(model.uiState.value.dashboardData.schedules.single())
        runCurrent()
        assertNotNull(model.uiState.value.actionSuccessMessage)

        val main = MainViewModel(sessions, api)
        store.put("main", main)
        main.logout()
        runCurrent()

        assertCleared(model.uiState.value)
        signIn(2)
        assertCleared(model.uiState.value)
        runCurrent()
        assertEquals(listOf(2L), model.uiState.value.dashboardData.people.map { it.id })
        assertNull(model.uiState.value.dashboardData.selectedPerson)
        assertNull(model.uiState.value.dashboardData.selectedPersonId)
    }

    @Test fun `account household server and new login each synchronously reset the session`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        val identities = listOf(
            Triple(2L, 1L, "https://one.example/"),
            Triple(2L, 2L, "https://one.example/"),
            Triple(2L, 2L, "https://two.example/"),
            Triple(2L, 2L, "https://two.example/")
        )
        identities.forEach { (account, household, server) ->
            model.selectPerson(model.uiState.value.dashboardData.people.single().id)
            signIn(account, household, server)
            assertCleared(model.uiState.value)
            runCurrent()
            assertEquals(account, model.uiState.value.dashboardData.people.single().id)
            assertNull(model.uiState.value.dashboardData.selectedPersonId)
            assertEquals(server to household, api.peopleRequests.last())
        }
    }

    @Test fun `late cancellation ignoring load cannot repopulate the next session`() = runTest(dispatcher) {
        signIn(1)
        api.delayPeople = true
        val model = model()
        runCurrent()
        val oldLoad = api.peopleJob!!
        signIn(2)
        assertTrue(oldLoad.isCancelled)
        runCurrent()
        val nextState = model.uiState.value

        api.peopleContinuation!!.resume(ApiResult.Success(listOf(PersonDto(id = 1, name = "Old person"))))
        runCurrent()

        assertTrue(api.oldPeopleReturned)
        assertEquals(nextState, model.uiState.value)
        assertEquals(2L, model.uiState.value.dashboardData.people.single().id)
    }

    @Test fun `late cancellation ignoring dose success cannot alter the next session`() = runTest(dispatcher) {
        assertLateDoseIgnored(ApiResult.Success(MedicationTakeDto(id = 100, personId = 1)))
    }

    @Test fun `late cancellation ignoring dose error cannot alter the next session`() = runTest(dispatcher) {
        assertLateDoseIgnored(ApiResult.Error("old", "Old session error"))
    }

    @Test fun `late cancellation ignoring dose network error cannot alter the next session`() = runTest(dispatcher) {
        assertLateDoseIgnored(ApiResult.NetworkError(IllegalStateException("Old network failure")))
    }

    @Test fun `render projection hides prior dashboard and profile before observers catch up`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        model.selectPerson(1)
        val previouslyCollectedState = model.uiState.value
        assertNotNull(previouslyCollectedState.dashboardData.selectedPerson)

        sessions.clearSession()
        assertCleared(previouslyCollectedState.forSession(sessions.sessionState.value))
        signIn(2)
        assertCleared(previouslyCollectedState.forSession(sessions.sessionState.value))
        runCurrent()
        assertEquals(model.uiState.value, model.uiState.value.forSession(sessions.sessionState.value))
    }

    @Test fun `cleared view model cancels requests and releases its session observer`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        api.delayPeople = true
        runCurrent()
        val oldLoad = api.peopleJob!!
        store.clear()
        val clearedState = model.uiState.value
        signIn(2)
        api.peopleContinuation!!.resume(ApiResult.Success(emptyList()))
        runCurrent()
        assertTrue(oldLoad.isCancelled)
        assertEquals(clearedState, model.uiState.value)
        assertEquals(1, api.peopleRequests.size)
    }

    @Test fun `rapid sign out and identical sign in invalidate the old dose result`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        val oldRevision = sessions.sessionState.value.revision
        api.delayDose = true
        model.recordDose(model.uiState.value.dashboardData.schedules.single())
        runCurrent()

        sessions.clearSession()
        assertCleared(model.uiState.value)
        signIn(1)
        assertNotEquals(oldRevision, sessions.sessionState.value.revision)
        assertCleared(model.uiState.value)
        runCurrent()
        val nextState = model.uiState.value
        api.doseContinuation!!.resume(ApiResult.Success(MedicationTakeDto(id = 100)))
        runCurrent()

        assertTrue(api.oldDoseReturned)
        assertEquals(nextState, model.uiState.value)
        assertEquals(2, api.peopleRequests.size)
    }

    @Test fun `callbacks from an old screen cannot change or submit the new session`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        val oldRevision = sessions.sessionState.value.revision
        signIn(1, household = 2)
        runCurrent()
        val schedule = model.uiState.value.dashboardData.schedules.single()
        model.recordDose(schedule)
        runCurrent()
        val nextState = model.uiState.value
        val requests = api.peopleRequests.size
        val doses = api.doseRequests

        model.selectPerson(1, oldRevision)
        model.clearMessages(oldRevision)
        model.refresh(oldRevision)
        model.recordDose(schedule, oldRevision)
        runCurrent()

        assertEquals(nextState, model.uiState.value)
        assertEquals(requests, api.peopleRequests.size)
        assertEquals(doses, api.doseRequests)
    }

    @Test fun `cancelled refresh cannot clear a later session with a load error`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        api.delayPeople = true
        model.refresh()
        runCurrent()
        assertTrue(model.uiState.value.isRefreshing)
        signIn(2)
        runCurrent()
        val nextState = model.uiState.value
        api.peopleContinuation!!.resumeWith(Result.failure(IllegalStateException("Old load failure")))
        runCurrent()

        assertEquals(nextState, model.uiState.value)
        assertNull(model.uiState.value.errorMessage)
    }

    @Test fun `logout clears locally before remote revoke and late completion cannot sign out the next account`() = runTest(dispatcher) {
        assertLateLogoutIgnored(fail = false)
    }

    @Test fun `late logout failure cannot clear or change the next accounts auth screen`() = runTest(dispatcher) {
        assertLateLogoutIgnored(fail = true)
    }

    @Test fun `logout callback from an old screen cannot sign out the current session`() = runTest(dispatcher) {
        signIn(1)
        val oldRevision = sessions.sessionState.value.revision
        val main = MainViewModel(sessions, api)
        store.put("main", main)
        signIn(2)
        val nextSession = sessions.sessionState.value

        main.logout(oldRevision)
        runCurrent()

        assertEquals(nextSession, sessions.sessionState.value)
        assertTrue(api.logoutTokens.isEmpty())
    }

    private suspend fun kotlinx.coroutines.test.TestScope.assertLateLogoutIgnored(fail: Boolean) {
        signIn(1)
        val model = model()
        val main = MainViewModel(sessions, api)
        store.put("main", main)
        runCurrent()
        api.delayLogout = true
        main.logout()
        runCurrent()
        assertFalse(sessions.sessionState.value.isLoggedIn)
        assertCleared(model.uiState.value)

        signIn(2)
        runCurrent()
        val nextSession = sessions.sessionState.value
        val nextDashboard = model.uiState.value
        val nextAuth = main.uiState.value
        if (fail) {
            api.logoutContinuation!!.resumeWith(Result.failure(IllegalStateException("Old revoke failed")))
        } else {
            api.logoutContinuation!!.resume(ApiResult.Success(Unit))
        }
        runCurrent()

        assertEquals(nextSession, sessions.sessionState.value)
        assertEquals(nextDashboard, model.uiState.value)
        assertEquals(nextAuth, main.uiState.value)
        assertEquals(listOf("token-1"), api.logoutTokens)
    }

    private fun kotlinx.coroutines.test.TestScope.assertLateDoseIgnored(result: ApiResult<MedicationTakeDto>) {
        signIn(1)
        val model = model()
        runCurrent()
        api.delayDose = true
        model.recordDose(model.uiState.value.dashboardData.schedules.single())
        runCurrent()
        val oldDose = api.doseJob!!
        signIn(2)
        assertTrue(oldDose.isCancelled)
        runCurrent()
        val nextState = model.uiState.value
        val requests = api.peopleRequests.size

        api.doseContinuation!!.resume(result)
        runCurrent()

        assertTrue(api.oldDoseReturned)
        assertEquals(nextState, model.uiState.value)
        assertEquals(requests, api.peopleRequests.size)
    }

    private fun model() = DashboardViewModel(sessions, api).also { store.put("dashboard", it) }

    @Test fun `mobile login keeps the same token when choosing and switching households`() = runTest(dispatcher) {
        val main = MainViewModel(sessions, api).also { store.put("main", it) }
        api.households = listOf(HouseholdChoice(1, "Home", "owner"), HouseholdChoice(2, "Other", "member"))
        main.completeMobileLogin(SessionPayload("account-token", refreshToken = "account-refresh"), "https://one.example/")
        runCurrent()

        assertTrue(sessions.sessionState.value.isLoggedIn)
        assertNull(sessions.sessionState.value.household)
        main.selectHousehold(1)
        runCurrent()
        assertEquals("account-token", sessions.sessionState.value.accessToken)
        assertEquals(1L, sessions.sessionState.value.household?.id)
        main.showHouseholds()
        runCurrent()
        main.selectHousehold(2)
        runCurrent()
        assertEquals("account-token", sessions.sessionState.value.accessToken)
        assertEquals(2L, sessions.sessionState.value.household?.id)
        assertTrue(api.householdSelectionRequests.isEmpty())
    }

    @Test fun `mobile login supports no households and selects a sole household`() = runTest(dispatcher) {
        val main = MainViewModel(sessions, api).also { store.put("main", it) }
        main.completeMobileLogin(SessionPayload("account-token", refreshToken = "account-refresh"), "https://one.example/")
        runCurrent()
        assertTrue(sessions.sessionState.value.isLoggedIn)
        assertEquals(emptyList<HouseholdChoice>(), main.uiState.value.householdSelection?.households)

        api.households = listOf(HouseholdChoice(7, "Only household", "member"))
        main.showHouseholds()
        runCurrent()
        assertEquals(7L, sessions.sessionState.value.household?.id)
        assertEquals("account-token", sessions.sessionState.value.accessToken)
    }

    @Test fun `signed in without household does not refresh pause controller or fetch household data`() = runTest(dispatcher) {
        var pauseCalls = 0
        val gateway = object : MedicationPauseGateway {
            override suspend fun supported(session: io.damacus.medtracker.data.AppSession): ApiResult<Boolean> {
                pauseCalls += 1
                return ApiResult.Success(true)
            }
            override suspend fun sources(session: io.damacus.medtracker.data.AppSession): ApiResult<List<PauseSource>> {
                pauseCalls += 1
                return ApiResult.Success(emptyList())
            }
            override suspend fun history(session: io.damacus.medtracker.data.AppSession, source: PauseSource): ApiResult<List<PausePeriod>> = error("Not used")
            override suspend fun pause(session: io.damacus.medtracker.data.AppSession, source: PauseSource, reason: PauseReason, note: String, requestId: String): ApiResult<PausePeriod> = error("Not used")
            override suspend fun resume(session: io.damacus.medtracker.data.AppSession, periodId: String): ApiResult<PausePeriod> = error("Not used")
        }
        sessions.saveSession(
            SessionPayload("token-1", refreshToken = "refresh-1", me = UserDto(id = 1), household = null),
            "https://one.example/"
        )
        val model = DashboardViewModel(sessions, api, gateway).also { store.put("dashboard-no-hh", it) }
        runCurrent()

        assertNull(model.uiState.value.pauseController)
        assertEquals(0, pauseCalls)
        assertTrue(api.peopleRequests.isEmpty())
    }

    @Test fun `dashboard refresh does not automatically call AI suggestions`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        model.refresh()
        runCurrent()

        assertEquals(0, api.aiSuggestionRequests)
    }

    @Test fun `owner arriving after household selection enables recording after reconciliation`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded)
        signIn(1)
        val model = model()
        runCurrent()
        sessions.selectHousehold(sessions.sessionState.value.revision, HouseholdDto(id = 1))
        runCurrent()
        assertFalse(model.uiState.value.canReview(asNeeded))
        val selected = sessions.sessionState.value
        sessions.updatePayload(selected.revision, selected.sessionPayload!!.copy(me = UserDto(id = 1)))
        runCurrent()
        assertTrue(model.uiState.value.canReview(asNeeded))
    }

    @Test fun `pause after owner arrival cannot lose the active owner`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded)
        signIn(1)
        val fixture = MedicationPauseControllerTest()
        val gateway = fixture.FakeGateway(paused = true)
        val model = DashboardViewModel(sessions, api, pauseGateway = gateway)
        store.put("dashboard", model)
        sessions.selectHousehold(sessions.sessionState.value.revision, HouseholdDto(id = 1))
        runCurrent()
        val selected = sessions.sessionState.value
        sessions.updatePayload(selected.revision, selected.sessionPayload!!.copy(me = UserDto(id = 1)))
        runCurrent()
        assertTrue(model.uiState.value.canReview(asNeeded))
        val controller = model.uiState.value.pauseController!!
        val before = api.peopleRequests.size
        controller.resume(controller.state.value.sources.single())
        gateway.paused = false
        gateway.result.complete(ApiResult.Success(fixture.period.copy(endedAt = "2026-09-08T13:00:00Z")))
        runCurrent()
        assertEquals(before + 1, api.peopleRequests.size)
        assertTrue(model.uiState.value.canReview(asNeeded))
    }

    @Test fun `missing location labels prevent an ambiguous choice`() = runTest(dispatcher) {
        val row = asNeeded.copy(stockIds = listOf(1L, 2L))
        api.assignments = listOf(row)
        signIn(1)
        val model = model()
        runCurrent()
        assertFalse(model.uiState.value.canReview(row))
    }

    @Test fun `rejected prescription triggers fresh assignment load`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded)
        api.rejection = ApiResult.Error("dose_changed", "Private details", 409)
        signIn(1)
        val model = model()
        runCurrent()
        val revision = sessions.sessionState.value.revision
        model.reviewAsNeeded(asNeeded, revision)
        api.assignments = listOf(asNeeded.copy(amount = "1"))
        model.confirmAsNeeded(revision)
        runCurrent()
        assertEquals("1", model.uiState.value.asNeeded.single().amount)
        assertFalse(model.uiState.value.canReview(asNeeded))
    }

    @Test fun `only history for the same owner and source clears a pending record`() = runTest(dispatcher) {
        signIn(1)
        val owner = sessions.sessionState.value.owner!!
        val markers = PendingTakeStore()
        val record = RecordDosePayload("id", "person_medication", "17", "time")
        assertTrue(markers.reserve(owner, UnconfirmedTake(asNeeded, record)))
        val take = MedicationTakeDto(clientUuid = "id", personMedicationId = 17)
        assertTrue(markers.reconcile(owner.copy(accountId = 2), listOf(take)).isEmpty())
        assertEquals(1, markers.reconcile(owner, listOf(take.copy(personMedicationId = 18))).size)
        assertTrue(markers.reconcile(owner, listOf(take)).isEmpty())
    }

    @Test fun `failed marker write prevents transport`() = runTest(dispatcher) {
        signIn(1)
        val parent = java.io.File.createTempFile("take", ".json")
        val file = parent.resolve("pending.json")
        api.assignments = listOf(asNeeded)
        val model = DashboardViewModel(sessions, api, pendingStore = PendingTakeStore(file, dispatcher))
        store.put("dashboard", model)
        runCurrent()
        val revision = sessions.sessionState.value.revision
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertTrue(api.requests.isEmpty())
        assertTrue(model.uiState.value.pendingUnavailable)
        parent.delete()
    }

    @Test fun `multiple supplies require a choice and restart preserves the exact request`() = runTest(dispatcher) {
        val file = java.io.File.createTempFile("take", ".json").also { it.delete() }
        val row = asNeeded.copy(stockIds = listOf(1L, 2L))
        api.assignments = listOf(row)
        api.failDoseWithNetworkError = true
        api.extraSupply = true
        signIn(1)
        val revision = sessions.sessionState.value.revision
        fun restart() = DashboardViewModel(sessions, api, pendingStore = PendingTakeStore(file, dispatcher))
            .also { store.put("dashboard", it) }
        val first = restart()
        runCurrent()
        first.reviewAsNeeded(row, revision)
        for (choice in listOf(null, 3L)) {
            first.confirmAsNeeded(revision, choice)
            runCurrent()
            assertTrue(api.requests.isEmpty())
        }
        first.confirmAsNeeded(revision, 2L)
        runCurrent()
        val sent = api.requests.single()
        assertEquals(2L, sent.stockId)
        assertEquals(1L, sent.expectedPersonId)
        assertEquals(1L, sent.expectedMedicationId)
        assertEquals("2", sent.expectedAmount)
        val next = restart()
        runCurrent()
        assertEquals(sent, next.uiState.value.uncertainTakes[17L]?.request)
        next.reviewAsNeeded(row, revision)
        next.confirmAsNeeded(revision, 1L)
        runCurrent()
        assertEquals(listOf(sent, sent), api.requests)
        signIn(2)
        runCurrent()
        assertTrue(next.uiState.value.uncertainTakes.isEmpty())
        file.delete()
    }

    @Test fun `unreadable pending state prevents another dose`() = runTest(dispatcher) {
        val file = java.io.File.createTempFile("take", ".json").also { it.writeText("broken") }
        api.assignments = listOf(asNeeded)
        signIn(1)
        val model = DashboardViewModel(sessions, api, pendingStore = PendingTakeStore(file, dispatcher))
        store.put("dashboard", model)
        runCurrent()
        val revision = sessions.sessionState.value.revision
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertTrue(api.requests.isEmpty())
        assertNotNull(model.uiState.value.errorMessage)
        file.delete()
    }

    private val asNeeded = AsNeededMedicine(17, 1, 1, "2", "drops", 3, "4", true)

    @Test fun `as needed confirms once with the assignment and reconciles after success`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded)
        signIn(1)
        val model = model()
        runCurrent()
        val revision = sessions.sessionState.value.revision
        assertEquals(listOf(asNeeded), model.uiState.value.asNeeded)
        model.reviewAsNeeded(asNeeded, revision)
        assertTrue(api.requests.isEmpty())
        model.confirmAsNeeded(revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        val sent = api.requests.single()
        assertEquals("person_medication", sent.sourceType)
        assertEquals("17", sent.sourceId)
        assertEquals("drops", sent.doseUnit)
        assertEquals(2.0, sent.doseAmount!!, 0.0)
        assertNull(model.uiState.value.asNeededReview)
        assertEquals(2, api.peopleRequests.size)
    }

    @Test fun `rate limited retry preserves the original uncertain submission`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded)
        api.failDoseWithNetworkError = true
        signIn(1)
        val model = model()
        runCurrent()
        val revision = sessions.sessionState.value.revision
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertEquals(api.requests.single(), model.uiState.value.uncertainTakes[17L]?.request)
        api.failDoseWithNetworkError = false
        api.rejection = ApiResult.Error("rate_limited", "Private details", 429)
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertEquals(2, api.requests.size)
        assertEquals(api.requests.first(), api.requests.last())
        assertEquals(api.requests.first(), model.uiState.value.uncertainTakes[17L]?.request)
        api.rejection = null
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertEquals(3, api.requests.size)
        assertEquals(1, api.requests.distinct().size)
        assertTrue(model.uiState.value.uncertainTakes.isEmpty())
    }

    @Test fun `uncertain retry is blocked if the assignment changes medicine`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded)
        api.failDoseWithNetworkError = true
        signIn(1)
        val model = model()
        runCurrent()
        val revision = sessions.sessionState.value.revision
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        val reassigned = asNeeded.copy(medicationId = 2)
        val state = model.uiState.value
        val changed = state.copy(
            asNeeded = listOf(reassigned),
            dashboardData = state.dashboardData.copy(medications = listOf(MedicationDto(2, name = "Another")))
        )
        assertFalse(changed.canReview(reassigned))
        assertTrue(state.canReview(asNeeded))
    }

    @Test fun `rejected as needed dose exposes no server details`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded)
        api.rejection = ApiResult.Error("limit", "Private details", 422)
        signIn(1)
        val model = model()
        runCurrent()
        val revision = sessions.sessionState.value.revision
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertTrue(model.uiState.value.uncertainTakes.isEmpty())
        assertFalse(checkNotNull(model.uiState.value.errorMessage).contains("Private details"))
        assertNull(model.uiState.value.actionSuccessMessage)
    }

    @Test fun `as needed refuses stale and denied reviews and drops late responses`() = runTest(dispatcher) {
        api.assignments = listOf(asNeeded, asNeeded.copy(id = 18, canRecord = false))
        signIn(1)
        val model = model()
        runCurrent()
        val revision = sessions.sessionState.value.revision
        model.reviewAsNeeded(api.assignments.last(), revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertTrue(api.requests.isEmpty())
        api.delayDose = true
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        signIn(2)
        runCurrent()
        api.doseContinuation!!.resume(ApiResult.Success(MedicationTakeDto(id = 100)))
        runCurrent()
        model.reviewAsNeeded(asNeeded, revision)
        model.confirmAsNeeded(revision)
        runCurrent()
        assertEquals(1, api.requests.size)
        assertNull(model.uiState.value.actionSuccessMessage)
        assertNull(model.uiState.value.asNeededReview)
    }

    @Test fun `today shows each dose and excludes tomorrow`() = runTest(dispatcher) {
        val today = java.time.LocalDate.now()
        api.doseOccurrences = listOf(
            DoseOccurrenceDto("later", 1, "open", false, windowStartsOn = today.toString()),
            DoseOccurrenceDto("earlier", 1, "taken", true, windowStartsOn = today.toString()),
            DoseOccurrenceDto("next", 1, "open", false, windowStartsOn = today.plusDays(1).toString())
        )
        signIn(1)
        val model = model()
        runCurrent()
        assertEquals(2, model.uiState.value.displayScheduleItems.size)
    }

    @Test fun `empty occurrence response does not invent a dose`() = runTest(dispatcher) {
        signIn(1)
        val model = model()
        runCurrent()
        assertTrue(model.uiState.value.displayScheduleItems.isEmpty())
    }

    @Test fun `timeline uses the selected occurrence for every outcome and rejects stale taps`() = runTest(dispatcher) {
        api.doseOccurrences = listOf(
            DoseOccurrenceDto("first", 1, "open", true),
            DoseOccurrenceDto("second", 1, "open", true)
        )
        signIn(1)
        val model = model()
        runCurrent()
        fun second() = model.uiState.value.displayScheduleItems.single { it.occurrence.key == "second" }
        val original = second()
        model.recordDoseNotTaken(original.schedule, "other", "", selection = original)
        runCurrent()
        assertEquals(DoseStatus.NOT_TAKEN, second().status)
        model.recordDose(original.schedule, selection = original)
        runCurrent()
        assertTrue(api.occurrenceTakeCalls.isEmpty())
        model.reopenDose(original.schedule, selection = second())
        runCurrent()
        assertTrue(second().isDueNow)
        model.recordDose(original.schedule, selection = second())
        runCurrent()
        assertEquals("second", api.occurrenceTakeCalls.single().first)
        assertEquals(DoseStatus.TAKEN, second().status)
        assertEquals("first", model.uiState.value.displayScheduleItems.single { it.isDueNow }.occurrence.key)
    }

    @Test fun `dashboard uses dose occurrence due status and supports not taken and reopen`() = runTest(dispatcher) {
        api.doseOccurrences = listOf(
            DoseOccurrenceDto(key = "occ-1", scheduleId = 1L, outcome = "open", due = true, etag = "etag-1")
        )
        signIn(1)
        val model = model()
        runCurrent()

        assertTrue(model.uiState.value.displayScheduleItems.single().isDueNow)

        val schedule = model.uiState.value.dashboardData.schedules.single()
        model.recordDoseNotTaken(schedule, "refused", "felt unwell")
        runCurrent()

        assertFalse(model.uiState.value.displayScheduleItems.single().isDueNow)
        assertEquals("not_taken", model.uiState.value.doseOccurrencesByScheduleId[1L]?.outcome)
        assertNotNull(model.uiState.value.actionSuccessMessage)

        model.reopenDose(schedule)
        runCurrent()

        assertTrue(model.uiState.value.displayScheduleItems.single().isDueNow)
        assertEquals("open", model.uiState.value.doseOccurrencesByScheduleId[1L]?.outcome)
    }

    @Test fun `not taken occurrence corrected to taken sends occurrence key and etag`() = runTest(dispatcher) {
        api.doseOccurrences = listOf(
            DoseOccurrenceDto(key = "occ-1", scheduleId = 1L, outcome = "not_taken", due = false, etag = "etag-not-taken")
        )
        signIn(1)
        val model = model()
        runCurrent()

        val schedule = model.uiState.value.dashboardData.schedules.single()
        model.recordDose(schedule)
        runCurrent()

        assertEquals(listOf("occ-1" to "etag-not-taken"), api.occurrenceTakeCalls)
        assertEquals("taken", model.uiState.value.doseOccurrencesByScheduleId[1L]?.outcome)
        assertFalse(model.uiState.value.displayScheduleItems.single().isDueNow)
    }

    @Test fun `failed occurrence refresh and a confirmed empty schedule have distinct states`() = runTest(dispatcher) {
        signIn(1)
        api.occurrenceFailure = ApiResult.NetworkError(java.io.IOException("Offline"))
        val model = model()
        assertNull(model.uiState.value.failedOccurrenceScheduleIds)
        runCurrent()
        assertEquals(setOf(1L), model.uiState.value.failedOccurrenceScheduleIds)
        api.occurrenceFailure = ApiResult.Error("forbidden", "Access revoked", 403)
        model.refresh()
        runCurrent()
        assertEquals(emptySet<Long>(), model.uiState.value.failedOccurrenceScheduleIds)
        model.clearMessages()
        assertNull(model.uiState.value.widgetSummary(java.time.Instant.now(), java.time.ZoneId.systemDefault(), true))
        api.occurrenceFailure = null
        model.refresh()
        runCurrent()
        assertEquals(emptySet<Long>(), model.uiState.value.failedOccurrenceScheduleIds)
        assertTrue(model.uiState.value.upcomingDoseOccurrences.isEmpty())
    }

    @Test fun `offline save failure clears the busy state and allows another dose action`() = runTest(dispatcher) {
        val queue = OfflineQueueRepository(object : OfflineQueueStore {
            override fun load() = emptyList<OfflineMutation>()
            override fun save(mutations: List<OfflineMutation>) {
                throw java.io.IOException("Disk full")
            }
        })
        signIn(1)
        val model = DashboardViewModel(sessions, api, offlineQueueRepository = queue).also { store.put("dashboard", it) }
        runCurrent()
        val schedule = model.uiState.value.dashboardData.schedules.single()
        api.failDoseWithNetworkError = true
        model.recordDose(schedule)
        runCurrent()

        assertNull(model.uiState.value.takingScheduleId)
        assertEquals("Could not save this dose offline. Check its status when you reconnect.", model.uiState.value.errorMessage)
        assertNull(model.uiState.value.actionSuccessMessage)
        assertEquals(0, queue.pendingCount())

        api.failDoseWithNetworkError = false
        model.recordDose(schedule)
        runCurrent()
        assertNull(model.uiState.value.errorMessage)
        assertNotNull(model.uiState.value.actionSuccessMessage)
    }

    @Test fun `overlapping reconnects replay each queued dose once with its original ID`() = runTest(dispatcher) {
        val queue = OfflineQueueRepository()
        signIn(1)
        val model = DashboardViewModel(sessions, api, offlineQueueRepository = queue).also { store.put("dashboard", it) }
        runCurrent()
        val schedule = model.uiState.value.dashboardData.schedules.single()
        api.failDoseWithNetworkError = true
        model.recordDose(schedule)
        runCurrent()
        val firstId = queue.pendingMutations.value.single().id

        api.failDoseWithNetworkError = false
        api.delayDose = true
        model.flushOfflineQueue()
        runCurrent()
        val firstReplay = checkNotNull(api.doseContinuation)
        api.delayDose = false
        model.flushOfflineQueue()
        runCurrent()

        api.failDoseWithNetworkError = true
        model.recordDose(schedule)
        runCurrent()
        val secondId = queue.pendingMutations.value.last().id
        api.failDoseWithNetworkError = false
        firstReplay.resume(ApiResult.Success(MedicationTakeDto(id = 99)))
        runCurrent()

        assertEquals(listOf(firstId, firstId, secondId, secondId), api.doseRequestIds)
        assertEquals(0, queue.pendingCount())
    }

    @Test fun `taper uses the occurrence date for review and offline replay`() = runTest(dispatcher) {
        val day = java.time.LocalDate.now()
        api.steps = listOf(io.medtracker.client.models.ScheduleTaperStep(day, day, doseAmount = "0.5", doseUnit = "mg"))
        api.doseOccurrences = listOf(DoseOccurrenceDto("step", 1, "open", true, windowStartsOn = day.toString(), etag = "step-1"))
        val queue = OfflineQueueRepository()
        signIn(1)
        val model = DashboardViewModel(sessions, api, offlineQueueRepository = queue).also { store.put("dashboard", it) }
        runCurrent()
        val selected = model.uiState.value.displayScheduleItems.single()
        assertEquals(0.5, selected.schedule.doseAmount!!, 0.0)
        assertEquals("mg", selected.schedule.doseUnit)
        api.failDoseWithNetworkError = true
        model.recordDose(selected.schedule, selection = selected)
        runCurrent()
        assertEquals(1, queue.pendingCount())
        api.failDoseWithNetworkError = false
        model.flushOfflineQueue()
        runCurrent()
        assertEquals(listOf(0.5, 0.5), api.sentAmounts)
        assertEquals(0, queue.pendingCount())
    }

    @Test fun `offline dose replays only for its original server account and household`() = runTest(dispatcher) {
        val queue = OfflineQueueRepository()
        signIn(1)
        val model = DashboardViewModel(sessions, api, offlineQueueRepository = queue).also { store.put("dashboard-offline", it) }
        runCurrent()

        api.failDoseWithNetworkError = true
        val schedule = model.uiState.value.dashboardData.schedules.single()
        model.recordDose(schedule)
        runCurrent()

        assertEquals(1, queue.pendingCount())
        assertEquals("Saved dose offline; will sync when reconnected", model.uiState.value.actionSuccessMessage)

        api.failDoseWithNetworkError = false
        signIn(1, household = 2)
        runCurrent()
        model.flushOfflineQueue()
        runCurrent()
        assertEquals(1, queue.pendingCount())
        signIn(2)
        runCurrent()
        model.flushOfflineQueue()
        runCurrent()
        assertEquals(1, queue.pendingCount())
        signIn(1, server = "https://two.example/")
        runCurrent()
        model.flushOfflineQueue()
        runCurrent()
        assertEquals(1, queue.pendingCount())
        signIn(1)
        runCurrent()
        model.flushOfflineQueue()
        runCurrent()

        assertEquals(0, queue.pendingCount())
        assertEquals(2, api.doseRequests)
    }

    @Test fun `requestAiSuggestions fetches on demand only after explicit opt in`() = runTest(dispatcher) {
        api.aiSuggestionResponse = AiSuggestionDto(title = "Evening Routine", text = "Consider shifting vitamin D to breakfast.")
        signIn(1)
        val model = model()
        runCurrent()

        assertEquals(0, api.aiSuggestionRequests)
        assertFalse(model.uiState.value.aiSuggestionsRequested)
        assertTrue(model.uiState.value.dashboardData.aiSuggestions.isEmpty())

        model.requestAiSuggestions()
        runCurrent()

        assertEquals(1, api.aiSuggestionRequests)
        assertTrue(model.uiState.value.aiSuggestionsRequested)
        assertEquals("Evening Routine", model.uiState.value.dashboardData.aiSuggestions.single().title)
    }

    private fun signIn(account: Long, household: Long = 1, server: String = "https://one.example/") {
        sessions.saveSession(
            SessionPayload("token-$account", refreshToken = "refresh-$account", me = UserDto(id = account), household = HouseholdDto(id = household)),
            server
        )
    }

    private fun assertCleared(state: DashboardUiState) {
        assertEquals(DashboardData(), state.dashboardData)
        assertNull(state.takingScheduleId)
        assertNull(state.errorMessage)
        assertNull(state.actionSuccessMessage)
        assertFalse(state.isRefreshing)
    }

    private class ControlledApi : MedTrackerApi {
        var households: List<HouseholdChoice> = emptyList()
        override suspend fun getHouseholds(baseUrl: String, accessToken: String) = ApiResult.Success(households)
        val peopleRequests = mutableListOf<Pair<String, Long>>()
        var delayPeople = false
        var extraSupply = false
        var assignments = emptyList<AsNeededMedicine>()
        val requests = mutableListOf<RecordDosePayload>()
        var rejection: ApiResult.Error? = null
        override suspend fun getAsNeeded(baseUrl: String, accessToken: String, householdId: Long) =
            ApiResult.Success(assignments)
        var delayDose = false
        var delayLogout = false
        val logoutTokens = mutableListOf<String>()
        val householdSelectionRequests = mutableListOf<Triple<String, String, Long>>()
        var peopleJob: Job? = null
        var doseJob: Job? = null
        var peopleContinuation: Continuation<ApiResult<List<PersonDto>>>? = null
        var doseContinuation: Continuation<ApiResult<MedicationTakeDto>>? = null
        var logoutContinuation: Continuation<ApiResult<Unit>>? = null
        var oldPeopleReturned = false
        var oldDoseReturned = false
        val doseRequestIds = mutableListOf<String>()
        val doseRequests get() = doseRequestIds.size
        var aiSuggestionRequests = 0
        var aiSuggestionResponse: AiSuggestionDto? = null
        var failDoseWithNetworkError = false
        var occurrenceFailure: ApiResult<List<DoseOccurrenceDto>>? = null
        var doseOccurrences: List<DoseOccurrenceDto> = emptyList()
        val sentAmounts = mutableListOf<Double?>()
        var steps = emptyList<io.medtracker.client.models.ScheduleTaperStep>()
        val occurrenceTakeCalls = mutableListOf<Pair<String, String?>>()

        override suspend fun getAiMedicationSuggestions(baseUrl: String, accessToken: String, householdId: Long): ApiResult<AiSuggestionDto?> {
            aiSuggestionRequests += 1
            return ApiResult.Success(aiSuggestionResponse)
        }

        override suspend fun takeScheduleDoseOccurrence(
            baseUrl: String,
            accessToken: String,
            householdId: Long,
            scheduleId: Long,
            occurrenceKey: String,
            takenAt: String,
            clientUuid: String,
            doseAmount: Double?,
            etag: String?
        ): ApiResult<DoseOccurrenceDto> {
            sentAmounts.add(doseAmount)
            occurrenceTakeCalls.add(occurrenceKey to etag)
            if (failDoseWithNetworkError) return ApiResult.NetworkError(java.io.IOException("Offline"))
            val updated = DoseOccurrenceDto(
                key = occurrenceKey,
                scheduleId = scheduleId,
                outcome = "taken",
                due = false,
                etag = "etag-taken"
            )
            doseOccurrences = doseOccurrences.filterNot { it.key == occurrenceKey } + updated
            return ApiResult.Success(updated)
        }

        override suspend fun getScheduleDoseOccurrences(
            baseUrl: String,
            accessToken: String,
            householdId: Long,
            scheduleId: Long,
            startDate: String,
            endDate: String
        ): ApiResult<List<DoseOccurrenceDto>> =
            occurrenceFailure ?: ApiResult.Success(doseOccurrences.filter { it.scheduleId == scheduleId })

        override suspend fun recordScheduleDoseNotTaken(
            baseUrl: String,
            accessToken: String,
            householdId: Long,
            scheduleId: Long,
            occurrenceKey: String,
            reason: String,
            note: String?
        ): ApiResult<DoseOccurrenceDto> {
            val updated = DoseOccurrenceDto(
                key = occurrenceKey,
                scheduleId = scheduleId,
                outcome = "not_taken",
                due = false,
                etag = "etag-not-taken",
                reason = reason,
                note = note
            )
            doseOccurrences = doseOccurrences.filterNot { it.scheduleId == scheduleId } + updated
            return ApiResult.Success(updated)
        }

        override suspend fun reopenScheduleDoseOccurrence(
            baseUrl: String,
            accessToken: String,
            householdId: Long,
            scheduleId: Long,
            occurrenceKey: String,
            etag: String
        ): ApiResult<DoseOccurrenceDto> {
            val updated = DoseOccurrenceDto(
                key = occurrenceKey,
                scheduleId = scheduleId,
                outcome = "open",
                due = true,
                etag = "etag-reopened"
            )
            doseOccurrences = doseOccurrences.filterNot { it.scheduleId == scheduleId } + updated
            return ApiResult.Success(updated)
        }

        override suspend fun getPeople(baseUrl: String, accessToken: String, householdId: Long): ApiResult<List<PersonDto>> {
            peopleRequests.add(baseUrl to householdId)
            if (delayPeople && accessToken == "token-1") {
                peopleJob = currentCoroutineContext()[Job]
                val result = suspendCoroutine<ApiResult<List<PersonDto>>> { peopleContinuation = it }
                oldPeopleReturned = true
                return result
            }
            val id = accessToken.substringAfter("token-").toLongOrNull() ?: 1L
            return ApiResult.Success(listOf(PersonDto(id = id, name = "Person $id")))
        }

        override suspend fun getMedications(baseUrl: String, accessToken: String, householdId: Long) =
            ApiResult.Success(listOf(MedicationDto(id = householdId, name = "Medication $accessToken", locationId = if (extraSupply) 11 else null)) + if (extraSupply) listOf(MedicationDto(2, name = "Other", locationId = 12)) else emptyList())
        override suspend fun getSchedules(baseUrl: String, accessToken: String, householdId: Long) =
            ApiResult.Success(listOf(ScheduleDto(id = accessToken.substringAfter("token-").toLongOrNull() ?: 1L,
                doseAmount = if (steps.isEmpty()) null else 1.0, taperSteps = steps)))
        override suspend fun getMedicationTakes(baseUrl: String, accessToken: String, householdId: Long) =
            ApiResult.Success(listOf(MedicationTakeDto(id = accessToken.substringAfter("token-").toLongOrNull() ?: 1L)))
        override suspend fun recordDose(baseUrl: String, accessToken: String, householdId: Long, request: RecordDosePayload): ApiResult<MedicationTakeDto> {
            requests.add(request)
            rejection?.let { return it }
            doseRequestIds.add(request.clientUuid)
            if (failDoseWithNetworkError) return ApiResult.NetworkError(java.io.IOException("Offline"))
            if (delayDose) {
                doseJob = currentCoroutineContext()[Job]
                val result = suspendCoroutine<ApiResult<MedicationTakeDto>> { doseContinuation = it }
                oldDoseReturned = true
                return result
            }
            return ApiResult.Success(MedicationTakeDto(id = 99, scheduleId = request.sourceId.toLongOrNull() ?: 1L))
        }

        override suspend fun logout(baseUrl: String, accessToken: String): ApiResult<Unit> {
            logoutTokens.add(accessToken)
            return if (delayLogout) suspendCoroutine { logoutContinuation = it } else ApiResult.Success(Unit)
        }


        override suspend fun getLocations(baseUrl: String, accessToken: String, householdId: Long): ApiResult<List<LocationDto>> =
            ApiResult.Success(if (extraSupply) listOf(LocationDto(11, "Home"), LocationDto(12, "School")) else emptyList())
        override suspend fun getInvitations(baseUrl: String, accessToken: String, householdId: Long): ApiResult<List<HouseholdInvitationDto>> = ApiResult.Success(emptyList())
        override suspend fun createInvitation(baseUrl: String, accessToken: String, householdId: Long, email: String, role: String): ApiResult<HouseholdInvitationDto> = ApiResult.Success(
	        HouseholdInvitationDto(1, email, role)
        )
        override suspend fun createMedication(baseUrl: String, accessToken: String, householdId: Long, locationId: Int, request: CreateMedicationPayload): ApiResult<MedicationDto> = ApiResult.Success(MedicationDto(1, name = request.name))
        override suspend fun recordStockRemoval(baseUrl: String, accessToken: String, householdId: Long, request: RecordStockRemovalPayload): ApiResult<MedicationDto> = ApiResult.Success(MedicationDto(request.medicationId, name = "Med"))
        override suspend fun createSchedule(baseUrl: String, accessToken: String, householdId: Long, request: CreateSchedulePayload): ApiResult<ScheduleDto> = ApiResult.Success(ScheduleDto(1))
        override suspend fun pauseSchedule(baseUrl: String, accessToken: String, householdId: Long, scheduleId: Long): ApiResult<ScheduleDto> = ApiResult.Success(ScheduleDto(scheduleId, paused = true))
        override suspend fun resumeSchedule(baseUrl: String, accessToken: String, householdId: Long, scheduleId: Long): ApiResult<ScheduleDto> = ApiResult.Success(ScheduleDto(scheduleId, paused = false))
    }
}
