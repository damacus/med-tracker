package io.damacus.medtracker.ui.weight

import android.content.SharedPreferences
import androidx.core.content.edit
import com.squareup.moshi.JsonDataException
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.SessionOwner
import io.damacus.medtracker.data.api.ApiResult
import io.damacus.medtracker.data.api.GeneratedMedTrackerApi
import io.damacus.medtracker.data.api.RequestAuthCallFactory
import io.medtracker.client.apis.AccountApi
import io.medtracker.client.apis.HouseholdApi
import io.medtracker.client.models.MeasurementTrendData
import java.math.BigDecimal
import java.time.DateTimeException
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.CancellationException

enum class WeightDisplay(val wire: String) {
    DIRECTION("direction_only"), AVERAGE("average_only"), READINGS("readings_and_average")
}

enum class WeightPeriod(val wire: String) {
    ROLLING("rolling_7d"), CALENDAR("calendar_week")
}

data class WeightChoices(
    val display: WeightDisplay = WeightDisplay.DIRECTION,
    val period: WeightPeriod = WeightPeriod.ROLLING
)

data class WeightQuery(val personId: String, val from: LocalDate, val until: LocalDate, val choices: WeightChoices)

data class WeightCoverage(
    val start: LocalDate,
    val end: LocalDate,
    val recorded: Int,
    val possible: Int,
    val partial: Boolean
)

enum class WeightDirection { UP, DOWN, STEADY }

data class WeightDirectionPoint(val coverage: WeightCoverage, val position: Int?, val direction: WeightDirection?)
data class WeightNumberPoint(val coverage: WeightCoverage, val average: BigDecimal?)
data class WeightRawPoint(val date: LocalDate, val value: BigDecimal)

sealed interface WeightTrend {
    data class Direction(val points: List<WeightDirectionPoint>) : WeightTrend
    data class Averages(val points: List<WeightNumberPoint>) : WeightTrend
    data class Readings(val points: List<WeightNumberPoint>, val readings: List<WeightRawPoint>) : WeightTrend
}

interface WeightTrendGateway {
    suspend fun load(session: AppSession, query: WeightQuery): ApiResult<WeightTrend>
    suspend fun accountZone(session: AppSession): ApiResult<ZoneId>
}

class GeneratedWeightTrendGateway(private val api: GeneratedMedTrackerApi = GeneratedMedTrackerApi()) : WeightTrendGateway {
    override suspend fun load(session: AppSession, query: WeightQuery): ApiResult<WeightTrend> {
        val household = session.household?.id?.takeIf { it in 1L..Int.MAX_VALUE.toLong() }?.toInt()
            ?: return ApiResult.Error(null, "Select a household")
        return request(session) { base, calls ->
            HouseholdApi(base, calls)
                .getMeasurementTrends(
                    household, query.personId, HouseholdApi.KindGetMeasurementTrends.body_weight,
                    query.from, query.until,
                    HouseholdApi.PeriodGetMeasurementTrends.entries.first { it.value == query.choices.period.wire },
                    HouseholdApi.DisplayGetMeasurementTrends.entries.first { it.value == query.choices.display.wire }
                ).data.project(query)
        }
    }

    override suspend fun accountZone(session: AppSession): ApiResult<ZoneId> = request(session) { base, calls ->
        ZoneId.of(AccountApi(base, calls).getAccountProfile().data.timeZone)
    }

    private suspend fun <T> request(session: AppSession, operation: (String, RequestAuthCallFactory) -> T): ApiResult<T> {
        val token = session.accessToken ?: return ApiResult.Error(null, "Sign in required", 401)
        val response = try {
            api.generated { operation(api.apiBaseUrl(session.serverUrl), RequestAuthCallFactory(api.callFactory, token)) }
        } catch (error: CancellationException) {
            throw error
        } catch (_: JsonDataException) {
            return ApiResult.Error(null, "Weight trend is unavailable")
        } catch (_: DateTimeException) {
            return ApiResult.Error(null, "Weight trend is unavailable")
        } catch (_: IllegalArgumentException) {
            return ApiResult.Error(null, "Weight trend is unavailable")
        } catch (_: IllegalStateException) {
            return ApiResult.Error(null, "Weight trend is unavailable")
        }
        return when (response) {
            is ApiResult.Success -> response
            is ApiResult.Error -> ApiResult.Error(null, "Weight trend is unavailable", response.statusCode)
            is ApiResult.NetworkError -> ApiResult.NetworkError(java.io.IOException("Weight connection failed"))
        }
    }
}

private fun MeasurementTrendData.project(query: WeightQuery): WeightTrend {
    require(kind == MeasurementTrendData.Kind.body_weight)
    require(period.value == query.choices.period.wire && display.value == query.choices.display.wire)
    require(points.zipWithNext().all { (a, b) -> a.endDate < b.endDate })
    val coverage = points.map {
        require(it.startDate <= it.endDate && it.recordedDays in 0..it.possibleDays && it.possibleDays in 0..7)
        WeightCoverage(it.startDate, it.endDate, it.recordedDays, it.possibleDays, it.inProgress)
    }
    if (query.choices.display == WeightDisplay.DIRECTION) {
        require(unit == null && readings == null && points.all { it.average == null })
        return WeightTrend.Direction(points.zip(coverage).map { (point, window) ->
            require(point.position == null || point.position in points.indices)
            val direction = when (point.direction) {
                null -> null
                "up" -> WeightDirection.UP
                "down" -> WeightDirection.DOWN
                "steady" -> WeightDirection.STEADY
                else -> error("Invalid trend direction")
            }
            require(direction == null || point.position != null)
            WeightDirectionPoint(window, point.position, direction)
        })
    }
    require(unit == MeasurementTrendData.Unit.kg && points.all { it.direction == null && it.position == null })
    val averages = points.zip(coverage).map { (point, window) ->
        WeightNumberPoint(window, point.average?.let(::positiveDecimal))
    }
    return if (query.choices.display == WeightDisplay.AVERAGE) {
        require(readings == null)
        WeightTrend.Averages(averages)
    } else {
        WeightTrend.Readings(averages, requireNotNull(readings).map { WeightRawPoint(it.localDate, positiveDecimal(it.value)) })
    }
}

private val wireDecimal = Regex("[0-9]{1,29}(\\.[0-9]{1,28})?")

private fun positiveDecimal(value: String): BigDecimal {
    require(value.matches(wireDecimal))
    return value.toBigDecimal().also { require(it.signum() > 0) }
}

interface WeightPreferences {
    fun read(owner: SessionOwner, person: String): WeightChoices
    fun write(owner: SessionOwner, person: String, choices: WeightChoices)
}

internal class DeviceWeightPreferences(private val prefs: SharedPreferences) : WeightPreferences {
    override fun read(owner: SessionOwner, person: String): WeightChoices {
        val values = prefs.getString(key(owner, person), null)?.split(',').orEmpty()
        return WeightChoices(
            WeightDisplay.entries.firstOrNull { it.wire == values.getOrNull(0) } ?: WeightDisplay.DIRECTION,
            WeightPeriod.entries.firstOrNull { it.wire == values.getOrNull(1) } ?: WeightPeriod.ROLLING
        )
    }

    override fun write(owner: SessionOwner, person: String, choices: WeightChoices) {
        prefs.edit { putString(key(owner, person), "${choices.display.wire},${choices.period.wire}") }
    }

    private fun key(owner: SessionOwner, person: String): String {
        val scope = "${owner.serverUrl.length}:${owner.serverUrl}:${owner.accountId}:${owner.householdId}:$person:weight"
        return java.security.MessageDigest.getInstance("SHA-256").digest(scope.toByteArray())
            .joinToString("") { "%02x".format(it) }
    }
}
