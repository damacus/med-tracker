package io.damacus.medtracker

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.SessionPayload
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test

class AppLockUiTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test fun lockedLaunchHidesTheSavedSessionAndAllowsSignOut() {
        val app = InstrumentationRegistry.getInstrumentation()
            .targetContext.applicationContext as MedTrackerApplication
        assertFalse(
            "The app-lock fixture requires an empty credential store.",
            app.noBackupFilesDir.resolve("session_credentials.enc").exists()
        )
        assertFalse(app.sessionManager.sessionState.value.isLoggedIn)
        val preferences = app.getSharedPreferences("app_lock", Context.MODE_PRIVATE)
        val wasEnabled = preferences.getBoolean("enabled", false)

        try {
            preferences.edit().putBoolean("enabled", true).apply()
            app.sessionManager.saveSession(
                SessionPayload(
                    accessToken = "fixture-access",
                    refreshToken = "fixture-refresh",
                    household = HouseholdDto(id = 1, name = "Private test household")
                ),
                serverUrl = "http://127.0.0.1:1"
            )
            ActivityScenario.launch(MainActivity::class.java).use {
                compose.onNodeWithText("MedTracker is locked").assertIsDisplayed()
                compose.onNodeWithText("Private test household").assertDoesNotExist()
                compose.onNodeWithText("Sign out").performClick()
                compose.onNodeWithText("Instance URL").assertIsDisplayed()
                assertFalse(app.sessionManager.sessionState.value.isLoggedIn)
            }
        } finally {
            app.sessionManager.clearSession()
            preferences.edit().putBoolean("enabled", wasEnabled).apply()
        }
    }
}
