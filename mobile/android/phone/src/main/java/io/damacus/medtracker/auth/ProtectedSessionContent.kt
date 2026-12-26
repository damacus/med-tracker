package io.damacus.medtracker.auth

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy

internal val LocalAppPrivacyShielded = staticCompositionLocalOf { false }
internal val LocalRetainAppLockDrafts = staticCompositionLocalOf { false }

@Composable
internal fun ProtectedSessionContent(
    sessionKey: Any,
    shielded: Boolean,
    retainDrafts: Boolean = false,
    lockContent: @Composable () -> Unit,
    content: @Composable () -> Unit
) {
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(shielded) {
        if (shielded) {
            focus.clearFocus(force = true)
            keyboard?.hide()
        }
    }

    Box(Modifier.fillMaxSize()) {
        val privacy = if (shielded) {
            Modifier.graphicsLayer { alpha = 0f }.clearAndSetSemantics { hideFromAccessibility() }
        } else {
            Modifier
        }
        Box(Modifier.fillMaxSize().then(privacy)) {
            CompositionLocalProvider(
                LocalAppPrivacyShielded provides shielded,
                LocalRetainAppLockDrafts provides retainDrafts
            ) {
                key(sessionKey) { content() }
            }
        }

        if (shielded) {
            Dialog(
                onDismissRequest = {},
                properties = DialogProperties(
                    dismissOnBackPress = false,
                    dismissOnClickOutside = false,
                    securePolicy = SecureFlagPolicy.SecureOn,
                    usePlatformDefaultWidth = false,
                    decorFitsSystemWindows = false
                )
            ) {
                Surface(Modifier.fillMaxSize()) { lockContent() }
            }
        }
    }
}
