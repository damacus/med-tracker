package io.damacus.medtracker

import android.app.Application
import io.damacus.medtracker.auth.MobileSessionAuthentication
import io.damacus.medtracker.companion.CompanionPublisher
import io.damacus.medtracker.companion.PhoneDataLayer
import io.damacus.medtracker.data.SessionManager
import io.damacus.medtracker.data.network.LiveNetworkMonitor
import io.damacus.medtracker.data.offline.AndroidWeightTracking
import io.damacus.medtracker.data.offline.FileOfflineQueueStore
import io.damacus.medtracker.data.offline.OfflineQueueRepository
import io.damacus.medtracker.notifications.NotificationChannels
import io.damacus.medtracker.notifications.ReminderScheduler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

class MedTrackerApplication : Application() {
    val sessionManager by lazy { SessionManager(this) }
    val offlineQueueRepository by lazy { OfflineQueueRepository.createPersistent(this) }
    val reminderScheduler by lazy { ReminderScheduler(this) }
    private val companionScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    val weightTracking by lazy {
        AndroidWeightTracking(
            sessionManager,
            OfflineQueueRepository(FileOfflineQueueStore(noBackupFilesDir.resolve("weight_changes.json"))),
            LiveNetworkMonitor(this),
            CoroutineScope(SupervisorJob() + Dispatchers.IO)
        )
    }

    override fun onCreate() {
        super.onCreate()
        NotificationChannels.registerAll(this)
        sessionManager.observeSession { TodayWidget.render(this, null) }
        MobileSessionAuthentication.install(this, sessionManager)
        weightTracking
        companionScope.launch {
            CompanionPublisher(PhoneDataLayer(this@MedTrackerApplication), BuildConfig.VERSION_NAME)
                .observe(sessionManager.sessionState.map { it.isLoggedIn })
        }
    }
}
