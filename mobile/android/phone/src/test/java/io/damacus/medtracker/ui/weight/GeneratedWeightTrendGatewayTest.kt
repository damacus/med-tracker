package io.damacus.medtracker.ui.weight

import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.SessionPayload
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.test.runTest
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GeneratedWeightTrendGatewayTest {
    @Test fun loadsTheAuthenticatedAccountTimeZoneWithoutAHouseholdSelector() = runTest {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(
                """
                {"data":{"account_id":"fictional","name":null,"email":"fixture@example.test",
                 "time_zone":"Pacific/Auckland","gravatar_enabled":false,"avatar_attached":false,
                 "mobile_shortcuts":[]}}
                """.trimIndent()
            ))
            val session = AppSession(server.url("/").toString(), SessionPayload("fictional-token", refreshToken = "refresh"))
            assertEquals(ApiResult.Success(ZoneId.of("Pacific/Auckland")), GeneratedWeightTrendGateway().accountZone(session))
            val request = server.takeRequest()
            assertEquals("/api/v1/auth/profile", request.path)
            assertEquals("Bearer fictional-token", request.getHeader("Authorization"))
        }
    }

    @Test fun averageSupportsFullServerDecimalPrecision() = runTest {
        MockWebServer().use { server ->
            val precision = "82.47142857142857142857142857"
            val body = fixture("average_only").replace("\"82.5\"", "\"$precision\"")
            server.enqueue(MockResponse().setBody(body))
            val session = AppSession(
                server.url("/").toString(),
                SessionPayload("fictional-token", refreshToken = "refresh", household = HouseholdDto(id = 2))
            )
            val query = WeightQuery(
                "276bff14-dd94-41e8-b300-102de072dc81",
                LocalDate.parse("2026-07-06"), LocalDate.parse("2026-07-27"),
                WeightChoices(WeightDisplay.AVERAGE, WeightPeriod.CALENDAR)
            )
            val result = GeneratedWeightTrendGateway().load(session, query)
            assertTrue(result is ApiResult.Success)
            val trend = (result as ApiResult.Success).data as WeightTrend.Averages
            assertEquals(precision, trend.points.first().average?.toPlainString())
        }
    }

    @Test fun directionRejectsInconsistentProjectionAndUsesRequestedScope() = runTest {
        MockWebServer().use { server ->
            val session = AppSession(
                server.url("/").toString(),
                SessionPayload("fictional-token", refreshToken = "refresh", household = HouseholdDto(id = 2))
            )
            val choices = WeightChoices(WeightDisplay.DIRECTION, WeightPeriod.CALENDAR)
            val query = WeightQuery(
                "276bff14-dd94-41e8-b300-102de072dc81",
                LocalDate.parse("2026-07-06"), LocalDate.parse("2026-07-27"), choices
            )
            val legitimate = fixture("direction_only")
            server.enqueue(MockResponse().setBody(legitimate))
            server.enqueue(MockResponse().setBody(fixture("average_only")))
            server.enqueue(MockResponse().setBody(legitimate.replace("\"position\": 0", "\"position\": 0,\"average\":\"82.50\"")))
            val gateway = GeneratedWeightTrendGateway()
            val result = gateway.load(session, query)
            assertTrue(result is ApiResult.Success && result.data is WeightTrend.Direction)
            val request = requireNotNull(server.takeRequest().requestUrl)
            assertEquals("/api/v1/households/2/measurement_trends", request.encodedPath)
            assertEquals(query.personId, request.queryParameter("person_id"))
            assertEquals("direction_only", request.queryParameter("display"))
            assertTrue(gateway.load(session, query) is ApiResult.Error)
            assertTrue(gateway.load(session, query) is ApiResult.Error)
        }
    }

    private fun fixture(mode: String) =
        requireNotNull(javaClass.getResource("/measurements/weight-trend-$mode.json")).readText()
}
