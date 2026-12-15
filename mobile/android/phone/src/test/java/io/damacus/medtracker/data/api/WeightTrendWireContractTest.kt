package io.damacus.medtracker.data.api

import io.medtracker.client.apis.HouseholdApi
import io.medtracker.client.models.MeasurementTrendResponse
import java.time.LocalDate
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class WeightTrendWireContractTest {
    @Test
    fun generatedOperationDecodesAllThreeDisplayModes() {
        MockWebServer().use { server ->
            val api = HouseholdApi(server.url("/api/v1").toString().removeSuffix("/"))
            val displays = listOf(
                HouseholdApi.DisplayGetMeasurementTrends.readings_and_average,
                HouseholdApi.DisplayGetMeasurementTrends.average_only,
                HouseholdApi.DisplayGetMeasurementTrends.direction_only,
            )
            val results = displays.map { display ->
                server.enqueue(MockResponse().setBody(fixture(display.value)))
                val response: MeasurementTrendResponse = api.getMeasurementTrends(
                    2,
                    "276bff14-dd94-41e8-b300-102de072dc81",
                    HouseholdApi.KindGetMeasurementTrends.body_weight,
                    LocalDate.parse("2026-07-06"),
                    LocalDate.parse("2026-07-27"),
                    HouseholdApi.PeriodGetMeasurementTrends.calendar_week,
                    display,
                )
                val request = requireNotNull(server.takeRequest().requestUrl)
                assertEquals("/api/v1/households/2/measurement_trends", request.encodedPath)
                assertEquals("276bff14-dd94-41e8-b300-102de072dc81", request.queryParameter("person_id"))
                assertEquals("body_weight", request.queryParameter("kind"))
                assertEquals("2026-07-06", request.queryParameter("from"))
                assertEquals("2026-07-27", request.queryParameter("until"))
                assertEquals("calendar_week", request.queryParameter("period"))
                assertEquals(display.value, request.queryParameter("display"))
                response.data
            }

            val (withReadings, averageOnly, directionOnly) = results
            assertEquals("82.599170577", withReadings.readings?.first()?.value)
            assertEquals("2026-07-08T08:32+01:00", withReadings.readings?.first()?.observedAt.toString())
            assertEquals(withReadings.points, averageOnly.points)
            assertEquals("82.5", averageOnly.points.first().average)
            assertNull(averageOnly.readings)
            assertNull(directionOnly.readings)
            assertNull(directionOnly.unit)
            assertEquals(0, directionOnly.points.first().position)
            assertEquals(1, directionOnly.points[1].position)
            assertEquals("up", directionOnly.points[1].direction)
            assertNull(directionOnly.points.last().position)
            assertNull(directionOnly.points.last().direction)
            assertNull(averageOnly.points.last().average)
            assertNull(directionOnly.points.last().average)
        }
    }

    private fun fixture(display: String): String =
        requireNotNull(javaClass.getResource("/measurements/weight-trend-$display.json")).readText()
}
