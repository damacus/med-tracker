package io.damacus.medtracker.data.api

import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.offline.MeasurementComponent
import io.damacus.medtracker.data.offline.MeasurementSync
import io.damacus.medtracker.data.offline.OfflineQueueRepository
import io.damacus.medtracker.data.offline.WeightAttributes
import io.damacus.medtracker.data.offline.WeightMutation
import io.medtracker.client.infrastructure.Serializer
import io.medtracker.client.models.SyncChangesResponse
import io.medtracker.client.models.SyncSnapshotResponse
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test

class WeightWireContractTest {
    private val person = "276bff14-dd94-41e8-b300-102de072dc81"
    private val id = "2410c17c-6763-4b21-973e-84e50d9d27d7"
    private val cursor = "2026-07-08T07:32:00Z"

    @Test
    fun legacySnapshotAndChangesStillDecodeThroughTheGeneratedContract() {
        val snapshot = Serializer.moshi.adapter(SyncSnapshotResponse::class.java)
            .fromJson(fixture("legacy-snapshot"))
        val changes = Serializer.moshi.adapter(SyncChangesResponse::class.java)
            .fromJson(fixture("legacy-changes"))
        assertNotNull(snapshot)
        assertEquals(listOf("HealthEvent"), changes!!.data.changes.map { it.recordType })
        assertEquals(emptyList<Any>(), changes.data.tombstones)
    }

    @Test
    fun explicitOptInUsesScopedSnapshotAndInclusiveChangesAndRefetchesTheReading() = runBlocking {
        MockWebServer().use { server ->
            val transport = HttpWeightTransport(server.url("/").toString(), 2, "token", person, OkHttpClient())
            listOf("weight-snapshot", "weight-changes", "weight-reading").forEach { sample ->
                server.enqueue(MockResponse().setBody(fixture(sample)))
            }
            val snapshot = (transport.snapshot() as ApiResult.Success).data
            val changes = (transport.changes(snapshot.cursor) as ApiResult.Success).data
            val reading = (transport.get(changes.changedIds.single()) as ApiResult.Success).data

            assertEquals(id, reading.portableId)
            assertEquals("182.1", reading.components.single().value)
            assertEquals("82.599170577", reading.normalisedComponents.single().value)
            assertEquals(listOf(id), changes.deletedIds)
            assertEquals(listOf(person), snapshot.permissions.filter { it.write }.map { it.personId })
            assertEquals(snapshot.readings.single(), reading)

            val snapshotRequest = server.takeRequest()
            assertEquals("Bearer token", snapshotRequest.getHeader("Authorization"))
            assertEquals("/api/v1/households/2/sync/snapshot?measurements=true", snapshotRequest.path)
            val changeRequest = server.takeRequest().requestUrl!!
            assertEquals("true", changeRequest.queryParameter("measurements"))
            assertEquals(cursor, changeRequest.queryParameter("cursor"))
            assertEquals("/api/v1/households/2/measurements/$id", server.takeRequest().path)
        }
    }

    @Test
    fun entryAuthorisationDoesNotDecodeUnrelatedHistory() = runBlocking {
        MockWebServer().use { server ->
            val url = server.url("/").toString()
            val transport = HttpWeightTransport(url, 2, "token", person, OkHttpClient())
            server.enqueue(MockResponse().setBody("""
                {"data":{"cursor":"$cursor","capabilities":{"measurements":[{"person_id":"$person","write":true}]},
                "records":{"measurements":[{"unexpected":"invalid for a reading"}]}}}
            """.trimIndent()))
            val sync = MeasurementSync(OfflineQueueRepository())
            val scope = sync.select(SessionOwner(url, 1, 2), "revision", person,
                includeHistory = false, requireWriteAccess = true)
            sync.refresh(scope, transport)

            assertEquals(MeasurementSync.Access.WRITABLE, sync.access.value)
            assertEquals(emptyList<Any>(), sync.history.value)
            assertEquals(1, server.requestCount)
            assertEquals("/api/v1/households/2/sync/snapshot?measurements=true", server.takeRequest().path)
        }
    }

    @Test
    fun createBatchKeepsItsPortableIdentityAndReplayKey() = runBlocking {
        MockWebServer().use { server ->
            val transport = HttpWeightTransport(server.url("/").toString(), 2, "token", person, OkHttpClient())
            server.enqueue(MockResponse().setBody("""{"data":{"applied":true,"results":[]}}"""))
            val fields = WeightAttributes(
                "2026-07-08T08:32:00+01:00", "Europe/London", listOf(MeasurementComponent("mass", "182.1", "[lb_av]"))
            )
            val key = "45b9cb04-ae0d-4c25-9102-da2fb6d4b682"
            assertEquals(ApiResult.Success(Unit), transport.submit(key, person, WeightMutation.Create(id, fields)))
            val request = server.takeRequest()
            assertEquals("/api/v1/households/2/sync/batches", request.path)
            assertEquals(key, request.getHeader("Idempotency-Key"))
            assertEquals(Json.parseToJsonElement(fixture("weight-batch")), Json.parseToJsonElement(request.body.readUtf8()))
        }
    }

    @Test
    fun legacyWeightScopeKeepsOtherTypesOutOfWeightHistory() = runBlocking {
        MockWebServer().use { server ->
            val url = server.url("/").toString()
            val transport = HttpWeightTransport(url, 2, "token", person, OkHttpClient())
            val snapshot = Json.parseToJsonElement(fixture("weight-snapshot"))
                .toString().replace("\"body_weight\"", "\"temperature\"")
            server.enqueue(MockResponse().setBody(snapshot))
            server.enqueue(MockResponse().setBody("""{"data":{"cursor":"$cursor","changes":[],"tombstones":[]}}"""))
            val sync = MeasurementSync(OfflineQueueRepository())
            val scope = sync.select(SessionOwner(url, 1, 2), "revision", person)

            sync.refresh(scope, transport)

            assertEquals(MeasurementSync.Access.WRITABLE, sync.access.value)
            assertEquals(emptyList<Any>(), sync.history.value)
        }
    }

    private fun fixture(name: String): String = requireNotNull(javaClass.getResource("/measurements/$name.json")).readText()
}
