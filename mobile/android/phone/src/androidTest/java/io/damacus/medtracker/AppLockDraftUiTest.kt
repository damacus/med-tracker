package io.damacus.medtracker

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTextReplacement
import io.damacus.medtracker.auth.ProtectedSessionContent
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.ui.healthevents.HealthEventFormDialog
import org.junit.Rule
import org.junit.Test

class AppLockDraftUiTest {
    @get:Rule val compose = createComposeRule()

    @Test fun privateDialogReturnsWithItsDraftOnlyForTheSameSession() {
        val revision = mutableStateOf("session-a")
        val shielded = mutableStateOf(false)
        compose.setContent {
            MaterialTheme {
                ProtectedSessionContent(
                    sessionKey = revision.value,
                    shielded = shielded.value,
                    lockContent = { Text("Locked") }
                ) {
                    HealthEventFormDialog(
                        people = listOf(PersonDto(id = 1, name = "Fictional person")),
                        onDismiss = {},
                        onSubmit = { _, _, _ -> }
                    )
                }
            }
        }

        compose.onNodeWithText("Title / Side Effect Name *").performTextReplacement("Fictional draft")
        compose.runOnIdle { shielded.value = true }
        compose.onNodeWithText("Locked").assertIsDisplayed()
        compose.onNodeWithText("Fictional draft").assertDoesNotExist()
        compose.runOnIdle { shielded.value = false }
        compose.onNodeWithText("Fictional draft").assertIsDisplayed()

        compose.runOnIdle {
            shielded.value = true
            revision.value = "session-b"
        }
        compose.runOnIdle { shielded.value = false }
        compose.onNodeWithText("Title / Side Effect Name *").assertIsDisplayed()
        compose.onNodeWithText("Fictional draft").assertDoesNotExist()
    }
}
