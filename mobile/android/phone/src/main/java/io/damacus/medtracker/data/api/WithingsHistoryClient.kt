package io.damacus.medtracker.data.api

import java.io.IOException
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import okhttp3.CacheControl
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Request
import okhttp3.Response
import okhttp3.logging.HttpLoggingInterceptor

internal class WithingsHistoryClient(
    private val callFactory: Call.Factory = HttpLoggingPolicy.client().newBuilder()
        .followRedirects(false)
        .apply { interceptors().removeAll { it is HttpLoggingInterceptor } }
        .build()
) {
    private val json = Json { ignoreUnknownKeys = true }

    suspend fun available(baseUrl: String, accessToken: String?): Boolean =
        request(baseUrl, accessToken, null, head = true) is ApiResult.Success

    suspend fun load(baseUrl: String, accessToken: String?, cursor: WithingsCursor? = null): ApiResult<WithingsHistoryPage> =
        request(baseUrl, accessToken, cursor, head = false)

    private suspend fun request(
        baseUrl: String,
        accessToken: String?,
        cursor: WithingsCursor?,
        head: Boolean
    ): ApiResult<WithingsHistoryPage> {
        if (accessToken.isNullOrBlank()) return ApiResult.Error(null, "Sign in required", 401)
        val base = baseUrl.toHttpUrlOrNull() ?: return ApiResult.Error(null, "Withings history is unavailable")
        val url = base.newBuilder()
            .addPathSegments("api/v1/auth/profile/connected-services/withings/observations")
            .apply {
                if (cursor != null) {
                    addQueryParameter("before_time", cursor.beforeTime)
                    addQueryParameter("before_id", cursor.beforeId)
                }
            }
            .build()
        val request = Request.Builder().url(url)
            .apply { if (head) head() }
            .cacheControl(CacheControl.Builder().noCache().noStore().build())
            .header("Accept", "application/json")
            .build()

        return suspendCancellableCoroutine { continuation ->
            val call = RequestAuthCallFactory(callFactory, accessToken).newCall(request)
            continuation.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    continuation.resume(networkError())
                }

                override fun onResponse(call: Call, response: Response) {
                    val result = response.use {
                        if ((head && response.isSuccessful) || (!head && response.code == 404)) {
                            ApiResult.Success(WithingsHistoryPage(emptyList(), null))
                        } else if (!response.isSuccessful) {
                            ApiResult.Error(null, "Withings history is unavailable", response.code)
                        } else {
                            try {
                                ApiResult.Success(json.decodeFromString<WithingsHistoryResponse>(response.body.string())
                                    .let { WithingsHistoryPage(it.data, it.meta.nextCursor) })
                            } catch (_: SerializationException) {
                                ApiResult.Error(null, "Withings history response was invalid")
                            } catch (_: IOException) {
                                networkError()
                            }
                        }
                    }
                    continuation.resume(result)
                }
            })
        }
    }

    private fun networkError() = ApiResult.NetworkError(IOException("Withings history request failed"))
}

internal data class WithingsHistoryPage(
    val observations: List<WithingsObservation>,
    val nextCursor: WithingsCursor?
)

@Serializable
internal data class WithingsCursor(
    @SerialName("before_time") val beforeTime: String,
    @SerialName("before_id") val beforeId: String
)

@Serializable
internal data class WithingsObservation(
    val id: String,
    val category: String,
    @SerialName("observed_at") val observedAt: String,
    val content: WithingsContent
)

@Serializable
internal data class WithingsContent(
    val type: String,
    val components: List<WithingsMetric> = emptyList(),
    val metrics: List<WithingsMetric> = emptyList(),
    val day: String? = null,
    val start: String? = null,
    val end: String? = null,
    val kind: String? = null,
    @SerialName("sample_count") val sampleCount: Int? = null,
    @SerialName("missing_count") val missingCount: Int? = null,
    val samples: List<WithingsSample> = emptyList(),
    val text: String? = null
)

@Serializable
internal data class WithingsSample(val at: String, val value: String? = null)

@Serializable
internal data class WithingsMetric(val code: String, val value: String, val unit: String)

@Serializable
private data class WithingsHistoryResponse(val data: List<WithingsObservation>, val meta: WithingsHistoryMeta)

@Serializable
private data class WithingsHistoryMeta(@SerialName("next_cursor") val nextCursor: WithingsCursor? = null)
