package io.damacus.medtracker

import androidx.compose.runtime.mutableStateOf
import androidx.compose.material3.Surface
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.test.platform.app.InstrumentationRegistry
import android.graphics.Bitmap
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.data.offline.MeasurementComponent
import io.damacus.medtracker.data.offline.MeasurementSync
import io.damacus.medtracker.data.offline.WeightReading
import io.damacus.medtracker.ui.theme.MedTrackerTheme
import io.damacus.medtracker.ui.weight.WeightChoices
import io.damacus.medtracker.ui.weight.WeightCoverage
import io.damacus.medtracker.ui.weight.WeightDirection
import io.damacus.medtracker.ui.weight.WeightDirectionPoint
import io.damacus.medtracker.ui.weight.WeightDisplay
import io.damacus.medtracker.ui.weight.WeightNumberPoint
import io.damacus.medtracker.ui.weight.WeightPanel
import io.damacus.medtracker.ui.weight.WeightPeriod
import io.damacus.medtracker.ui.weight.WeightRawPoint
import io.damacus.medtracker.ui.weight.WeightScreen
import io.damacus.medtracker.ui.weight.WeightState
import io.damacus.medtracker.ui.weight.WeightStatus
import io.damacus.medtracker.ui.weight.WeightTrend
import java.math.BigDecimal
import java.math.RoundingMode
import java.io.File
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class WeightScreenUiTest {
    @get:Rule val compose = createComposeRule()

    @Test fun hiddenFiguresAndDeliberateHistoryReveal() {
        val day = LocalDate.of(2026, 7, 29)
        val readings = listOf(
            WeightRawPoint(day.minusDays(23), BigDecimal("85.12")),
            WeightRawPoint(day.minusDays(21), BigDecimal("84.06")),
            WeightRawPoint(day.minusDays(20), BigDecimal("84.56")),
            WeightRawPoint(day.minusDays(6), BigDecimal("81.53")),
            WeightRawPoint(day.minusDays(5), BigDecimal("82.24")),
            WeightRawPoint(day.minusDays(1), BigDecimal("82.76")),
            WeightRawPoint(day, BigDecimal("83.47"))
        )
        val state = mutableStateOf(WeightState("one", WeightChoices(), WeightStatus.READY,
            fixture(WeightChoices(), day, readings)))
        val dark = mutableStateOf(false)
        var histories = 0
        var records = 0
        compose.setContent {
            MedTrackerTheme(darkTheme = dark.value) {
                Surface(Modifier.fillMaxSize()) {
                    WeightScreen(
                        people = listOf(PersonDto(portableId = "one", name = "Fictional Alex")),
                        state = state.value,
                        onPerson = {},
                        onChoices = { choices ->
                            state.value = state.value.copy(choices = choices, trend = fixture(choices, day, readings))
                        },
                        onRetry = {},
                        onHistory = {
                            histories++
                            state.value = state.value.copy(panel = WeightPanel.HISTORY,
                                access = MeasurementSync.Access.WRITABLE, history = readings.map(::historyRow))
                        },
                        onRecord = {
                            records++
                            state.value = state.value.copy(panel = WeightPanel.RECORD,
                                access = MeasurementSync.Access.WRITABLE, history = emptyList())
                        },
                        onBack = { state.value = state.value.copy(panel = WeightPanel.TREND, history = emptyList()) }
                    )
                }
            }
        }

        compose.onNodeWithContentDescription("Person, Fictional Alex").assertIsDisplayed()
        compose.onNodeWithContentDescription("Display, Direction only").assertIsDisplayed()
        compose.onNodeWithContentDescription("Average, Rolling seven days").assertIsDisplayed()
        compose.onNodeWithText("82.5 kg", substring = true).assertDoesNotExist()
        capture("direction-light")
        compose.runOnIdle { dark.value = true }
        capture("direction-dark")
        compose.runOnIdle { dark.value = false }
        compose.onNodeWithText("Reading history").performClick()
        assertEquals(0, histories)
        compose.onNodeWithText("Show readings").performClick()
        assertEquals(1, histories)
        capture("history-light")
        compose.runOnIdle { dark.value = true }
        capture("history-dark")
        compose.runOnIdle { dark.value = false }
        backToTrends()
        compose.onNodeWithText("Record weight").performClick()
        assertEquals(1, records)
        compose.onNodeWithText("83.47 kg", substring = true).assertDoesNotExist()
        capture("record-light")
        compose.runOnIdle { dark.value = true }
        capture("record-dark")
        compose.runOnIdle { dark.value = false }
        backToTrends()

        compose.onNodeWithContentDescription("Display, Direction only").performClick()
        compose.onNodeWithText("Direction only").assertIsSelected()
        compose.onNodeWithText("Average only").assertIsNotSelected()
        compose.onNodeWithText("Average only").performClick()
        compose.onNodeWithTag("weight-screen").performScrollToNode(hasText("82.5 kg", substring = true))
        compose.onNodeWithText("82.5 kg", substring = true).assertIsDisplayed()
        compose.onNodeWithText("83.47 kg", substring = true).assertDoesNotExist()
        compose.onNodeWithContentDescription("Average, Rolling seven days").performClick()
        compose.onNodeWithText("Calendar weeks").performClick()
        assertEquals(WeightPeriod.CALENDAR, state.value.choices.period)
        compose.onNodeWithText("days recorded", substring = true).assertDoesNotExist()
        capture("average-light")
        compose.runOnIdle { dark.value = true }
        capture("average-dark")

        compose.onNodeWithContentDescription("Display, Average only").performClick()
        compose.onNodeWithText("Readings and average").performClick()
        capture("readings-dark")
        compose.runOnIdle { dark.value = false }
        capture("readings-light")
        compose.onNodeWithTag("weight-screen").performScrollToNode(hasText("Show individual readings"))
        compose.onNodeWithText("Show individual readings").performClick()
        compose.onNodeWithText("83.47 kg", substring = true).assertIsDisplayed()
    }

    @OptIn(ExperimentalMaterial3Api::class)
    @Test fun dateAndTimePickersSubmitTheChosenLocalObservation() {
        val today = LocalDate.now()
        val selectedDay = today.withDayOfMonth(if (today.dayOfMonth == 2) 3 else 2)
        var submitted: List<String>? = null
        compose.setContent {
            MedTrackerTheme {
                Surface(Modifier.fillMaxSize()) {
                    WeightScreen(
                        people = listOf(PersonDto(portableId = "one", name = "Fictional Alex")),
                        state = WeightState(
                            "one", status = WeightStatus.READY, panel = WeightPanel.RECORD,
                            access = MeasurementSync.Access.WRITABLE
                        ),
                        onPerson = {}, onChoices = {}, onRetry = {}, onHistory = {}, onRecord = {},
                        onSave = { value, _, date, time, _ -> submitted = listOf(value, date, time) }
                    )
                }
            }
        }
        compose.onNodeWithText("Change date").performClick()
        val selectedLabel = requireNotNull(DatePickerDefaults.dateFormatter().formatDate(
            selectedDay.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
            Locale.getDefault(), forContentDescription = true
        ))
        compose.onNodeWithText(selectedLabel).performClick()
        compose.onNodeWithText("Use date").performClick()
        compose.onNodeWithText("Change time").performClick()
        compose.onNodeWithText("Use keyboard").performClick()
        val timeFields = compose.onAllNodes(hasSetTextAction() and hasAnyAncestor(isDialog()))
        timeFields[0].performTextReplacement("08")
        timeFields[1].performTextReplacement("99")
        compose.onNodeWithText("Use time").assertIsNotEnabled()
        assertEquals(null, submitted)
        timeFields[1].performTextReplacement("17")
        val am = compose.onAllNodesWithText("AM")
        if (am.fetchSemanticsNodes().isNotEmpty()) am[0].performClick()
        compose.onNodeWithText("Use time").performClick()
        compose.onNodeWithText("Weight").performTextReplacement("82.50")
        compose.onNodeWithTag("weight-screen").performScrollToNode(hasText("Save weight"))
        compose.onNodeWithText("Save weight").performClick()
        assertEquals(listOf("82.50", selectedDay.toString(), "08:17"), submitted)
    }

    private fun backToTrends() {
        compose.onNodeWithTag("weight-screen").performScrollToNode(hasText("Back to weight trends"))
        compose.onNodeWithText("Back to weight trends").performClick()
    }

    private fun fixture(choices: WeightChoices, day: LocalDate, readings: List<WeightRawPoint>): WeightTrend {
        val windows = if (choices.period == WeightPeriod.CALENDAR) {
            (3 downTo 0).map { week ->
                val start = day.minusDays(2).minusWeeks(week.toLong())
                WeightCoverage(start, if (week == 0) day else start.plusDays(6), 0,
                    if (week == 0) 3 else 7, week == 0)
            }
        } else (13 downTo 0).map {
            val end = day.minusDays(it.toLong())
            WeightCoverage(end.minusDays(6), end, 0, 7, false)
        }
        val averages = windows.map { window ->
            val values = readings.filter { it.date in window.start..window.end }.map { it.value }
            WeightNumberPoint(window.copy(recorded = values.size),
                if (values.isEmpty()) null else values.reduce(BigDecimal::add).divide(values.size.toBigDecimal(), 6, RoundingMode.HALF_UP))
        }
        return when (choices.display) {
            WeightDisplay.DIRECTION -> {
                val ordered = averages.mapNotNull { it.average }.distinct().sorted()
                WeightTrend.Direction(averages.mapIndexed { index, point ->
                    val previous = averages.getOrNull(index - 1)?.average
                    val value = point.average
                    val change = if (value == null || previous == null ||
                        (point.coverage.recorded == 1 && averages[index - 1].coverage.recorded == 1 && value == previous)
                    ) null else when {
                        value > previous -> WeightDirection.UP
                        value < previous -> WeightDirection.DOWN
                        else -> WeightDirection.STEADY
                    }
                    WeightDirectionPoint(point.coverage, value?.let(ordered::indexOf), change)
                })
            }
            WeightDisplay.AVERAGE -> WeightTrend.Averages(averages)
            WeightDisplay.READINGS -> WeightTrend.Readings(averages, readings)
        }
    }

    private fun historyRow(point: WeightRawPoint) = WeightReading(
        portableId = point.date.toString(), personId = "one", observedAt = "${point.date}T08:00:00+01:00",
        localDate = point.date.toString(), timeZone = "Europe/London",
        components = listOf(MeasurementComponent("mass", point.value.toPlainString(), "kg")),
        normalisedComponents = emptyList(), version = 1, etag = "fixture", createdAt = "", updatedAt = "",
        createdBy = "", updatedBy = "", note = if (point.date.dayOfMonth == 29) "Fictional note" else null
    )

    private fun capture(name: String) {
        val root = compose.onNodeWithTag("weight-screen").captureToImage().asAndroidBitmap()
        val path = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")
        val directory = path?.let(::File) ?: InstrumentationRegistry.getInstrumentation().targetContext.filesDir
        directory.mkdirs()
        directory.resolve("weight-$name.png").outputStream().use {
            check(root.compress(Bitmap.CompressFormat.PNG, 100, it))
        }
    }
}
