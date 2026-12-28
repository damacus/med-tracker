package io.damacus.medtracker

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createComposeRule
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.api.DoseOccurrenceDto
import io.damacus.medtracker.data.model.*
import io.damacus.medtracker.ui.dashboard.*
import io.damacus.medtracker.ui.medication.*
import io.damacus.medtracker.ui.theme.MedTrackerTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class DailyUseUiTest {
    @get:Rule val compose = createComposeRule()
    private val medicines = listOf(
        MedicationDto(1, name = "Vitamin D", displayName = "Sunshine", lowStock = true),
        MedicationDto(2, name = "Vitamin C")
    )
    private val state = DashboardUiState(
        dashboardData = DashboardData(
            people = listOf(PersonDto(1, name = "Sam Green")),
            medications = medicines,
            schedules = medicines.map {
                ScheduleDto(it.id, personId = 1, medicationId = it.id, doseAmount = 2.0, doseUnit = "drops")
            }
        ),
        doseOccurrencesByScheduleId = mapOf(
            1L to DoseOccurrenceDto("a", 1, "open", true),
            2L to DoseOccurrenceDto("b", 2, "taken", false)
        )
    )
    private var recorded = 0
    private var refreshes = 0
    private fun home(dashboard: DashboardUiState = state) {
        val session = AppSession("https://example.test", null)
        compose.setContent {
            MedTrackerTheme {
                DashboardScreen(
                    session, dashboard, onRefresh = { refreshes++ },
                    onSelectPerson = {}, onRecordDose = { recorded++ }
                )
            }
        }
    }

    @Test fun todayCountsEverySlotForTheSelectedPerson() {
        val today = java.time.LocalDate.now()
        home(state.copy(
            dashboardData = state.dashboardData.copy(selectedPersonId = 1),
            upcomingDoseOccurrences = listOf(
                DoseOccurrenceDto("breakfast", 1, "taken", false, windowStartsOn = today.toString()),
                DoseOccurrenceDto("lunch", 1, "not_taken", false, windowStartsOn = today.toString()),
                DoseOccurrenceDto("a", 1, "open", true, windowStartsOn = today.toString()),
                DoseOccurrenceDto("b", 2, "taken", false, windowStartsOn = today.toString()),
                DoseOccurrenceDto("tomorrow", 2, "taken", false, windowStartsOn = today.plusDays(1).toString()),
                DoseOccurrenceDto("other", 3, "taken", false, windowStartsOn = today.toString())
            )
        ))
        compose.onNodeWithText("2 taken").assertExists()
        compose.onNodeWithText("1 not taken").assertExists()
    }

    @Test fun refreshDisablesDoseActions() {
        home(state.copy(isRefreshing = true))
        compose.onNodeWithText("Take").assertIsNotEnabled()
    }

    @Test fun pullRefreshesOnce() {
        home()
        compose.onRoot().performTouchInput { swipeDown() }
        compose.waitUntil(5000) { refreshes == 1 }
    }

    @Test fun filterShowsOnlyOutstandingDoses() {
        home()
        compose.onNodeWithText("1 taken").assertExists()
        compose.onNodeWithText("Due now (1)").performClick()
        compose.onNodeWithText("Vitamin C").assertDoesNotExist()
        compose.onNodeWithText("All (2)").performClick()
        compose.onNodeWithText("Vitamin C").assertExists()
    }

    @Test fun takingRequiresConfirmation() {
        home()
        compose.onNodeWithText("Take").performClick()
        compose.runOnIdle { assertEquals(0, recorded) }
        compose.onNodeWithText("Sam Green · 2 drops").assertExists()
        compose.onNodeWithText("Cancel").performClick()
        compose.onNodeWithText("Take").performClick()
        compose.onNodeWithText("Confirm taken").performClick()
        compose.runOnIdle { assertEquals(1, recorded) }
    }

    @Test fun searchIncludesDisplayNamesAndStockFilter() {
        var state by androidx.compose.runtime.mutableStateOf(MedicationUiState(medications = medicines))
        compose.setContent {
            MedTrackerTheme {
                MedicationListScreen(state, { state = state.copy(searchQuery = it) }, {}, {})
            }
        }
        compose.onNodeWithText("Low or out of stock").performClick()
        compose.onNodeWithText("Vitamin C").assertDoesNotExist()
        compose.onNode(hasSetTextAction()).performTextInput(" sunshine ")
        compose.onNodeWithText("Sunshine").assertExists()
        compose.onNodeWithContentDescription("Clear search").performClick()
        compose.onNodeWithText("Low or out of stock").performClick()
        compose.onNodeWithText("Vitamin C").assertExists()
    }
}
