package io.damacus.medtracker

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.test.espresso.Espresso.closeSoftKeyboard
import androidx.test.platform.app.InstrumentationRegistry
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.compose.LocalLifecycleOwner
import io.damacus.medtracker.auth.ProtectedSessionContent
import io.damacus.medtracker.data.CredentialStore
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.data.model.SessionPayload
import io.damacus.medtracker.data.model.UserDto
import io.damacus.medtracker.data.network.NetworkMonitor
import io.damacus.medtracker.data.offline.AndroidWeightTracking
import io.damacus.medtracker.data.offline.OfflineQueueRepository
import io.damacus.medtracker.data.offline.WeightChanges
import io.damacus.medtracker.data.offline.WeightMutation
import io.damacus.medtracker.data.offline.WeightPermission
import io.damacus.medtracker.data.offline.WeightSnapshot
import io.damacus.medtracker.data.offline.WeightReading
import io.damacus.medtracker.data.offline.WeightTransport
import io.damacus.medtracker.ui.measurements.MeasurementsRoute
import io.damacus.medtracker.ui.theme.MedTrackerTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneId
import java.util.concurrent.ConcurrentHashMap
import org.junit.Rule
import org.junit.Test

class MeasurementsNavigationUiTest {
    @get:Rule val compose = createComposeRule()

    @Test fun authorisedCarerRecordsCorrectsAndDeletesStandaloneReadings() {
        withMeasurementFixture {
            val today = LocalDate.now(ZoneId.of("Europe/London")).toString()
            tap("Record a reading")
            tap("Blood pressure")
            compose.onNodeWithText("Fictional Person").assertIsDisplayed()
            input("Systolic", "120")
            tap("Save")
            visible("Enter a number for diastolic.")
            input("Diastolic", "80")
            input("Pulse (bpm) (optional)", "62")
            capture("measurement-pressure-record")
            tap("Save and record another")
            tap("Height")
            tap("Unit: cm")
            compose.onNodeWithText("ft and in").performClick()
            input("Feet", "5")
            input("Inches", "10")
            visible(today)
            tap("Save")
            visible("Search measurements")
            input("Search measurements", "blood pressure")
            visible("120/80 mmHg · 62 bpm · $today")
            tap("Blood pressure history")
            visible("Systolic · mmHg · 120.0 to 120.0")
            visible("Diastolic · mmHg · 80.0 to 80.0")
            capture("measurement-pressure-history")
            tap("Correct 120/80 mmHg · 62 bpm on $today")
            input("Systolic", "122", replace = true)
            tap("Save")
            visible("122/80 mmHg · 62 bpm")
            tap("Delete 122/80 mmHg · 62 bpm on $today")
            compose.onNodeWithText("Delete reading?").assertIsDisplayed()
            compose.onNodeWithText("Delete reading", substring = false).performClick()
            visible("No readings in this date range.")
            tap("All measurements")
            input("Search measurements", "height", replace = true)
            visible("5 ft 10 in · $today")
            tap("Record a reading")
            tap("Height")
            visible("Unit: ft and in")
        }
    }

    @Test fun activeMeasurementDraftReturnsAfterLockAndFreshWriteAccess() {
        val shielded = mutableStateOf(false)
        val owner = object : LifecycleOwner {
            override val lifecycle = LifecycleRegistry(this)
        }
        compose.runOnIdle { owner.lifecycle.currentState = Lifecycle.State.RESUMED }

        withMeasurementFixture(owner, shielded) {
            tap("Record a reading")
            tap("Blood pressure")
            input("Systolic", "120")
            compose.runOnIdle {
                shielded.value = true
                owner.lifecycle.currentState = Lifecycle.State.STARTED
            }
            visible("Locked fixture")
            compose.onNodeWithText("120").assertDoesNotExist()
            compose.runOnIdle {
                owner.lifecycle.currentState = Lifecycle.State.RESUMED
                shielded.value = false
            }
            visible("120")
            tap("Save")
            visible("Enter a number for diastolic.")
        }
    }

    private fun withMeasurementFixture(
        owner: LifecycleOwner? = null,
        shielded: State<Boolean> = mutableStateOf(false),
        assertions: () -> Unit
    ) {
        val worker = CoroutineScope(Dispatchers.IO)
        try {
            val sessions = SessionManager(object : CredentialStore {
                override fun read(): String? = null
                override fun write(value: String) = Unit
                override fun clear() = Unit
            })
            sessions.saveSession(SessionPayload(
                accessToken = "fictional-token", refreshToken = "fictional-refresh",
                me = UserDto(id = 1), household = HouseholdDto(id = 2)
            ), "https://example.test/")
            val portable = "276bff14-dd94-41e8-b300-102de072dc81"
            val api = FictionalMeasurements(portable)
            val network = object : NetworkMonitor { override val isOnline = MutableStateFlow(true) }
            val tracking = AndroidWeightTracking(sessions, OfflineQueueRepository(), network, worker,
                catalogueTransportFor = { _, _, _, _ -> api })
            val session = sessions.sessionState.value
            compose.setContent {
                MedTrackerTheme {
                    CompositionLocalProvider(LocalLifecycleOwner provides (owner ?: LocalLifecycleOwner.current)) {
                        ProtectedSessionContent(session.revision, shielded.value, retainDrafts = owner != null, lockContent = {
                            Text("Locked fixture")
                        }) {
                            Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                                MeasurementsRoute(session.revision, session.owner,
                                    listOf(PersonDto(1, portable, "Fictional Person")), 1, true, tracking, {})
                            }
                        }
                    }
                }
            }
            compose.waitUntil(5_000) {
                compose.onAllNodes(hasText("Record a reading") and isEnabled()).fetchSemanticsNodes().isNotEmpty()
            }
            assertions()
        } finally {
            worker.cancel()
        }
    }

    private fun capture(name: String) {
        if (InstrumentationRegistry.getArguments().getString("measurementScreenshots") != "true") return
        closeSoftKeyboard()
        compose.waitForIdle()
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val bitmap = checkNotNull(instrumentation.uiAutomation.takeScreenshot())
        try {
            val completeFile = File(instrumentation.targetContext.filesDir, "$name.png")
            val temporaryFile = File(completeFile.parentFile, "$name.tmp")
            temporaryFile.outputStream().use { file ->
                check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, file))
            }
            Files.move(temporaryFile.toPath(), completeFile.toPath(), ATOMIC_MOVE, REPLACE_EXISTING)
        } finally {
            bitmap.recycle()
        }
    }

    private fun visible(text: String) {
        val node = compose.onNodeWithText(text)
        compose.waitUntil(5_000) {
            if (runCatching { node.assertIsDisplayed() }.isSuccess) true
            else runCatching {
                compose.onNode(hasScrollAction()).performScrollToNode(hasText(text))
                node.assertIsDisplayed()
            }.isSuccess
        }
    }

    private fun tap(text: String) {
        visible(text)
        compose.onNodeWithText(text).performClick()
    }

    private fun input(label: String, value: String, replace: Boolean = false) {
        visible(label)
        val field = compose.onNodeWithText(label)
        if (replace) field.performTextReplacement(value) else field.performTextInput(value)
    }

    private class FictionalMeasurements(private val person: String) : WeightTransport {
        private val rows = ConcurrentHashMap<String, WeightReading>()
        private val tombstones = ConcurrentHashMap.newKeySet<String>()

        override suspend fun snapshot() = ApiResult.Success(
            WeightSnapshot("cursor", listOf(WeightPermission(person, true)), rows.values.toList(), "Europe/London")
        )

        override suspend fun permissionsSnapshot() = snapshot()

        override suspend fun changes(inclusiveCursor: String) =
            ApiResult.Success(WeightChanges("cursor", rows.keys.toList(), tombstones.toList()))

        override suspend fun get(portableId: String): ApiResult<WeightReading> =
            rows[portableId]?.let { ApiResult.Success(it) } ?: ApiResult.Error(null, "Unavailable", 404)

        override suspend fun submit(key: String, personId: String, mutation: WeightMutation): ApiResult<Unit> {
            if (personId != person) return ApiResult.Error(null, "Forbidden", 403)
            val id = mutation.portableId
            val old = rows[id]
            val version = (old?.version ?: 0) + 1
            val attributes = when (mutation) {
                is WeightMutation.Create -> {
                    if (id in tombstones || old != null) return ApiResult.Error(null, "Conflict", 409)
                    mutation.attributes
                }
                is WeightMutation.Update -> {
                    if (old?.etag != mutation.ifMatch) return ApiResult.Error(null, "Stale", 412)
                    mutation.attributes
                }
                is WeightMutation.Delete -> {
                    if (old?.etag != mutation.ifMatch) return ApiResult.Error(null, "Stale", 412)
                    rows.remove(id)
                    tombstones.add(id)
                    return ApiResult.Success(Unit)
                }
            }
            rows[id] = WeightReading(
                portableId = id, personId = person, observedAt = attributes.observedAt, timeZone = attributes.timeZone,
                localDate = OffsetDateTime.parse(attributes.observedAt).toLocalDate().toString(),
                components = attributes.components, normalisedComponents = attributes.components,
                version = version, etag = "\"v$version\"", createdAt = old?.createdAt ?: attributes.observedAt,
                updatedAt = attributes.observedAt, createdBy = "fictional-carer", updatedBy = "fictional-carer",
                note = attributes.note, kind = attributes.kind, context = attributes.context
            )
            return ApiResult.Success(Unit)
        }
    }
}
