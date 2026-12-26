package io.damacus.medtracker.auth

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AppLockTest {
    @Test
    fun enablingRequiresSuccessfulAuthenticationAndLocksOnNextLaunch() {
        val appLock = AppLock(enabled = false)
        val cancelled = appLock.begin(enable = true)
        appLock.complete(cancelled, succeeded = false)
        assertFalse(appLock.enabled)

        val confirmed = appLock.begin(enable = true)
        appLock.complete(confirmed, succeeded = true)
        assertTrue(appLock.enabled)
        assertFalse(appLock.locked)
        assertTrue(AppLock(enabled = appLock.enabled).locked)
    }

    @Test
    fun backgroundingRelocksAndRejectsAnOutstandingUnlock() {
        val appLock = AppLock(enabled = true)
        val interrupted = appLock.begin(enable = false)
        assertTrue(appLock.isAuthenticating)
        appLock.relock()
        assertFalse(appLock.isAuthenticating)

        val confirmed = appLock.begin(enable = false)
        appLock.complete(interrupted, succeeded = true)
        assertTrue(appLock.locked)
        assertTrue(appLock.isAuthenticating)

        appLock.complete(confirmed, succeeded = true)
        assertFalse(appLock.locked)
        assertFalse(appLock.isAuthenticating)
        appLock.relock()
        assertTrue(appLock.locked)
    }
}
