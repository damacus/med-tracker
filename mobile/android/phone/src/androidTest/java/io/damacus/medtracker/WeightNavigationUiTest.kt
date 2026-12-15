package io.damacus.medtracker

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.ui.dashboard.SidebarNavigation
import io.damacus.medtracker.ui.theme.MedTrackerTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class WeightNavigationUiTest {
    @get:Rule val compose = createComposeRule()

    @Test fun drawerOpensWeightDestination() {
        var destination: String? = null
        compose.setContent {
            MedTrackerTheme {
                SidebarNavigation(
                    session = AppSession("https://example.test", null),
                    activeSection = "Home",
                    onNavigateToProfile = {},
                    onNavigateToSection = { destination = it },
                    onLogoutClick = {}
                )
            }
        }

        compose.onNodeWithText("Weight").assertIsDisplayed().performClick()
        assertEquals("Weight", destination)
    }
}
