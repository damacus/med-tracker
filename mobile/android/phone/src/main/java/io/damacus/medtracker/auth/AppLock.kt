package io.damacus.medtracker.auth

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

internal class AppLock(
    enabled: Boolean,
    private val saveEnabled: (Boolean) -> Unit = {}
) {
    var enabled by mutableStateOf(enabled)
        private set
    var locked by mutableStateOf(enabled)
        private set

    class Attempt(val enable: Boolean)

    private var attempt by mutableStateOf<Attempt?>(null)
    val isAuthenticating: Boolean get() = attempt != null

    fun begin(enable: Boolean): Attempt = Attempt(enable).also { attempt = it }

    fun complete(attempt: Attempt, succeeded: Boolean) {
        if (this.attempt !== attempt) return
        this.attempt = null
        if (!succeeded) return
        if (attempt.enable) {
            enabled = true
            saveEnabled(true)
        }
        locked = false
    }

    fun relock() {
        attempt = null
        locked = enabled
    }

    fun disable() {
        if (locked) return
        enabled = false
        saveEnabled(false)
    }
}
