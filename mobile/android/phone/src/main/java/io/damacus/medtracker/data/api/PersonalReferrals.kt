package io.damacus.medtracker.data.api

import com.squareup.moshi.JsonDataException
import io.damacus.medtracker.data.AppSession
import io.medtracker.client.apis.ReferralsApi
import io.medtracker.client.apis.ReferralsApi.SectionListPersonalReferrals
import io.medtracker.client.models.PersonalReferral
import io.medtracker.client.models.PersonalReferralCollection
import io.medtracker.client.models.PersonalReferralEvidenceUpdate
import io.medtracker.client.models.PersonalReferralInput
import java.util.UUID
import kotlinx.coroutines.flow.StateFlow

internal interface PersonalReferrals {
    suspend fun list(section: SectionListPersonalReferrals, after: UUID?): ApiResult<PersonalReferralCollection>
    suspend fun read(id: UUID): ApiResult<PersonalReferral>
    suspend fun create(input: PersonalReferralInput): ApiResult<PersonalReferral>
    suspend fun update(id: UUID, input: PersonalReferralEvidenceUpdate): ApiResult<PersonalReferral>
}

internal class OwnerReferrals(
    private val sessions: StateFlow<AppSession>,
    private val revision: String,
    private val personId: Long,
    private val client: GeneratedMedTrackerApi = GeneratedMedTrackerApi()
) : PersonalReferrals {
    override suspend fun list(section: SectionListPersonalReferrals, after: UUID?) =
        request { listPersonalReferrals(section, after) }

    override suspend fun read(id: UUID) = request { getPersonalReferral(id).data }

    override suspend fun create(input: PersonalReferralInput) = request { createPersonalReferral(input).data }

    override suspend fun update(id: UUID, input: PersonalReferralEvidenceUpdate) =
        request { addPersonalReferralEvidence(id, input).data }

    private fun current() = sessions.value.takeIf {
        it.revision == revision && it.isLoggedIn && it.owner != null && it.user?.personId == personId
    }

    private suspend fun <T> request(call: ReferralsApi.() -> T): ApiResult<T> {
        val unavailable = ApiResult.Error(null, "Referrals unavailable.", 403)
        val result = try {
            client.generated {
                val session = current() ?: return@generated null
                val calls = RequestAuthCallFactory(client.callFactory, session.accessToken)
                ReferralsApi(client.apiBaseUrl(session.serverUrl), calls).call()
            }
        } catch (_: JsonDataException) {
            return ApiResult.Error(null, "Invalid response.")
        }
        if (current() == null) return unavailable
        return when (result) {
            is ApiResult.Success -> ApiResult.Success(result.data ?: return unavailable)
            is ApiResult.NetworkError -> result
            is ApiResult.Error -> result
        }
    }
}
