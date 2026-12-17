package io.damacus.medtracker.data

import android.content.Context
import io.damacus.medtracker.BuildConfig
import io.damacus.medtracker.data.model.HouseholdDto
import io.damacus.medtracker.data.model.SessionPayload
import io.damacus.medtracker.data.model.UserDto
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.Serializable
import kotlinx.serialization.Transient
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.util.UUID

@Serializable
data class SessionOwner(val serverUrl: String, val accountId: Long, val householdId: Long)

@Serializable
data class AppSession(
    val serverUrl: String,
    val sessionPayload: SessionPayload?,
    @Transient val revision: String = UUID.randomUUID().toString(),
    val offlineQueueSessionId: String? = null
) {
    val isLoggedIn: Boolean get() = sessionPayload?.accessToken?.isNotBlank() == true
    val accessToken: String? get() = sessionPayload?.accessToken
    val user: UserDto? get() = sessionPayload?.me
    val household: HouseholdDto? get() = sessionPayload?.household
    val owner: SessionOwner?
        get() {
            return SessionOwner(serverUrl, user?.id ?: return null, household?.id ?: return null)
        }
}

class SessionManager(
    private val credentialStore: CredentialStore
) {
    constructor(context: Context, credentialStore: CredentialStore = AndroidCredentialStore(context)) : this(credentialStore)

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }
    private val _sessionState = MutableStateFlow(loadSession())
    val sessionState: StateFlow<AppSession> = _sessionState.asStateFlow()
    private val sessionObservers = mutableSetOf<(AppSession) -> Unit>()

    @Synchronized
    internal fun observeSession(observer: (AppSession) -> Unit): AutoCloseable {
        sessionObservers.add(observer)
        observer(_sessionState.value)
        return AutoCloseable { synchronized(this) { sessionObservers.remove(observer) } }
    }

    private fun publishSession(session: AppSession) {
        val contextChanged = _sessionState.value.revision != session.revision
        _sessionState.value = session
        if (contextChanged) sessionObservers.toList().forEach { it(session) }
    }

    private fun loadSession(): AppSession = runCatching {
        credentialStore.read()?.let { json.decodeFromString<AppSession>(it) }
    }.getOrNull()
        ?: AppSession(serverUrl = BuildConfig.SERVER_URL, sessionPayload = null)

    @Synchronized
    fun saveSession(payload: SessionPayload, serverUrl: String = BuildConfig.SERVER_URL) {
        val cleanUrl = if (!serverUrl.endsWith("/")) "$serverUrl/" else serverUrl
        val session = AppSession(
            serverUrl = cleanUrl, sessionPayload = payload,
            offlineQueueSessionId = UUID.randomUUID().toString()
        )
        credentialStore.write(json.encodeToString(session))
        publishSession(session)
    }

    @Synchronized
    fun selectHousehold(expectedRevision: String, household: HouseholdDto): Boolean {
        val current = _sessionState.value
        if (current.revision != expectedRevision) return false
        val payload = current.sessionPayload ?: return false
        val session = current.copy(
            sessionPayload = payload.copy(household = household, me = null),
            revision = UUID.randomUUID().toString()
        )
        credentialStore.write(json.encodeToString(session))
        publishSession(session)
        return true
    }

    @Synchronized
    fun updatePayload(expectedRevision: String, payload: SessionPayload): Boolean {
        val current = _sessionState.value
        if (current.revision != expectedRevision) return false
        val updated = current.copy(sessionPayload = payload)
        credentialStore.write(json.encodeToString(updated))
        publishSession(updated)
        return true
    }

    @Synchronized
    fun clearSession() {
        credentialStore.clear()
        publishSession(AppSession(
            serverUrl = BuildConfig.SERVER_URL,
            sessionPayload = null
        ))
    }
}
