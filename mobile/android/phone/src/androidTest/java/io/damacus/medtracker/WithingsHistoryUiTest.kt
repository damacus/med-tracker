package io.damacus.medtracker

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.WithingsContent
import io.damacus.medtracker.data.api.WithingsCursor
import io.damacus.medtracker.data.api.WithingsHistoryPage
import io.damacus.medtracker.data.api.WithingsMetric
import io.damacus.medtracker.data.api.WithingsObservation
import io.damacus.medtracker.data.api.WithingsSample
import io.damacus.medtracker.ui.profile.WithingsHistoryScreen
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class WithingsHistoryUiTest {
    @get:Rule val compose = createComposeRule()

    @Test fun historyShowsExactReadingThenLoadsAndRevisitsPages() {
        val observedAt = "2026-01-01T08:00:00Z"
        val id = "8d1f4945-4e32-46c7-83e5-d2a369edb4d1"
        val cursor = WithingsCursor(observedAt, id)
        val requested = mutableListOf<WithingsCursor?>()
        val observation = WithingsObservation(id, "measurements", observedAt, WithingsContent(
            type = "measurement", components = listOf(WithingsMetric("weight", "72.410", "kg"))
        ))
        compose.setContent {
            WithingsHistoryScreen(onBack = {}) { current ->
                requested += current
                ApiResult.Success(if (current == null) {
                    WithingsHistoryPage(listOf(observation), cursor)
                } else {
                    WithingsHistoryPage(emptyList(), null)
                })
            }
        }
        compose.onNodeWithText("Weight · 72.410 kg").assertIsDisplayed()
        compose.onNodeWithText("Next page").performClick()
        compose.onNodeWithText("No Withings records to show.").assertIsDisplayed()
        compose.onNodeWithText("Previous page").performClick()
        compose.onNodeWithText("Weight · 72.410 kg").assertIsDisplayed()
        compose.runOnIdle { assertEquals(listOf(null, cursor, null), requested) }
    }

    @Test fun forbiddenHistoryDoesNotOfferRetry() {
        compose.setContent {
            WithingsHistoryScreen(onBack = {}) { ApiResult.Error(null, "Forbidden", 403) }
        }
        compose.onNodeWithText("Withings history is unavailable.").assertIsDisplayed()
        compose.onNodeWithText("Retry").assertDoesNotExist()
    }

    @Test fun retryDisplaysSeriesWithoutCountingZeroAsMissing() {
        val observedAt = "2026-01-01T08:00:00Z"
        val observation = WithingsObservation("series", "intraday", observedAt, WithingsContent(
            type = "series", kind = "steps",
            samples = listOf(WithingsSample(observedAt, "0"), WithingsSample("2026-01-01T08:01:00Z"))
        ))
        var loads = 0
        var returned = false
        compose.setContent {
            WithingsHistoryScreen(onBack = { returned = true }) {
                if (loads++ == 0) ApiResult.Error(null, "Service unavailable", 503)
                else ApiResult.Success(WithingsHistoryPage(listOf(observation), null))
            }
        }
        compose.onNodeWithText("Withings history is unavailable.").assertIsDisplayed()
        compose.onNodeWithText("Retry").performClick()
        compose.onNodeWithText("2 samples").assertIsDisplayed()
        compose.onNodeWithText("1 missing sample").assertIsDisplayed()
        compose.onNodeWithText("Back to profile").performClick()
        compose.runOnIdle { assertTrue(returned) }
    }
}
