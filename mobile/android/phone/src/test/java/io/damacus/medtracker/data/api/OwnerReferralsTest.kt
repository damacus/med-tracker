package io.damacus.medtracker.data.api

import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.SessionPayload
import io.damacus.medtracker.data.model.UserDto
import io.medtracker.client.apis.ReferralsApi.SectionListPersonalReferrals as Section
import io.medtracker.client.models.PersonalReferralEvidenceInput
import io.medtracker.client.models.PersonalReferralEvidenceUpdate
import io.medtracker.client.models.PersonalReferralInput
import io.medtracker.client.models.ReferralStatus
import java.util.UUID
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class OwnerReferralsTest {
    private val server = MockWebServer()
    private val session = AppSession(server.url("/").toString(), SessionPayload(
        "fictional", refreshToken = "refresh", me = UserDto(id = 7, personId = 11), household = HouseholdDto(42)
    ))
    private val sessions = MutableStateFlow(session)
    private val api = OwnerReferrals(sessions, session.revision, 11)
    private val id = UUID.randomUUID()
    private val summary = """"id":"$id","title":"Fictional MRI","status":"planned""""
    private val response = """{"data":{$summary,"evidence":[{
        "id":"$id","kind":"initial","status":"planned","source":"Discussion",
        "recorded_at":"2026-01-01T12:30:00Z","recorded_by":{"name":"Alex Example"},
        "event_date":"2025-12","private_notes":"Private","expected_window":"A few weeks"
    }]}}"""

    @After fun close() = server.shutdown()

    @Test fun authenticatedOwnerEndpointsPreserveDatesAttributionAndCursor() = runBlocking {
        server.enqueue(MockResponse().setBody("""{"data":[{$summary}],"meta":{"next_cursor":"$id"}}"""))
        server.enqueue(MockResponse().setBody("""{"data":[],"meta":{"next_cursor":null}}"""))
        repeat(3) { server.enqueue(MockResponse().setBody(response)) }
        val first = (api.list(Section.waiting, null) as ApiResult.Success).data
        assertEquals(ReferralStatus.planned, first.data.single().status)
        assertEquals(id, first.meta.nextCursor)
        assertTrue(api.list(Section.history, id) is ApiResult.Success)
        val input = PersonalReferralEvidenceInput(ReferralStatus.planned, "Discussion", eventDate = "2025-12",
            privateNotes = "Private", expectedWindow = "A few weeks")
        val created = (api.create(PersonalReferralInput("Fictional MRI", input)) as ApiResult.Success).data
        val detail = (api.read(id) as ApiResult.Success).data
        assertEquals(created, detail)
        val entry = detail.evidence.single()
        assertEquals("Alex Example", entry.recordedBy.name)
        assertEquals("2026-01-01T12:30Z", entry.recordedAt.toString())
        assertEquals("2025-12", entry.eventDate)
        assertEquals("Private", entry.privateNotes)
        assertEquals("A few weeks", entry.expectedWindow)
        val correction = PersonalReferralEvidenceUpdate(PersonalReferralEvidenceUpdate.Kind.correction, input.copy(eventDate = null))
        assertTrue(api.update(id, correction) is ApiResult.Success)
        val requests = List(5) { server.takeRequest() }
        requests.forEach { assertEquals("Bearer fictional", it.getHeader("Authorization")) }
        val path = "/api/v1/auth/referrals"
        assertEquals("$path?section=waiting", requests[0].path)
        assertEquals("$path?section=history&after=$id", requests[1].path)
        assertEquals(path, requests[2].path)
        assertTrue(requests[2].body.readUtf8().contains(""""event_date":"2025-12""""))
        assertEquals("$path/$id", requests[3].path)
        assertEquals("$path/$id/evidence", requests[4].path)
        val body = requests[4].body.readUtf8()
        assertTrue(body.contains(""""kind":"correction""""))
        assertFalse(body.contains("event_date"))
        assertFalse(body.contains("person_id"))
    }

    @Test fun anotherPersonCannotUseOwnerEndpointAndLateResponseIsDiscarded() = runBlocking {
        val other = OwnerReferrals(sessions, session.revision, 7)
        assertTrue(other.read(id) is ApiResult.Error)
        assertEquals(0, server.requestCount)
        val pending = async { api.read(id) }
        yield()
        server.takeRequest()
        sessions.value = AppSession(session.serverUrl, null)
        server.enqueue(MockResponse().setBody(response))
        assertTrue(pending.await() is ApiResult.Error)
        assertTrue(api.list(Section.waiting, null) is ApiResult.Error)
        assertEquals(1, server.requestCount)
    }
}
