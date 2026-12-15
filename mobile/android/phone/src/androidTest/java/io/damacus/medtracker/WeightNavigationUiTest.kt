package io.damacus.medtracker

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.dp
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

    @Test fun signOutRemainsReachableInACompactDrawer() {
        var signedOut = false
        compose.setContent {
            MedTrackerTheme {
                Box(Modifier.height(320.dp)) {
                    SidebarNavigation(
                        session = AppSession("https://example.test", null),
                        activeSection = "Weight",
                        onNavigateToProfile = {},
                        onLogoutClick = { signedOut = true }
                    )
                }
            }
        }

        compose.onNodeWithText("Weight").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Sign Out").performScrollTo().assertIsDisplayed().performClick()
        assertEquals(true, signedOut)
    }
}
