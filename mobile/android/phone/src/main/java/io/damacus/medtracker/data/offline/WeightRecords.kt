package io.damacus.medtracker.data.offline

import io.damacus.medtracker.data.api.ApiResult
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.util.UUID

@Serializable
data class MeasurementComponent(val code: String, val value: String, val unit: String)

@Serializable
data class WeightAttributes(
    @SerialName("observed_at") val observedAt: String,
    @SerialName("time_zone") val timeZone: String,
    val components: List<MeasurementComponent>,
    val note: String? = null,
    val kind: String = "body_weight",
    val context: Map<String, String>? = null
)

@Serializable
data class WeightReading(
    @SerialName("portable_id") val portableId: String,
    @SerialName("person_id") val personId: String,
    @SerialName("observed_at") val observedAt: String,
    @SerialName("time_zone") val timeZone: String,
    @SerialName("local_date") val localDate: String,
    val components: List<MeasurementComponent>,
    @SerialName("normalised_components") val normalisedComponents: List<MeasurementComponent>,
    val version: Long,
    val etag: String,
    @SerialName("created_at") val createdAt: String,
    @SerialName("updated_at") val updatedAt: String,
    @SerialName("created_by") val createdBy: String,
    @SerialName("updated_by") val updatedBy: String,
    val note: String? = null,
    val kind: String = "body_weight",
    val context: Map<String, String>? = null
)

@Serializable
sealed class WeightMutation {
    abstract val portableId: String

    @Serializable
    @SerialName("create")
    data class Create(
        override val portableId: String = UUID.randomUUID().toString(),
        val attributes: WeightAttributes
    ) : WeightMutation()

    @Serializable
    @SerialName("update")
    data class Update(
        override val portableId: String,
        val ifMatch: String,
        val attributes: WeightAttributes
    ) : WeightMutation()

    @Serializable
    @SerialName("delete")
    data class Delete(override val portableId: String, val ifMatch: String) : WeightMutation()
}

@Serializable
data class WeightPermission(@SerialName("person_id") val personId: String, val write: Boolean)

data class WeightSnapshot(
    val cursor: String,
    val permissions: List<WeightPermission>,
    val readings: List<WeightReading>,
    val timeZone: String? = null
)

data class WeightChanges(val cursor: String, val changedIds: List<String>, val deletedIds: List<String>)

interface WeightTransport {
    suspend fun snapshot(): ApiResult<WeightSnapshot>
    suspend fun permissionsSnapshot(): ApiResult<WeightSnapshot>
    suspend fun changes(inclusiveCursor: String): ApiResult<WeightChanges>
    suspend fun get(portableId: String): ApiResult<WeightReading>
    suspend fun submit(key: String, personId: String, mutation: WeightMutation): ApiResult<Unit>
}
