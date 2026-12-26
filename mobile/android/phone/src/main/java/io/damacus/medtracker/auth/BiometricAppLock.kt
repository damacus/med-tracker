package io.damacus.medtracker.auth

import android.content.Context
import android.os.Build
import android.view.WindowManager
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.fragment.app.Fragment
import androidx.fragment.app.FragmentActivity

internal class BiometricAppLock(
    private val activity: FragmentActivity,
    private val sessionRevision: () -> String
) {
    private val preferences = activity.getSharedPreferences("app_lock", Context.MODE_PRIVATE)
    val appLock = AppLock(preferences.getBoolean("enabled", false)) { enabled ->
        preferences.edit { putBoolean("enabled", enabled) }
        protectOverview(enabled)
    }

    var message by mutableStateOf<String?>(null)
        private set
    val isAuthenticating: Boolean get() = appLock.isAuthenticating

    private class Request(val attempt: AppLock.Attempt, val revision: String, val host: Fragment) {
        lateinit var prompt: BiometricPrompt
    }

    private val fragments = activity.supportFragmentManager
    private var request: Request? = null

    init {
        protectOverview(appLock.enabled)
        fragments.fragments.filter { it.tag == PROMPT_HOST }.forEach(::removeHost)
    }

    fun setEnabled(enabled: Boolean) {
        if (appLock.locked || isAuthenticating) return
        if (enabled) {
            authenticate(enable = true)
        } else {
            message = null
            appLock.disable()
        }
    }

    fun authenticate(enable: Boolean = false) {
        if (fragments.isStateSaved || isAuthenticating) return
        if (if (enable) appLock.enabled else !appLock.locked) return
        val allowsDeviceCredential = !enable && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R
        val authenticators = if (allowsDeviceCredential) BIOMETRIC_STRONG or DEVICE_CREDENTIAL else BIOMETRIC_STRONG
        if (BiometricManager.from(activity).canAuthenticate(authenticators) != BiometricManager.BIOMETRIC_SUCCESS) {
            message = if (enable) "Set up a fingerprint or other supported biometric in Settings first."
            else if (allowsDeviceCredential) "Device authentication is unavailable. Check your security settings and try again."
            else "Restore your fingerprint or other supported biometric in device settings to unlock MedTracker."
            return
        }

        val promptInfo = BiometricPrompt.PromptInfo.Builder()
            .setTitle(if (enable) "Turn on biometric lock" else "Unlock MedTracker")
            .setAllowedAuthenticators(authenticators)
        if (!allowsDeviceCredential) promptInfo.setNegativeButtonText("Cancel")

        message = null
        val host = Fragment()
        fragments.beginTransaction().add(host, PROMPT_HOST).commitNow()
        val request = Request(appLock.begin(enable), sessionRevision(), host)
        request.prompt = BiometricPrompt(
            host,
            ContextCompat.getMainExecutor(activity),
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    finish(request, succeeded = true)
                }

                override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                    val cancelled = errorCode == BiometricPrompt.ERROR_CANCELED ||
                        errorCode == BiometricPrompt.ERROR_USER_CANCELED ||
                        errorCode == BiometricPrompt.ERROR_NEGATIVE_BUTTON
                    finish(request, succeeded = false, error = errString.toString().takeUnless { cancelled })
                }
            }
        )
        this.request = request
        request.prompt.authenticate(promptInfo.build())
    }

    fun onStop() {
        appLock.relock()
        message = null
        val interrupted = request ?: return
        request = null
        interrupted.prompt.cancelAuthentication()
        removeHost(interrupted.host)
    }

    private fun finish(completed: Request, succeeded: Boolean, error: String? = null) {
        if (request !== completed) return
        request = null
        removeHost(completed.host)
        val sameSession = completed.revision == sessionRevision()
        appLock.complete(completed.attempt, succeeded = succeeded && sameSession)
        if (sameSession) message = error
    }

    private fun removeHost(host: Fragment) {
        fragments.beginTransaction().remove(host).commitAllowingStateLoss()
    }

    private fun protectOverview(enabled: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            activity.setRecentsScreenshotEnabled(!enabled)
        }
        if (enabled) {
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
            activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }

    private companion object {
        const val PROMPT_HOST = "biometric_app_lock_prompt"
    }
}
