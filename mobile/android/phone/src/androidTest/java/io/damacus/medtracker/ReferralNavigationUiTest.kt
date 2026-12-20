package io.damacus.medtracker

import android.graphics.Bitmap
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Surface
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import android.view.KeyEvent
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.test.espresso.Espresso.closeSoftKeyboard
import androidx.test.espresso.Espresso.pressBack
import androidx.test.platform.app.InstrumentationRegistry
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.PersonalReferrals
import io.damacus.medtracker.data.model.DashboardData
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.data.model.SessionPayload
import io.damacus.medtracker.data.model.UserDto
import io.damacus.medtracker.ui.dashboard.SidebarNavigation
import io.damacus.medtracker.ui.referrals.HealthRoute
import io.damacus.medtracker.ui.theme.MedTrackerTheme
import io.medtracker.client.apis.ReferralsApi.SectionListPersonalReferrals as Section
import io.medtracker.client.models.PersonalReferral
import io.medtracker.client.models.PersonalReferralCollection
import io.medtracker.client.models.PersonalReferralCollectionMeta
import io.medtracker.client.models.PersonalReferralEvidence
import io.medtracker.client.models.PersonalReferralEvidenceInput
import io.medtracker.client.models.PersonalReferralEvidenceRecordedBy
import io.medtracker.client.models.PersonalReferralEvidenceUpdate
import io.medtracker.client.models.PersonalReferralInput
import io.medtracker.client.models.PersonalReferralSummary
import io.medtracker.client.models.ReferralStatus
import kotlinx.coroutines.CompletableDeferred
import java.io.File
import java.time.OffsetDateTime
import java.util.UUID
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class ReferralNavigationUiTest {
    @get:Rule val compose = createComposeRule()
    private val api = FictionalReferrals()
    private val dark = mutableStateOf(false)
    private val session = mutableStateOf(AppSession("https://example.test/", SessionPayload(
        "fictional", refreshToken = "refresh", me = UserDto(id = 7, personId = 11), household = HouseholdDto(42)
    )))
    private val dashboard = mutableStateOf(DashboardData(
        people = listOf(PersonDto(7, name = "Pat Example"), PersonDto(11, name = "Alex Example"))
    ))

    private fun start() {
        val health = mutableStateOf(false)
        compose.setContent {
            MedTrackerTheme(darkTheme = dark.value) {
                Surface(Modifier.fillMaxSize().safeDrawingPadding()) {
                    if (!health.value) {
                        SidebarNavigation(session = session.value, activeSection = "Home", onNavigateToProfile = {},
                            onNavigateToSection = { health.value = it == "Health" }, onLogoutClick = {})
                    } else {
                        HealthRoute(session.value, dashboard.value,
                            select = { dashboard.value = dashboard.value.copy(selectedPersonId = it) },
                            onMeasurements = {}, onWeight = {}, onExit = { health.value = false },
                            referrals = { assertEquals(11L, it); api })
                    }
                }
            }
        }
        compose.onNodeWithText("Health").performScrollTo().performClick()
    }

    @Test fun onlyTheSelectedOwnerCanOpenReferralsAndSignOutClearsTheDraft() {
        start()
        tap("Pat Example")
        compose.onNodeWithText("Referrals").assertDoesNotExist()
        tap("Change person")
        tap("Alex Example")
        tap("Referrals")
        tap("Add referral")
        input("What is the referral for?", "Private draft")
        compose.runOnIdle { session.value = AppSession("https://example.test/", null) }
        compose.onNodeWithText("Private draft").assertDoesNotExist()
        compose.onNodeWithText("Alex Example").assertDoesNotExist()
    }

    @Test fun missingIdentityAndDeniedAccessRemainPrivate() {
        val signedIn = session.value
        session.value = signedIn.copy(sessionPayload = signedIn.sessionPayload?.copy(me = null))
        start()
        compose.onNodeWithText("Profile unavailable. Use Refresh to try again.").assertIsDisplayed()
        compose.onNodeWithText("Alex Example").assertDoesNotExist()
        compose.runOnIdle { session.value = signedIn }
        tap("Alex Example")
        api.denied = true
        tap("Referrals")
        visible("Referrals are unavailable.")
        compose.onNodeWithText("Add referral").assertDoesNotExist()
        compose.onNodeWithText("Sensitive server detail").assertDoesNotExist()
        api.denied = false
        tap("Retry")
        visible("No current referrals.")
    }

    @Test fun discussionStartsInHistoryOnly() {
        start()
        tap("Alex Example")
        tap("Referrals")
        tap("Add referral")
        input("What is the referral for?", "Fictional discussion")
        choose("Status: Choose", "Discussed")
        input("Source", "Personal recollection")
        submit("Save referral")
        visible("Current status: Discussed")
        pressBack()
        visible("Past referrals")
        visible("Fictional discussion")
        pressBack()
        visible("No current referrals.")
    }

    @Test fun delayedWaitingPageCannotReplacePastReferrals() {
        val delayed = CompletableDeferred<Unit>()
        api.delayNextPage = delayed
        start()
        tap("Alex Example")
        tap("Referrals")
        tap("Show more referrals")
        visible("Loading…")
        tap("Past referrals")
        compose.waitForIdle()
        delayed.complete(Unit)
        visible("No past referrals.")
        compose.onNodeWithText("Waiting page").assertDoesNotExist()
    }

    @Test fun ownerRecordsEvidenceWithoutChangingStatusForHistory() {
        start()
        tap("Alex Example")
        val keyboard = InstrumentationRegistry.getInstrumentation()
        for (step in 1..4) {
            keyboard.sendKeyDownUpSync(KeyEvent.KEYCODE_TAB)
            if (compose.onNode(hasText("Referrals") and isFocused()).isDisplayed()) break
        }
        compose.onNodeWithText("Referrals").assertHasClickAction().assertIsFocused()
        keyboard.sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER)
        visible("No current referrals.")
        tap("Add referral")
        input("What is the referral for?", "Fictional MRI")
        choose("Status: Choose", "Sent")
        input("Source", "Letter")
        input("Expected window (optional)", "A few weeks")
        input("Private notes (optional)", "My own notes")
        capture("form")
        submit("Save referral")
        visible("Date unknown")
        visible("Recorded by Alex Example · 2 Jan 2026, 10:00 +00:00")
        visible("Private notes: My own notes")
        visible("Expected window: A few weeks")
        pressBack()
        visible("Sent")
        for (pressure in listOf("overdue", "days left", "reminder", "weeks ago")) {
            compose.onNodeWithText(pressure, substring = true, ignoreCase = true).assertDoesNotExist()
        }
        capture("waiting")
        tap("Fictional MRI")
        tap("Record update")
        choose("Update type: Current", "Historical")
        choose("Status: Choose", "Discussed")
        input("Source", "Personal recollection")
        input("Event date", "2025")
        submit("Save update")
        compose.onNodeWithText("Use YYYY-MM or YYYY-MM-DD with a valid month or date.").performScrollTo()
        input("Event date", "2025-12")
        submit("Save update")
        visible("Current status: Sent")
        visible("December 2025")
        visible("Historical · Discussed")
        tap("Record update")
        choose("Update type: Current", "Correction")
        choose("Status: Choose", "Planned")
        input("Source", "Phone call")
        input("Event date", "2026-01-05")
        submit("Save update")
        visible("Current status: Planned")
        visible("Correction · Planned")
        visible("5 January 2026")
        visible("Initial · Sent")
        tap("Record update")
        choose("Status: Choose", "Closed")
        choose("Closure reason (optional): Choose", "No longer required")
        input("Closure wording (optional)", "As agreed")
        input("Source", "Letter")
        submit("Save update")
        visible("Current status: Closed")
        visible("Reason: No longer required")
        visible("Closure wording: As agreed")
        pressBack()
        visible("Past referrals")
        tap("Fictional MRI")
        visible("Current status: Closed")
        capture("history")
        pressBack()
        pressBack()
        visible("No current referrals.")
        pressBack()
        visible("Referrals")
    }

    private fun visible(text: String) {
        compose.onNode(hasScrollToIndexAction()).performScrollToNode(hasText(text))
        compose.onNodeWithText(text).assertIsDisplayed()
    }

    private fun tap(text: String) {
        visible(text)
        compose.onNodeWithText(text).assertHasClickAction().performClick()
    }

    private fun input(label: String, value: String) {
        compose.onNodeWithText(label).performScrollTo().performTextReplacement(value)
        closeSoftKeyboard()
    }

    private fun choose(field: String, value: String) {
        submit(field)
        compose.onNodeWithText(value).performScrollTo().performClick()
    }

    private fun submit(label: String) {
        compose.onNodeWithText(label).performScrollTo().performClick()
    }

    private fun capture(name: String) {
        if (InstrumentationRegistry.getArguments().getString("referralScreenshots") != "true") return
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        for (theme in listOf("dark", "light")) {
            compose.runOnIdle { dark.value = theme == "dark" }
            compose.mainClock.advanceTimeBy(500)
            compose.waitForIdle()
            val bitmap = compose.onRoot().captureToImage().asAndroidBitmap()
            try {
                File(instrumentation.targetContext.filesDir, "$name-$theme.png").outputStream().use {
                    check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it))
                }
            } finally {
                bitmap.recycle()
            }
        }
    }
}

private class FictionalReferrals : PersonalReferrals {
    var denied = false
    var delayNextPage: CompletableDeferred<Unit>? = null
    private var record: PersonalReferral? = null

    override suspend fun list(section: Section, after: UUID?): ApiResult<PersonalReferralCollection> {
        if (denied) return ApiResult.Error(null, "Sensitive server detail", 403)
        val delayed = delayNextPage
        if (section == Section.waiting && delayed != null) {
            if (after != null) delayed.await()
            val row = PersonalReferralSummary(UUID.randomUUID(), if (after == null) "First" else "Waiting page", ReferralStatus.sent)
            return ApiResult.Success(PersonalReferralCollection(listOf(row), PersonalReferralCollectionMeta(row.id)))
        }
        val past = setOf(ReferralStatus.discussed, ReferralStatus.attended, ReferralStatus.closed)
        val rows = listOfNotNull(record).filter { (it.status in past) == (section == Section.history) }
            .map { PersonalReferralSummary(it.id, it.title, it.status) }
        return ApiResult.Success(PersonalReferralCollection(rows, PersonalReferralCollectionMeta(null)))
    }

    override suspend fun read(id: UUID) = ApiResult.Success(checkNotNull(record).also { check(it.id == id) })

    override suspend fun create(input: PersonalReferralInput): ApiResult<PersonalReferral> {
        record = PersonalReferral(UUID.randomUUID(), input.title, input.evidence.status,
            listOf(entry(PersonalReferralEvidence.Kind.initial, input.evidence)))
        return ApiResult.Success(checkNotNull(record))
    }

    override suspend fun update(id: UUID, input: PersonalReferralEvidenceUpdate): ApiResult<PersonalReferral> {
        val old = checkNotNull(record)
        check(id == old.id)
        val historical = input.kind == PersonalReferralEvidenceUpdate.Kind.historical
        val addition = entry(PersonalReferralEvidence.Kind.valueOf(input.kind.name), input.evidence)
        record = old.copy(status = if (historical) old.status else addition.status,
            evidence = (old.evidence + addition).sortedBy { it.eventDate ?: "unknown" })
        return ApiResult.Success(checkNotNull(record))
    }

    private fun entry(kind: PersonalReferralEvidence.Kind, input: PersonalReferralEvidenceInput) =
        PersonalReferralEvidence(UUID.randomUUID(), kind, input.status, input.source,
            OffsetDateTime.parse("2026-01-02T10:00Z"), PersonalReferralEvidenceRecordedBy("Alex Example"),
            input.eventDate, input.factualUpdate, input.privateNotes, input.expectedWindow,
            input.closureReason, input.closureWording)
}
