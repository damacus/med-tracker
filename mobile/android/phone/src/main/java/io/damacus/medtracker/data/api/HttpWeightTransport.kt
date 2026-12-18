package io.damacus.medtracker.data.api

import io.damacus.medtracker.data.offline.WeightChanges
import io.damacus.medtracker.data.offline.WeightMutation
import io.damacus.medtracker.data.offline.WeightPermission
import io.damacus.medtracker.data.offline.WeightReading
import io.damacus.medtracker.data.offline.WeightSnapshot
import io.damacus.medtracker.data.offline.WeightTransport
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import kotlin.coroutines.resume

class HttpWeightTransport(
    baseUrl: String,
    householdId: Long,
    accessToken: String,
    private val personId: String,
    callFactory: Call.Factory = HttpLoggingPolicy.client(),
    private val catalogue: Boolean = false
) : WeightTransport {
    private val base = "${baseUrl.trimEnd('/')}/api/v1/households/$householdId/".toHttpUrl()
    private val calls = RequestAuthCallFactory(callFactory, accessToken)
    private val json = Json { ignoreUnknownKeys = true }

    override suspend fun snapshot() = request(snapshotRequest()) {
        val data = json.decodeFromString<Envelope<Snapshot>>(it).data
        WeightSnapshot(data.cursor, data.capabilities.measurements, data.records.measurements, data.capabilities.timeZone)
    }

    override suspend fun permissionsSnapshot() = request(snapshotRequest()) {
        val data = json.decodeFromString<Envelope<PermissionsSnapshot>>(it).data
        WeightSnapshot(data.cursor, data.capabilities.measurements, emptyList(), data.capabilities.timeZone)
    }

    private fun snapshotRequest() =
        Request.Builder().url(measurementQuery("sync", "snapshot").addQueryParameter("measurements", "true").build())

    override suspend fun changes(inclusiveCursor: String) = request(
        Request.Builder().url(
            measurementQuery("sync", "changes")
                .addQueryParameter("measurements", "true")
                .addQueryParameter("cursor", inclusiveCursor)
                .build()
        )
    ) {
        val data = json.decodeFromString<Envelope<Changes>>(it).data
        val changes = data.changes.filter { row -> row.appliesTo(personId) }
        WeightChanges(
            data.cursor,
            changes.filter { row -> row.action == "create" || row.action == "update" }.map { row -> row.portableId },
            (data.tombstones.filter { row -> row.appliesTo(personId) } +
                changes.filter { row -> row.action == "delete" }).map { row -> row.portableId }
        )
    }

    override suspend fun get(portableId: String) = request(
        Request.Builder().url(measurementQuery("measurements", portableId).build())
    ) { json.decodeFromString<Envelope<WeightReading>>(it).data }

    override suspend fun submit(key: String, personId: String, mutation: WeightMutation): ApiResult<Unit> {
        require(personId == this.personId)
        val operation = buildJsonObject {
            put("resource_type", "measurement")
            put("id", mutation.portableId)
            when (mutation) {
                is WeightMutation.Create -> {
                    put("action", "create")
                    val fields = json.encodeToJsonElement(mutation.attributes).jsonObject
                    put("attributes", buildJsonObject {
                        fields.forEach { (name, value) -> put(name, value) }
                        put("person_id", personId)
                        put("kind", mutation.attributes.kind)
                    })
                }
                is WeightMutation.Update -> {
                    put("action", "update")
                    put("if_match", mutation.ifMatch)
                    put("attributes", buildJsonObject {
                        json.encodeToJsonElement(mutation.attributes).jsonObject.forEach { (name, value) ->
                            put(name, value)
                        }
                        put("kind", mutation.attributes.kind)
                    })
                }
                is WeightMutation.Delete -> {
                    put("action", "delete")
                    put("if_match", mutation.ifMatch)
                }
            }
        }
        val body = json.encodeToString(EnvelopeBatch(Batch(listOf(operation))))
            .toRequestBody("application/json".toMediaType())
        return request(
            Request.Builder().url(endpoint("sync", "batches"))
                .header("Idempotency-Key", key)
                .post(body)
        ) { receipt ->
            if (!json.decodeFromString<Envelope<Receipt>>(receipt).data.applied) {
                throw SerializationException("Batch was not applied")
            }
        }
    }

    private fun measurementQuery(vararg path: String) = endpoint(*path).newBuilder().apply {
        if (catalogue) addQueryParameter("measurement_catalogue", "true")
    }

    private fun endpoint(vararg path: String): HttpUrl = base.newBuilder().apply {
        path.forEach(::addPathSegment)
    }.build()

    private suspend fun <T> request(builder: Request.Builder, decode: (String) -> T): ApiResult<T> =
        suspendCancellableCoroutine { continuation ->
            val call = calls.newCall(builder.build())
            continuation.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    continuation.resume(ApiResult.NetworkError(e))
                }

                override fun onResponse(call: Call, response: Response) {
                    val result = response.use {
                        if (!response.isSuccessful) {
                            ApiResult.Error(null, "Weight request failed", response.code)
                        } else {
                            try {
                                ApiResult.Success(decode(response.body.string()))
                            } catch (_: SerializationException) {
                                ApiResult.Error(null, "Weight response was invalid")
                            } catch (error: IOException) {
                                ApiResult.NetworkError(error)
                            }
                        }
                    }
                    continuation.resume(result)
                }
            })
        }

    @Serializable
    private data class Envelope<T>(val data: T)

    @Serializable
    private data class Snapshot(val cursor: String, val records: Records, val capabilities: Permissions)

    @Serializable
    private data class PermissionsSnapshot(val cursor: String, val capabilities: Permissions)

    @Serializable
    private data class Records(val measurements: List<WeightReading>)

    @Serializable
    private data class Permissions(
        val measurements: List<WeightPermission>,
        @SerialName("time_zone") val timeZone: String? = null
    )

    @Serializable
    private data class Changes(val cursor: String, val changes: List<Change>, val tombstones: List<Change>)

    @Serializable
    private data class Change(
        @SerialName("record_type") val recordType: String,
        @SerialName("record_portable_id") val portableId: String,
        val action: String,
        val metadata: JsonObject
    ) {
        fun appliesTo(personId: String): Boolean =
            recordType == "Measurement" && metadata["person_portable_id"] == JsonPrimitive(personId)
    }

    @Serializable
    private data class EnvelopeBatch(val batch: Batch)

    @Serializable
    private data class Batch(val operations: List<JsonObject>)

    @Serializable
    private data class Receipt(val applied: Boolean)
}
