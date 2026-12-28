package io.damacus.medtracker.data.api

import io.damacus.medtracker.data.model.HouseholdSelection
import io.damacus.medtracker.data.model.RecordDosePayload
import io.medtracker.client.apis.AccountApi
import io.medtracker.client.apis.HealthEventsApi
import io.medtracker.client.apis.HouseholdApi
import io.medtracker.client.apis.MedicationReviewsApi
import io.medtracker.client.infrastructure.ClientException
import io.medtracker.client.infrastructure.Serializer
import io.medtracker.client.models.MedicationReviewPromptUpdateRequest
import io.medtracker.client.models.MedicationReviewPromptUpdateRequestMedicationReviewPrompt
import io.medtracker.client.models.PersonalScheduleAttributes
import io.medtracker.client.models.UpdatePersonalScheduleRequest
import java.time.LocalDate
import java.time.OffsetDateTime
import java.util.UUID
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class MedTrackerApiContractTest {
    @Test fun scheduleEditsUseServerEtagAndSlotRevision() = runBlocking {
        val baseUrl = server.url("/").toString()
        val uuid = UUID.randomUUID()
        val body = """{"data":{"id":7,"portable_id":"$uuid","person_id":2,"person_portable_id":"$uuid",
            "medication_id":3,"medication_portable_id":"$uuid","dose_amount":"1","dose_unit":"mg","frequency":"daily",
            "dose_cycle":null,"start_date":"2026-01-01","end_date":null,"active":true,"paused":false,"pause_started_at":null,
            "can_manage":true,"notes":null,"updated_at":"2026-01-01T00:00:00Z","max_daily_doses":null,
            "min_hours_between_doses":null,"schedule_type":"daily","schedule_config":{"times":["08:00"]}}}"""
        server.enqueue(MockResponse().setHeader("ETag", "\"rev7\"").setBody(body))
        val edit = (api.readSchedule(baseUrl, "token", 42, 7) as ApiResult.Success).data
        assertEquals("/api/v1/households/42/schedules/7", server.takeRequest().path)
        server.enqueue(MockResponse().setResponseCode(412).setBody("{}"))
        assertTrue(api.editSchedule(baseUrl, "token", 42, 7, edit.etag,
            io.medtracker.client.models.ScheduleAttributes(doseAmount = "2")) is ApiResult.Error)
        val patch = server.takeRequest()
        assertEquals("PATCH", patch.method)
        assertEquals("\"rev7\"", patch.getHeader("If-Match"))
        assertEquals("""{"schedule":{"dose_amount":"2"}}""", patch.body.readUtf8())
        val times = """{"revision":9,"breakfast":"07:30","lunch":"","tea_time":"","bedtime":"22:00"}"""
        server.enqueue(MockResponse().setBody(times))
        val slots = (api.readSlots(baseUrl, "token", 42, 2) as ApiResult.Success).data
        assertEquals("/api/v1/households/42/people/2/dose_slots", server.takeRequest().path)
        server.enqueue(MockResponse().setBody(times))
        assertTrue(api.editSlots(baseUrl, "token", 42, 2, slots) is ApiResult.Success)
        val put = server.takeRequest()
        assertEquals("PUT", put.method)
        assertEquals("Bearer token", put.getHeader("Authorization"))
        assertTrue(put.body.readUtf8().contains("\"revision\":9"))
    }

    @Test fun reviewedTakeCarriesExactDoseAndChosenSupply() = runBlocking {
        for (type in listOf("person_medication", "schedule")) {
            server.enqueue(MockResponse().setResponseCode(409))
            val request = RecordDosePayload(UUID.randomUUID().toString(), type, "7", "2026-03-30T12:00:00Z",
                2.0, "drops", 9, 1, 3, "2.00")
            assertTrue(api.recordDose(server.url("/").toString(), "token", 42, request) is ApiResult.Error)
            val body = server.takeRequest().body.readUtf8()
            for (field in listOf(
                """"expected_person_id":1""", """"expected_medication_id":3""",
                """"expected_effective_amount":"2.00"""", """"expected_effective_unit":"drops"""",
                """"taken_from_medication_id":9""", """"source_type":"$type""""
            )) assertTrue(field, body.contains(field))
        }
    }

    @Test fun asNeededReadsAllPagesAndExcludesRoutinePausedAndInactive() = runBlocking {
        fun assignment(id: Int, kind: String, active: Boolean = true, paused: Boolean = false) = """
            {"id":$id,"portable_id":"${UUID.randomUUID()}","person_id":1,"person_portable_id":"${UUID.randomUUID()}",
             "medication_id":3,"medication_portable_id":"${UUID.randomUUID()}","active":$active,"paused":$paused,
             "eligible_stock_medication_ids":[3,9],"can_manage":false,"can_record":true,"administration_kind":"$kind","dose_amount":"2","dose_unit":"drops",
             "max_daily_doses":3,"min_hours_between_doses":"4","updated_at":"2026-12-01T12:00:00Z"}
        """.trimIndent()
        listOf(
            assignment(1, "routine"), assignment(2, "as_needed", paused = true),
            assignment(3, "as_needed", active = false), assignment(4, "as_needed")
        ).chunked(2).forEachIndexed { index, rows ->
            server.enqueue(MockResponse().setBody(
                """{"data":[${rows.joinToString()}],"meta":{"page":${index + 1},"per_page":2,"total_count":4}}"""
            ))
        }
        val result = api.getAsNeeded(server.url("/").toString(), "access-token", 42) as ApiResult.Success
        assertEquals(listOf(4L), result.data.map { it.id })
        assertEquals(listOf(3L, 9L), result.data.single().stockIds)
        assertEquals(3, result.data.single().dailyLimit)
        assertEquals("4", result.data.single().intervalHours)
        assertTrue(server.takeRequest().path!!.contains("/households/42/person_medications"))
        assertEquals("2", server.takeRequest().requestUrl!!.queryParameter("page"))
    }

    @Test
    fun legacyEpisodesAndDateOnlyUpdatesDecodeWithoutInventingTimes() {
        val events = HealthEventsApi(server.url("/").toString(), OkHttpClient())
        val event = """
            "id":1,"portable_id":"24453bbc-63b5-43f1-a569-77a586a97677",
            "person_id":2,"person_portable_id":"875e3f60-e437-4573-a57a-a26b2571e691",
            "event_kind":"illness","severity":null,"title":"Example","notes":null,
            "started_on":"2026-10-01","ended_on":null,"updated_at":"2026-10-02T10:00:00Z",
            "medication_ids":[],"medication_portable_ids":[]
        """.trimIndent()
        val entry = """
            {"portable_id":"dc563d9a-3bf7-4216-9fb3-d8ed016b7154","body":"Rested",
             "occurred_on":"2026-10-02","occurred_time":null,"time_zone":null,
             "created_at":"2026-10-02T10:00:00Z"}
        """.trimIndent()
        server.enqueue(MockResponse().setBody("""{"data":{$event}}"""))
        server.enqueue(MockResponse().setBody("""{"data":{$event,"entries":[$entry]}}"""))
        assertNull(events.getHealthEvent(1, "1").data.propertyEntries)
        assertNull(server.takeRequest().requestUrl!!.queryParameter("include_entries"))
        val note = events.getHealthEvent(1, "1", includeEntries = true).data.propertyEntries!!.single()
        assertEquals("true", server.takeRequest().requestUrl!!.queryParameter("include_entries"))
        assertEquals("Rested", note.body)
        assertEquals("2026-10-02", note.occurredOn.toString())
        assertNull(note.occurredTime)
        assertNull(note.timeZone)
    }

    private lateinit var server: MockWebServer
    private lateinit var api: GeneratedMedTrackerApi

    @Before fun setUp() {
        server = MockWebServer()
        server.start()
        api = GeneratedMedTrackerApi(OkHttpClient())
    }

    @After fun tearDown() = server.shutdown()

    @Test fun androidReviewLeaseLifecycleUsesTheAcquiredToken() = runBlocking {
        val baseUrl = server.url("/").toString()
        val initialExpiry = "2026-12-12T10:05:00Z"
        val renewedExpiry = "2026-12-12T10:09:00Z"
        enqueueReviewResponse(201, """{"data":{"token":"$leaseToken","etag":"\"review-version\"","expires_at":"$initialExpiry"}}""")
        enqueueReviewResponse(200, """{"data":{"expires_at":"$renewedExpiry"}}""")
        enqueueReviewResponse(200, """{"data":{"released":true}}""")
        enqueueReviewResponse(200, """{"data":{"released":true}}""")

        val acquired = api.acquireMedicationReviewPromptLease(baseUrl, "access-token", reviewHouseholdId, reviewId)
        val lease = (acquired as ApiResult.Success).data
        assertEquals(leaseToken, lease.token)
        assertEquals(reviewVersion, lease.etag)
        assertEquals(OffsetDateTime.parse(initialExpiry), lease.expiresAt)
        val renewed = api.renewMedicationReviewPromptLease(baseUrl, "access-token", reviewHouseholdId, reviewId, lease.token)
        assertEquals(OffsetDateTime.parse(renewedExpiry), (renewed as ApiResult.Success).data.expiresAt)
        val released = api.releaseMedicationReviewPromptLease(baseUrl, "access-token", reviewHouseholdId, reviewId, lease.token)
        assertTrue((released as ApiResult.Success).data.released)
        val abandoned = api.releaseMedicationReviewPromptLease(baseUrl, "access-token", reviewHouseholdId, reviewId)
        assertTrue((abandoned as ApiResult.Success).data.released)

        val acquireRequest = assertReviewRequest("POST", "$reviewPath/lease")
        assertEquals("Bearer access-token", acquireRequest.getHeader("Authorization"))
        assertReviewRequest("POST", "$reviewPath/lease/renew", lease.token)
        assertReviewRequest("DELETE", "$reviewPath/lease", lease.token)
        assertReviewRequest("DELETE", "$reviewPath/lease")
        assertEquals(4, server.requestCount)
    }

    @Test fun generatedReviewWritesSendVersionAndLeaseAndDecodeReviewDates() {
        val http = OkHttpClient()
        val baseUrl = server.url("/api/v1").toString()
        val reviews = MedicationReviewsApi(baseUrl, http)
        val household = HouseholdApi(baseUrl, http)
        val reviewDate = LocalDate.parse("2026-12-12")
        val dated = MedicationReviewPromptUpdateRequest(
            MedicationReviewPromptUpdateRequestMedicationReviewPrompt(reviewedOn = reviewDate)
        )
        val undated = MedicationReviewPromptUpdateRequest(
            MedicationReviewPromptUpdateRequestMedicationReviewPrompt(reviewNote = "Needs follow-up")
        )
        for ((method, write) in listOf(
            "PATCH" to reviews::updateMedicationReviewPrompt,
            "PUT" to reviews::updateMedicationReviewPromptWithPut,
            "PATCH" to household::updateMedicationReviewPrompt,
            "PUT" to household::updateMedicationReviewPromptWithPut
        )) {
            enqueueReviewDocument("\"$reviewDate\"")
            assertEquals(reviewDate, write(reviewHouseholdId, reviewId, reviewVersion, leaseToken, dated).data.reviewedOn)
            assertEquals(
                """{"medication_review_prompt":{"reviewed_on":"$reviewDate"}}""",
                assertReviewRequest(method, reviewPath, leaseToken, reviewVersion).body.readUtf8()
            )

            enqueueReviewDocument("\"$reviewDate\"")
            assertEquals(reviewDate, write(reviewHouseholdId, reviewId, reviewVersion, leaseToken, undated).data.reviewedOn)
            assertEquals(
                """{"medication_review_prompt":{"review_note":"Needs follow-up"}}""",
                assertReviewRequest(method, reviewPath, leaseToken, reviewVersion).body.readUtf8()
            )
        }
        assertEquals(8, server.requestCount)
    }

    @Test fun androidReviewUpdateDistinguishesSettingPreservingAndClearingTheDate() = runBlocking {
        val baseUrl = server.url("/").toString()
        val date = LocalDate.parse("2026-12-12")
        val dated = MedicationReviewPromptUpdateRequest(
            MedicationReviewPromptUpdateRequestMedicationReviewPrompt(reviewedOn = date)
        )
        val undated = MedicationReviewPromptUpdateRequest(
            MedicationReviewPromptUpdateRequestMedicationReviewPrompt(reviewNote = "Needs follow-up")
        )

        for (usePut in listOf(false, true)) {
            val method = if (usePut) "PUT" else "PATCH"
            enqueueReviewDocument("\"$date\"")
            val set = api.updateMedicationReviewPrompt(
                baseUrl, "access-token", reviewHouseholdId, reviewId, reviewVersion, leaseToken, dated, usePut = usePut
            )
            assertEquals(date, (set as ApiResult.Success).data.reviewedOn)
            val setRequest = assertReviewRequest(method, reviewPath, leaseToken, reviewVersion)
            assertEquals("Bearer access-token", setRequest.getHeader("Authorization"))
            assertEquals("""{"medication_review_prompt":{"reviewed_on":"$date"}}""", setRequest.body.readUtf8())

            enqueueReviewDocument("\"$date\"")
            val preserve = api.updateMedicationReviewPrompt(
                baseUrl, "access-token", reviewHouseholdId, reviewId, reviewVersion, leaseToken, undated, usePut = usePut
            )
            assertEquals(date, (preserve as ApiResult.Success).data.reviewedOn)
            val preserveRequest = assertReviewRequest(method, reviewPath, leaseToken, reviewVersion)
            assertEquals("""{"medication_review_prompt":{"review_note":"Needs follow-up"}}""", preserveRequest.body.readUtf8())

            enqueueReviewDocument("null")
            val clear = api.updateMedicationReviewPrompt(
                baseUrl, "access-token", reviewHouseholdId, reviewId, reviewVersion, leaseToken, undated,
                clearReviewedOn = true, usePut = usePut
            )
            assertNull((clear as ApiResult.Success).data.reviewedOn)
            val clearRequest = assertReviewRequest(method, reviewPath, leaseToken, reviewVersion)
            assertEquals("Bearer access-token", clearRequest.getHeader("Authorization"))
            assertEquals(
                """{"medication_review_prompt":{"review_note":"Needs follow-up","reviewed_on":null}}""",
                clearRequest.body.readUtf8()
            )
        }
        assertEquals(6, server.requestCount)
    }

    @Test fun androidReviewUpdateRejectsSettingAndClearingTheDateTogether() = runBlocking {
        val update = MedicationReviewPromptUpdateRequest(
            MedicationReviewPromptUpdateRequestMedicationReviewPrompt(reviewedOn = LocalDate.parse("2026-12-12"))
        )
        val failure = runCatching {
            api.updateMedicationReviewPrompt(
                server.url("/").toString(), "access-token", reviewHouseholdId, reviewId, reviewVersion, leaseToken,
                update, clearReviewedOn = true
            )
        }.exceptionOrNull()

        assertTrue(failure is IllegalArgumentException)
        assertEquals(0, server.requestCount)
    }

    @Test fun generatedReviewLeaseConflictsRetainTheServerCodeAndMessage() = runBlocking {
        val baseUrl = server.url("/").toString()
        val locked = "This review is being edited by someone else"
        enqueueReviewResponse(409, """{"error":{"code":"review_locked","message":"$locked","request_id":"request-1"}}""")
        assertEquals(
            ApiResult.Error("review_locked", locked, 409, requestId = "request-1"),
            api.acquireMedicationReviewPromptLease(baseUrl, "access-token", reviewHouseholdId, reviewId)
        )
        assertReviewRequest("POST", "$reviewPath/lease")

        val expired = "The editing time has expired"
        enqueueReviewResponse(409, """{"error":{"code":"review_lease_expired","message":"$expired","request_id":"request-2"}}""")
        assertEquals(
            ApiResult.Error("review_lease_expired", expired, 409, requestId = "request-2"),
            api.renewMedicationReviewPromptLease(baseUrl, "access-token", reviewHouseholdId, reviewId, leaseToken)
        )
        assertReviewRequest("POST", "$reviewPath/lease/renew", leaseToken)

        val restart = "Start editing this review again"
        enqueueReviewResponse(409, """{"error":{"code":"review_lease_required","message":"$restart","request_id":"request-3"}}""")
        val update = MedicationReviewPromptUpdateRequest(
            MedicationReviewPromptUpdateRequestMedicationReviewPrompt(reviewNote = "Needs follow-up")
        )
        assertEquals(
            ApiResult.Error("review_lease_required", restart, 409, requestId = "request-3"),
            api.updateMedicationReviewPrompt(baseUrl, "access-token", reviewHouseholdId, reviewId, reviewVersion, leaseToken, update)
        )
        assertReviewRequest("PATCH", reviewPath, leaseToken, reviewVersion)
        assertEquals(3, server.requestCount)
    }

    private val reviewHouseholdId = 42
    private val reviewId = "7"
    private val reviewPath = "/api/v1/households/$reviewHouseholdId/medication_review_prompts/$reviewId"
    private val reviewVersion = "\"review-version\""
    private val leaseToken = UUID.fromString("00000000-0000-4000-8000-000000000001")

    private fun assertReviewRequest(method: String, path: String, token: UUID? = null, version: String? = null) =
        checkNotNull(server.takeRequest(1, TimeUnit.SECONDS)).also { request ->
            assertEquals(method, request.method)
            assertEquals(path, request.path)
            assertEquals(listOfNotNull(token?.toString()), request.headers.values("X-Review-Lease"))
            assertEquals(listOfNotNull(version), request.headers.values("If-Match"))
        }

    private fun enqueueReviewResponse(status: Int, body: String) {
        server.enqueue(MockResponse().setResponseCode(status).setHeader("Content-Type", "application/json").setBody(body))
    }

    private fun enqueueReviewDocument(reviewedOn: String) {
        enqueueReviewResponse(200, """
            {"data":{
                "id":"7","person_id":"8","primary_medication_id":"11","interacting_medication_id":"12",
                "evidence_record_id":"13","primary_medication_name":"Medication A","interacting_medication_name":"Medication B",
                "evidence_source_name":"Evidence source","evidence_source_url":"https://example.com","evidence_source_version":"1",
                "matched_term":"Medication B","match_type":"exact","source_instruction":"Review",
                "match_reason":"Matching medication","evidence_text":"Review combination","etag":"review-updated",
                "evidence_source_checked_on":"2026-12-10","evidence_source_effective_on":"2026-12-01",
                "risk_level":"moderate","match_confidence":"high","status":"needs_review",
                "practitioner_name":null,"practitioner_role":null,"review_note":null,
                "reviewed_on":$reviewedOn,"reviewed_by_membership_id":null,"updated_at":"2026-12-12T10:04:00Z"
            }}
        """.trimIndent())
    }

    @Test fun generatedPersonalPlanEditEmitsOnlySchedule() {
        assertPersonalPlanWire(
            """{"schedule":{"dose_amount":"3","origin_time_zone":"Europe/London"}}""",
            UpdatePersonalScheduleRequest(schedule = PersonalScheduleAttributes(doseAmount = "3", originTimeZone = "Europe/London"))
        )
    }

    @Test fun generatedPersonalPlanLifecycleEmitsOnlyAction() {
        for (action in listOf(UpdatePersonalScheduleRequest.Action.pause, UpdatePersonalScheduleRequest.Action.resume, UpdatePersonalScheduleRequest.Action.retire)) {
            assertPersonalPlanWire("""{"action":"${action.value}"}""", UpdatePersonalScheduleRequest(action = action))
        }
    }

    private fun assertPersonalPlanWire(body: String, input: UpdatePersonalScheduleRequest) {
        val adapter = Serializer.moshi.adapter(UpdatePersonalScheduleRequest::class.java)
        assertEquals(input, adapter.fromJson(body))
        server.enqueue(MockResponse().setResponseCode(401).setBody("{\"error\":{}}"))
        val client = AccountApi(server.url("/api/v1").toString(), OkHttpClient())
        try {
            client.updatePersonalSchedule(UUID.fromString("00000000-0000-4000-8000-000000000004"), "revision-seven", input)
            throw AssertionError("Expected the stub authentication rejection")
        } catch (expected: ClientException) {
            assertEquals(401, expected.statusCode)
        }
        val request = server.takeRequest()
        assertEquals("PATCH", request.method)
        assertEquals("/api/v1/auth/schedules/00000000-0000-4000-8000-000000000004", request.path)
        assertEquals("revision-seven", request.getHeader("If-Match"))
        val json = Serializer.moshi.adapter(Any::class.java)
        assertEquals(json.fromJson(body), json.fromJson(request.body.readUtf8()))
    }

    @Test fun generatedAdapterListsHouseholdsWithTheAccountToken() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"account_id":7,"data":[{"id":42,"slug":"summer-house","name":"Summer house","role":"member","membership_id":7}]}
        """.trimIndent()))
        val result = api.getHouseholds(server.url("/").toString(), "account-token")
        assertTrue(result is ApiResult.Success)
        assertEquals("Summer house", (result as ApiResult.Success).data.single().name)
        val request = server.takeRequest()
        assertEquals("/api/v1/auth/households", request.path)
        assertEquals("Bearer account-token", request.getHeader("Authorization"))
    }

    @Test fun generatedAdapterUsesContractOperationsForEveryActivePhoneRequest() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(204))
        repeat(5) { server.enqueue(MockResponse().setResponseCode(401).setBody("{\"error\":{}}")) }
        val baseUrl = server.url("/").toString()

        assertTrue(api.logout(baseUrl, "access-token") is ApiResult.Success)
        assertTrue(api.getPeople(baseUrl, "access-token", 42) is ApiResult.Error)
        assertTrue(api.getMedications(baseUrl, "access-token", 42) is ApiResult.Error)
        assertTrue(api.getSchedules(baseUrl, "access-token", 42) is ApiResult.Error)
        assertTrue(api.getMedicationTakes(baseUrl, "access-token", 42) is ApiResult.Error)
        assertTrue(api.recordDose(baseUrl, "access-token", 42, RecordDosePayload("00000000-0000-0000-0000-000000000001", "schedule", "7", "2026-03-30T12:00:00Z")) is ApiResult.Error)

        val requests = List(6) { server.takeRequest() }
        val paths = requests.map { it.path.orEmpty().substringBefore('?') }
        assertEquals(listOf(
            "/api/v1/auth/logout",
            "/api/v1/households/42/people", "/api/v1/households/42/medications", "/api/v1/households/42/schedules",
            "/api/v1/households/42/medication_takes", "/api/v1/households/42/medication_takes"
        ), paths)
        assertEquals("Bearer access-token", requests[0].getHeader("Authorization"))
    }

    @Test fun generatedAdapterRecordsStockRemovalUsingStockRemovalsEndpoint() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(201).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":"rem-1","medication_id":"15","dosage_id":null,"quantity":"2.00","reason":"damaged","note":"damaged","submission_id":"00000000-0000-0000-0000-000000000001","previous_quantity":"10.00","remaining_quantity":"8.00","unit":"pills","created_at":"2026-03-30T10:00:00Z","actor_membership_id":"1"}}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":15,"portable_id":"00000000-0000-0000-0000-000000000015","name":"Paracetamol","display_name":"Paracetamol","category":"Pain","description":null,"dose_amount":"500","dose_unit":"mg","current_supply":"8.00","reorder_threshold":"5.00","reorder_status":null,"location_id":1,"location_portable_id":null,"updated_at":"2026-03-30T10:00:00Z","low_stock":false,"out_of_stock":false,"days_until_low_stock":null,"days_until_out_of_stock":null}}
        """.trimIndent()))

        val baseUrl = server.url("/").toString()
        val result = api.recordStockRemoval(
            baseUrl = baseUrl,
            accessToken = "access-token",
            householdId = 42L,
            request = io.damacus.medtracker.data.model.RecordStockRemovalPayload(
                medicationId = 15L,
                quantity = 2.0,
                reason = "damaged",
                removedAt = "2026-03-30T10:00:00Z"
            )
        )

        assertTrue(result is ApiResult.Success)
        val med = (result as ApiResult.Success).data
        assertEquals(8.0, med.currentSupply)

        val stockRemovalReq = server.takeRequest()
        assertEquals("/api/v1/households/42/medications/15/stock_removals", stockRemovalReq.path)
        assertEquals("POST", stockRemovalReq.method)

        val getMedReq = server.takeRequest()
        assertEquals("/api/v1/households/42/medications/15", getMedReq.path)
        assertEquals("GET", getMedReq.method)
    }

    @Test fun getMeCallsCurrentProfileEndpointAndMapsUserDto() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":7,"email_address":"alex@example.com","membership_role":"owner","active":true,"person":{"id":11,"portable_id":"00000000-0000-0000-0000-000000000011","name":"Alex Care","email":"alex@example.com","date_of_birth":"1990-01-01","person_type":"adult","age":36,"has_capacity":true,"location_ids":[],"location_portable_ids":[],"notification_preference_id":null,"notification_preference_portable_id":null,"updated_at":"2026-03-30T10:00:00Z"},"account":{"id":7,"email":"alex@example.com","status":"verified"}}}
        """.trimIndent()))

        val result = api.getMe(server.url("/").toString(), "access-token", 42L)
        assertTrue(result is ApiResult.Success)
        val user = (result as ApiResult.Success).data
        assertEquals(7L, user.id)
        assertEquals(11L, user.personId)
        assertEquals("alex@example.com", user.emailAddress)
        assertEquals("Alex Care", user.name)
        assertEquals("owner", user.role)

        val request = server.takeRequest()
        assertEquals("GET", request.method)
        assertEquals("/api/v1/households/42/me", request.path)
        assertEquals("Bearer access-token", request.getHeader("Authorization"))
    }

    @Test fun createMedicationSendsDoseUnitAndLocationId() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(201).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":15,"portable_id":"00000000-0000-0000-0000-000000000015","name":"Ibuprofen","display_name":"Ibuprofen","category":"Analgesic","description":null,"dose_amount":"200","dose_unit":"mg","current_supply":"24.00","reorder_threshold":"6.00","reorder_status":null,"location_id":5,"location_portable_id":null,"updated_at":"2026-03-30T10:00:00Z","low_stock":false,"out_of_stock":false,"days_until_low_stock":null,"days_until_out_of_stock":null}}
        """.trimIndent()))

        val result = api.createMedication(
            baseUrl = server.url("/").toString(),
            accessToken = "access-token",
            householdId = 42L,
            locationId = 5,
            request = io.damacus.medtracker.data.model.CreateMedicationPayload(
                name = "Ibuprofen",
                category = "Analgesic",
                doseAmount = 200.0,
                doseUnit = "mg",
                currentSupply = 24.0,
                reorderThreshold = 6.0
            )
        )

        assertTrue(result is ApiResult.Success)
        val request = server.takeRequest()
        val body = request.body.readUtf8()
        assertTrue("Expected dose_unit in payload: $body", body.contains("\"dose_unit\":\"mg\""))
        assertTrue("Expected location_id in payload: $body", body.contains("\"location_id\":5"))
        assertTrue("Expected category in payload: $body", body.contains("\"category\":\"Analgesic\""))
    }

    @Test fun createScheduleReturnsValidationErrorOnInvalidStartDateInsteadOfThrowing() = runBlocking {
        val result = api.createSchedule(
            baseUrl = server.url("/").toString(),
            accessToken = "access-token",
            householdId = 42L,
            request = io.damacus.medtracker.data.model.CreateSchedulePayload(
                personId = 1L,
                medicationId = 2L,
                doseAmount = 1.0,
                doseUnit = "tablet",
                frequency = "daily",
                startDate = "not-a-date"
            )
        )

        assertTrue(result is ApiResult.Error)
        assertEquals("invalid_date", (result as ApiResult.Error).code)
        assertEquals(0, server.requestCount)
    }

    @Test fun doseOccurrenceEndpointsListNotTakenAndReopen() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":[{"key":"occ-1","source_type":"schedule","source_id":7,"source_portable_id":"00000000-0000-0000-0000-000000000007","window_starts_on":"2026-03-30","window_ends_on":"2026-03-30","position":1,"scheduled_at":"2026-03-30T08:00:00Z","outcome":"open","expected":true,"due":true,"reason":null,"note":null,"resolved_at":null,"medication_take_id":null,"etag":"etag-1"}]}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"key":"occ-1","source_type":"schedule","source_id":7,"source_portable_id":"00000000-0000-0000-0000-000000000007","window_starts_on":"2026-03-30","window_ends_on":"2026-03-30","position":1,"scheduled_at":"2026-03-30T08:00:00Z","outcome":"not_taken","expected":true,"due":false,"reason":"refused","note":"felt unwell","resolved_at":"2026-03-30T08:10:00Z","medication_take_id":null,"etag":"etag-2"}}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"key":"occ-1","source_type":"schedule","source_id":7,"source_portable_id":"00000000-0000-0000-0000-000000000007","window_starts_on":"2026-03-30","window_ends_on":"2026-03-30","position":1,"scheduled_at":"2026-03-30T08:00:00Z","outcome":"open","expected":true,"due":true,"reason":null,"note":null,"resolved_at":null,"medication_take_id":null,"etag":"etag-3"}}
        """.trimIndent()))

        val baseUrl = server.url("/").toString()
        val listRes = api.getScheduleDoseOccurrences(baseUrl, "access-token", 42L, 7L, "2026-03-30", "2026-03-30")
        assertTrue(listRes is ApiResult.Success)
        val occ = (listRes as ApiResult.Success).data.single()
        assertEquals("occ-1", occ.key)
        assertEquals("open", occ.outcome)
        assertTrue(occ.due)

        val notTakenRes = api.recordScheduleDoseNotTaken(baseUrl, "access-token", 42L, 7L, "occ-1", "refused", "felt unwell")
        assertTrue(notTakenRes is ApiResult.Success)
        assertEquals("not_taken", (notTakenRes as ApiResult.Success).data.outcome)

        val reopenRes = api.reopenScheduleDoseOccurrence(baseUrl, "access-token", 42L, 7L, "occ-1", "etag-2")
        assertTrue(reopenRes is ApiResult.Success)
        assertEquals("open", (reopenRes as ApiResult.Success).data.outcome)
    }

    @Test fun getPeopleFetchesMultiplePagesUntilTotalCountReached() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":[
                {"id":1,"portable_id":"00000000-0000-0000-0000-000000000001","name":"Alice","email":null,"date_of_birth":null,"person_type":"adult","age":30,"has_capacity":true,"location_ids":[],"location_portable_ids":[],"notification_preference_id":null,"notification_preference_portable_id":null,"updated_at":"2026-03-30T10:00:00Z"},
                {"id":2,"portable_id":"00000000-0000-0000-0000-000000000002","name":"Bob","email":null,"date_of_birth":null,"person_type":"adult","age":32,"has_capacity":true,"location_ids":[],"location_portable_ids":[],"notification_preference_id":null,"notification_preference_portable_id":null,"updated_at":"2026-03-30T10:00:00Z"}
            ],"meta":{"page":1,"per_page":2,"total_count":3}}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":[
                {"id":3,"portable_id":"00000000-0000-0000-0000-000000000003","name":"Charlie","email":null,"date_of_birth":null,"person_type":"minor","age":8,"has_capacity":false,"location_ids":[],"location_portable_ids":[],"notification_preference_id":null,"notification_preference_portable_id":null,"updated_at":"2026-03-30T10:00:00Z"}
            ],"meta":{"page":2,"per_page":2,"total_count":3}}
        """.trimIndent()))

        val result = api.getPeople(server.url("/").toString(), "access-token", 42L)
        assertTrue(result is ApiResult.Success)
        assertEquals(listOf("Alice", "Bob", "Charlie"), (result as ApiResult.Success).data.map { it.name })
        assertEquals(2, server.requestCount)
    }

    @Test fun invitationsMapRevokedExpiredAcceptedAndPendingStatuses() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":[
                {"id":1,"email":"pending@example.com","membership_role":"member","pending":true,"accepted_at":null,"revoked_at":null,"expires_at":"2099-01-01T00:00:00Z"},
                {"id":2,"email":"accepted@example.com","membership_role":"member","pending":false,"accepted_at":"2026-03-20T00:00:00Z","revoked_at":null,"expires_at":"2099-01-01T00:00:00Z"},
                {"id":3,"email":"revoked@example.com","membership_role":"administrator","pending":false,"accepted_at":null,"revoked_at":"2026-03-21T00:00:00Z","expires_at":"2099-01-01T00:00:00Z"},
                {"id":4,"email":"expired@example.com","membership_role":"member","pending":false,"accepted_at":null,"revoked_at":null,"expires_at":"2020-01-01T00:00:00Z"}
            ]}
        """.trimIndent()))

        val result = api.getInvitations(server.url("/").toString(), "access-token", 42L)
        assertTrue(result is ApiResult.Success)
        val statuses = (result as ApiResult.Success).data.associate { it.email to it.status }
        assertEquals("pending", statuses["pending@example.com"])
        assertEquals("accepted", statuses["accepted@example.com"])
        assertEquals("revoked", statuses["revoked@example.com"])
        assertEquals("expired", statuses["expired@example.com"])
    }

    @Test fun adminSettingsAndAuditLogsMapRealFields() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":42,"name":"Smith Home","slug":"smith-home","timezone":"Europe/London","subscription_plan":"family_plus","ai_suggestions_enabled":true,"updated_at":"2026-03-30T10:00:00Z"}}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":[{"id":9,"event_type":"settings.updated","actor_account_id":7,"actor_membership_id":3,"request_id":"req-9","metadata":{},"created_at":"2026-03-30T10:05:00Z"}]}
        """.trimIndent()))

        val baseUrl = server.url("/").toString()
        val settingsRes = api.getAdminSettings(baseUrl, "access-token", 42L)
        assertTrue(settingsRes is ApiResult.Success)
        val settings = (settingsRes as ApiResult.Success).data
        assertEquals("Smith Home", settings.name)
        assertEquals("Europe/London", settings.timezone)
        assertEquals("family_plus", settings.subscriptionPlan)
        assertTrue(settings.aiSuggestionsEnabled)

        val logsRes = api.getAuditLogs(baseUrl, "access-token", 42L)
        assertTrue(logsRes is ApiResult.Success)
        assertEquals("settings.updated", (logsRes as ApiResult.Success).data.single().eventType)
    }

    @Test fun recordStockRemovalPreservesSubmissionIdAndTransferredOutReason() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(201).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":"rem-2","medication_id":"15","dosage_id":null,"quantity":"3.00","reason":"transferred_out","note":"transferred_out","submission_id":"00000000-0000-0000-0000-000000000099","previous_quantity":"10.00","remaining_quantity":"7.00","unit":"pills","created_at":"2026-03-30T10:00:00Z","actor_membership_id":"1"}}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":15,"portable_id":"00000000-0000-0000-0000-000000000015","name":"Paracetamol","display_name":"Paracetamol","category":"Analgesic","description":null,"dose_amount":"500","dose_unit":"mg","current_supply":"7.00","reorder_threshold":"5.00","reorder_status":null,"location_id":1,"location_portable_id":null,"updated_at":"2026-03-30T10:00:00Z","low_stock":false,"out_of_stock":false,"days_until_low_stock":null,"days_until_out_of_stock":null}}
        """.trimIndent()))

        val stableKey = "00000000-0000-0000-0000-000000000099"
        val res = api.recordStockRemoval(
            server.url("/").toString(),
            "access-token",
            42L,
            io.damacus.medtracker.data.model.RecordStockRemovalPayload(
                medicationId = 15L,
                quantity = 3.0,
                reason = "transferred_out",
                removedAt = "2026-03-30T10:00:00Z",
                submissionId = stableKey
            )
        )
        assertTrue(res is ApiResult.Success)
        val reqBody = server.takeRequest().body.readUtf8()
        assertTrue("Expected transferred_out in body: $reqBody", reqBody.contains("\"reason\":\"transferred_out\""))
        assertTrue("Expected stable submission_id in body: $reqBody", reqBody.contains("\"submission_id\":\"$stableKey\""))
    }

    @Test fun notificationPreferencesAndPortableBackupExportWork() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"id":1,"portable_id":"00000000-0000-0000-0000-000000000001","person_id":11,"person_portable_id":"00000000-0000-0000-0000-000000000011","enabled":true,"dose_due_enabled":true,"missed_dose_enabled":false,"low_stock_enabled":true,"private_text_enabled":true,"morning_time":"08:00","afternoon_time":"13:00","evening_time":"18:00","night_time":"21:00","updated_at":"2026-03-30T10:00:00Z"}}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"filename":"backup.zip","content_type":"application/zip","base64":"UEsFBgAAAAAAAAAAAAAAAAAAAAAAAA=="}}
        """.trimIndent()))

        val baseUrl = server.url("/").toString()
        val prefsRes = api.getNotificationPreferences(baseUrl, "access-token", 42L)
        assertTrue(prefsRes is ApiResult.Success)
        val prefs = (prefsRes as ApiResult.Success).data
        assertTrue(prefs.enabled)
        assertTrue(prefs.privateTextEnabled)
        assertEquals("08:00", prefs.morningTime)

        val exportRes = api.exportPortableBackup(baseUrl, "access-token", 42L)
        assertTrue(exportRes is ApiResult.Success)
        val export = (exportRes as ApiResult.Success).data
        assertEquals("backup.zip", export.filename)
        assertEquals(22, export.bytes.size)
        assertEquals(0x50.toByte(), export.bytes[0])
        assertEquals(0x4B.toByte(), export.bytes[1])
        assertEquals(0x05.toByte(), export.bytes[2])
        assertEquals(0x06.toByte(), export.bytes[3])
        java.util.zip.ZipInputStream(export.bytes.inputStream()).use { zip ->
            assertEquals(null, zip.nextEntry)
        }
    }

    @Test fun exportPortableBackupRejectsEmptyAndInvalidBase64() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"filename":"backup.zip","content_type":"application/zip","base64":""}}
        """.trimIndent()))
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"filename":"backup.zip","content_type":"application/zip","base64":"%%%not-base64%%%"}}
        """.trimIndent()))

        val baseUrl = server.url("/").toString()
        val emptyRes = api.exportPortableBackup(baseUrl, "access-token", 42L)
        assertTrue(emptyRes is ApiResult.Error)
        assertEquals("invalid_export", (emptyRes as ApiResult.Error).code)

        val invalidRes = api.exportPortableBackup(baseUrl, "access-token", 42L)
        assertTrue(invalidRes is ApiResult.Error)
        assertEquals("invalid_export", (invalidRes as ApiResult.Error).code)
    }

    @Test fun takeScheduleDoseOccurrenceSendsKeyUuidAndIfMatchEtag() = runBlocking {
        server.enqueue(MockResponse().setResponseCode(200).setHeader("Content-Type", "application/json").setBody("""
            {"data":{"key":"occ-1","source_type":"schedule","source_id":7,"source_portable_id":"00000000-0000-0000-0000-000000000007","window_starts_on":"2026-03-30","window_ends_on":"2026-03-30","position":1,"scheduled_at":"2026-03-30T08:00:00Z","outcome":"taken","expected":true,"due":false,"reason":null,"note":null,"resolved_at":"2026-03-30T08:15:00Z","medication_take_id":55,"etag":"etag-taken"}}
        """.trimIndent()))

        val uuid = "00000000-0000-0000-0000-000000000077"
        val res = api.takeScheduleDoseOccurrence(
            baseUrl = server.url("/").toString(),
            accessToken = "access-token",
            householdId = 42L,
            scheduleId = 7L,
            occurrenceKey = "occ-1",
            takenAt = "2026-03-30T08:15:00Z",
            clientUuid = uuid,
            doseAmount = 2.0,
            etag = "etag-not-taken"
        )
        assertTrue(res is ApiResult.Success)
        val occ = (res as ApiResult.Success).data
        assertEquals("taken", occ.outcome)
        assertEquals("etag-taken", occ.etag)
        assertEquals("2026-03-30", occ.windowStartsOn)
        assertEquals("2026-03-30", occ.windowEndsOn)
        assertTrue(occ.scheduledAt?.startsWith("2026-03-30T08:00") == true)

        val req = server.takeRequest()
        assertEquals("POST", req.method)
        assertEquals("etag-not-taken", req.getHeader("If-Match"))
        assertEquals(uuid, req.getHeader("Idempotency-Key"))
        val reqBody = req.body.readUtf8()
        assertTrue("Expected key in body: $reqBody", reqBody.contains("\"key\":\"occ-1\""))
        assertTrue("Expected client_uuid in body: $reqBody", reqBody.contains("\"client_uuid\":\"$uuid\""))
    }
}
