package io.damacus.medtracker.data.api

import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WithingsHistoryTest {
    @Test fun readsAccountHistoryUsingBearerAndBothCursorFields() = runBlocking {
        MockWebServer().use { server ->
            val history = WithingsHistoryClient(OkHttpClient())
            val base = server.url("/").toString()
            val time = "2026-01-01T08:00:00.001Z"
            val id = "8d1f4945-4e32-46c7-83e5-d2a369edb4d1"
            server.enqueue(MockResponse().setBody("""
                {"data":[{"id":"$id","category":"measurements","observed_at":"$time",
                    "content":{"type":"measurement","observed_at":"$time",
                        "components":[{"code":"weight","value":"72.410","unit":"kg"}]}}],
                    "meta":{"next_cursor":{"before_time":"$time","before_id":"$id"}}}
            """.trimIndent()))
            server.enqueue(MockResponse().setBody("""{"data":[],"meta":{"next_cursor":null}}"""))

            val first = history.load(base, "account-token") as ApiResult.Success
            assertEquals("72.410", first.data.observations.single().content.components.single().value)
            val request = server.takeRequest()
            assertEquals("GET", request.method)
            assertEquals("/api/v1/auth/profile/connected-services/withings/observations", request.path)
            assertEquals("Bearer account-token", request.getHeader("Authorization"))
            assertTrue(request.getHeader("Cache-Control")!!.contains("no-store"))

            val second = history.load(base, "account-token", first.data.nextCursor) as ApiResult.Success
            assertNull(second.data.nextCursor)
            val url = server.takeRequest().requestUrl!!
            assertEquals(time, url.queryParameter("before_time"))
            assertEquals(id, url.queryParameter("before_id"))
        }
    }

    @Test fun checksAvailabilityWithoutLoadingReadings() = runBlocking {
        MockWebServer().use { server ->
            val history = WithingsHistoryClient(OkHttpClient())
            val base = server.url("/").toString()
            server.enqueue(MockResponse().setResponseCode(404))
            assertFalse(history.available(base, "account-token"))
            assertEquals("HEAD", server.takeRequest().method)
            server.enqueue(MockResponse().setResponseCode(200))
            assertTrue(history.available(base, "account-token"))
            val probe = server.takeRequest()
            assertEquals("HEAD", probe.method)
            assertEquals("Bearer account-token", probe.getHeader("Authorization"))
        }
    }

    @Test fun errorsDiscardServerBodiesAndNeverRequestWithoutAnAccountToken() = runBlocking {
        MockWebServer().use { server ->
            val history = WithingsHistoryClient(OkHttpClient())
            val base = server.url("/").toString()
            val signedOut = history.load(base, null) as ApiResult.Error
            assertEquals(401, signedOut.statusCode)
            assertEquals(0, server.requestCount)

            server.enqueue(MockResponse().setResponseCode(404))
            val absent = history.load(base, "account-token") as ApiResult.Success
            assertEquals(emptyList<WithingsObservation>(), absent.data.observations)

            server.enqueue(MockResponse().setResponseCode(403).setBody("private server detail"))
            val denied = history.load(base, "account-token") as ApiResult.Error
            assertEquals(403, denied.statusCode)
            assertFalse(denied.message.contains("private server detail"))

            server.enqueue(MockResponse().setBody("""{"data":[{"unexpected":"private record"}]}"""))
            val malformed = history.load(base, "account-token") as ApiResult.Error
            assertFalse(malformed.message.contains("private record"))
        }
    }
}
