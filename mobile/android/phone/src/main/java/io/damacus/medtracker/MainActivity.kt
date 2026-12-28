package io.damacus.medtracker

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CalendarMonth
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Medication
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.People
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.fragment.app.FragmentActivity
import io.damacus.medtracker.data.api.OwnerReferrals
import io.damacus.medtracker.data.model.HouseholdAdminSettingsDto
import io.damacus.medtracker.data.model.MedicationDto
import io.damacus.medtracker.data.model.MedicationLookupResultDto
import io.damacus.medtracker.data.network.LiveNetworkMonitor
import io.damacus.medtracker.data.network.NetworkMonitor
import io.damacus.medtracker.data.offline.OfflineQueueRepository
import io.damacus.medtracker.notifications.ReminderScheduler
import io.damacus.medtracker.notifications.ReminderTimes
import io.damacus.medtracker.ui.MainViewModel
import io.damacus.medtracker.ui.referrals.HealthRoute
import io.damacus.medtracker.ui.admin.AdministrationScreen
import io.damacus.medtracker.ui.admin.AdministrationViewModel
import io.damacus.medtracker.ui.common.OfflineSyncBanner
import io.damacus.medtracker.ui.dashboard.widgetSummary
import io.damacus.medtracker.ui.dashboard.DashboardScreen
import io.damacus.medtracker.ui.dashboard.DashboardViewModel
import io.damacus.medtracker.ui.dashboard.SidebarNavigation
import io.damacus.medtracker.ui.dose.StockRemovalDialog
import io.damacus.medtracker.ui.healthevents.HealthEventFormDialog
import io.damacus.medtracker.ui.healthevents.HealthEventsScreen
import io.damacus.medtracker.ui.healthevents.HealthEventsViewModel
import io.damacus.medtracker.ui.household.HouseholdMembersScreen
import io.damacus.medtracker.ui.household.HouseholdViewModel
import io.damacus.medtracker.ui.household.InvitationDialog
import io.damacus.medtracker.ui.location.LocationListScreen
import io.damacus.medtracker.ui.lookup.MedicationLookupScreen
import io.damacus.medtracker.ui.lookup.MedicationLookupViewModel
import io.damacus.medtracker.ui.medication.MedicationDetailScreen
import io.damacus.medtracker.ui.medication.MedicationFormScreen
import io.damacus.medtracker.ui.medication.MedicationListScreen
import io.damacus.medtracker.ui.medication.MedicationViewModel
import io.damacus.medtracker.ui.profile.ProfileScreen
import io.damacus.medtracker.ui.profile.ProfileViewModel
import io.damacus.medtracker.data.api.WithingsHistoryClient
import io.damacus.medtracker.ui.profile.WithingsHistoryScreen
import io.damacus.medtracker.ui.reports.ReportsScreen
import io.damacus.medtracker.ui.reports.ReportsViewModel
import io.damacus.medtracker.ui.schedule.ScheduleFormScreen
import io.damacus.medtracker.ui.schedule.ScheduleListScreen
import io.damacus.medtracker.ui.schedule.ScheduleEditDialog
import io.damacus.medtracker.ui.schedule.scheduleEditorTitle
import io.damacus.medtracker.ui.schedule.ScheduleViewModel
import io.damacus.medtracker.ui.theme.MedTrackerPrimary
import io.damacus.medtracker.ui.theme.MedTrackerTheme
import io.damacus.medtracker.ui.measurements.MeasurementsRoute
import io.damacus.medtracker.data.offline.AndroidWeightTracking
import io.damacus.medtracker.ui.weight.DeviceWeightPreferences
import io.damacus.medtracker.ui.weight.GeneratedWeightTrendGateway
import io.damacus.medtracker.ui.weight.WeightRoute
import io.damacus.medtracker.ui.weight.WeightViewModel
import kotlinx.coroutines.launch
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import io.damacus.medtracker.auth.AppLockScreen
import io.damacus.medtracker.auth.BiometricAppLock
import io.damacus.medtracker.auth.ProtectedSessionContent
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.ui.MainUiState
import io.damacus.medtracker.auth.LocalDevConnectionBuilder
import io.damacus.medtracker.auth.MobileAuthDiscovery
import io.damacus.medtracker.data.model.SessionPayload
import net.openid.appauth.AuthState
import net.openid.appauth.AuthorizationRequest
import net.openid.appauth.AuthorizationResponse
import net.openid.appauth.AuthorizationService
import net.openid.appauth.AuthorizationServiceConfiguration
import net.openid.appauth.CodeVerifierUtil
import net.openid.appauth.ResponseTypeValues

enum class AppDestination(val label: String) {
    Dashboard("Home"),
    Medications("Meds"),
    Schedules("Schedules"),
    Locations("Locations"),
    Household("Family"),
    MedicationFinder("Finder"),
    Health("Health"),
    HealthEvents("Reviews"),
    Weight("Weight"),
    Measurements("Measurements"),
    Reports("Reports"),
    Admin("Admin"),
    Profile("Profile")
}

class MainActivity : FragmentActivity() {

    private lateinit var authorizationService: AuthorizationService
    private var pendingInstance: String? = null
    private var pendingState: String? = null
    private var pendingRevision: String? = null
    private val sessionManager by lazy { (application as MedTrackerApplication).sessionManager }
    private lateinit var biometricLock: BiometricAppLock
    private var pendingToday by mutableStateOf<Intent?>(null)

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        acceptTodayIntent(intent)
    }

    private fun acceptTodayIntent(intent: Intent) {
        if (intent.action == io.damacus.medtracker.notifications.ReminderBroadcastReceiver.ACTION_REVIEW ||
            intent.action == TodayWidget.OPEN) pendingToday = intent
    }

    private var foreground by mutableStateOf(false)
    private val offlineQueueRepository by lazy { (application as MedTrackerApplication).offlineQueueRepository }
    private val reminderScheduler by lazy { (application as MedTrackerApplication).reminderScheduler }
    private val networkMonitor by lazy { LiveNetworkMonitor(applicationContext) }

    private val mainViewModel by viewModels<MainViewModel> {
        MainViewModel.Factory(sessionManager)
    }
    private val dashboardViewModel by viewModels<DashboardViewModel> {
        DashboardViewModel.Factory(sessionManager, offlineQueueRepository,
            io.damacus.medtracker.ui.dashboard.PendingTakeStore(noBackupFilesDir.resolve("pending-takes.json")))
    }
    private val medicationViewModel by viewModels<MedicationViewModel> {
        MedicationViewModel.Factory(sessionManager)
    }
    private val scheduleViewModel by viewModels<ScheduleViewModel> {
        ScheduleViewModel.Factory(sessionManager)
    }
    private val householdViewModel by viewModels<HouseholdViewModel> {
        HouseholdViewModel.Factory(sessionManager)
    }
    private val healthEventsViewModel by viewModels<HealthEventsViewModel> {
        HealthEventsViewModel.Factory(sessionManager)
    }
    private val medicationLookupViewModel by viewModels<MedicationLookupViewModel> {
        MedicationLookupViewModel.Factory(sessionManager)
    }
    private val administrationViewModel by viewModels<AdministrationViewModel> {
        AdministrationViewModel.Factory(sessionManager)
    }
    private val reportsViewModel by viewModels<ReportsViewModel> {
        ReportsViewModel.Factory(sessionManager)
    }
    private val profileViewModel by viewModels<ProfileViewModel> {
        ProfileViewModel.Factory(sessionManager)
    }
    private val weightViewModel by viewModels<WeightViewModel> {
        viewModelFactory {
            initializer {
                WeightViewModel(
                    sessionManager,
                    GeneratedWeightTrendGateway(),
                    DeviceWeightPreferences(getSharedPreferences("weight_display", MODE_PRIVATE)),
                    (application as MedTrackerApplication).weightTracking
                )
            }
        }
    }

    private val authorizationResult = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        val data = result.data ?: Intent()
        val response = AuthorizationResponse.fromIntent(data)
        val instance = pendingInstance
        val revision = pendingRevision
        if (response == null || instance == null || revision != sessionManager.sessionState.value.revision ||
            response.state != pendingState || response.request.redirectUri.toString() != BuildConfig.OIDC_REDIRECT_URI) {
            mainViewModel.reportAuthenticationError("Sign-in did not complete. Please try again.")
            return@registerForActivityResult
        }
        pendingInstance = null
        pendingState = null
        authorizationService.performTokenRequest(response.createTokenExchangeRequest()) { tokenResponse, error ->
            if (revision != sessionManager.sessionState.value.revision) return@performTokenRequest
            val accessToken = tokenResponse?.accessToken
            val refreshToken = tokenResponse?.refreshToken
            if (accessToken == null || refreshToken == null || error != null) {
                mainViewModel.reportAuthenticationError("Sign-in could not be completed. Please try again.")
            } else {
                val state = AuthState(response, tokenResponse, null)
                mainViewModel.completeMobileLogin(
                    SessionPayload(accessToken = accessToken, refreshToken = refreshToken,
                        accessTokenExpiresAt = tokenResponse.accessTokenExpirationTime?.let { java.time.Instant.ofEpochMilli(it).toString() },
                        oauthState = state.jsonSerializeString()), instance
                )
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        acceptTodayIntent(intent)
        biometricLock = BiometricAppLock(this) {
            sessionManager.sessionState.value.revision
        }
        pendingInstance = savedInstanceState?.getString("mobileAuthInstance")
        pendingState = savedInstanceState?.getString("mobileAuthState")
        pendingRevision = savedInstanceState?.getString("mobileAuthRevision")
        enableEdgeToEdge()
        authorizationService = AuthorizationService(
            this,
            LocalDevConnectionBuilder.appAuthConfiguration(BuildConfig.DEBUG)
        )

        setContent {
            MedTrackerTheme {
                Surface(modifier = Modifier.fillMaxSize()) {
                    val session by mainViewModel.sessionState.collectAsStateWithLifecycle()
                    val mainUiState by mainViewModel.uiState.collectAsStateWithLifecycle()
                    val protected = session.isLoggedIn || mainUiState.householdSelection != null
                    val shielded = protected && (biometricLock.appLock.locked ||
                        (biometricLock.appLock.enabled && !foreground))
                    SideEffect {
                        findViewById<android.view.View>(android.R.id.content).alpha = if (shielded) 0f else 1f
                    }
                    ProtectedSessionContent(
                        sessionKey = session.revision to session.owner,
                        shielded = shielded,
                        retainDrafts = biometricLock.appLock.enabled,
                        lockContent = {
                            if (foreground) AppLockScreen(
                                message = biometricLock.message,
                                isAuthenticating = biometricLock.isAuthenticating,
                                onUnlock = { biometricLock.authenticate() },
                                onSignOut = { mainViewModel.logout(session.revision) }
                            )
                        }
                    ) {
                        MedTrackerApp(
                            session = session,
                            mainUiState = mainUiState,
                            mainViewModel = mainViewModel,
                            dashboardViewModel = dashboardViewModel,
                            medicationViewModel = medicationViewModel,
                            scheduleViewModel = scheduleViewModel,
                            householdViewModel = householdViewModel,
                            healthEventsViewModel = healthEventsViewModel,
                            medicationLookupViewModel = medicationLookupViewModel,
                            administrationViewModel = administrationViewModel,
                            reportsViewModel = reportsViewModel,
                            profileViewModel = profileViewModel,
                            weightViewModel = weightViewModel,
                            measurementTracking = (application as MedTrackerApplication).weightTracking,
                            reminderScheduler = reminderScheduler,
                            todayIntent = pendingToday.takeIf { foreground && !shielded },
                            onTodayHandled = { pendingToday = null },
                            networkMonitor = networkMonitor,
                            offlineQueueRepository = offlineQueueRepository,
                            biometricLock = biometricLock,
                            onOidcSignIn = ::startOidcSignIn
                        )
                    }
                }
            }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putString("mobileAuthInstance", pendingInstance)
        outState.putString("mobileAuthState", pendingState)
        outState.putString("mobileAuthRevision", pendingRevision)
        super.onSaveInstanceState(outState)
    }

    override fun onStop() {
        biometricLock.onStop()
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        foreground = true
    }

    override fun onPause() {
        if (biometricLock.appLock.enabled && sessionManager.sessionState.value.isLoggedIn) {
            TodayWidget.render(this, null)
            findViewById<android.view.View>(android.R.id.content).alpha = 0f
        }
        foreground = false
        super.onPause()
    }

    override fun onDestroy() {
        authorizationService.dispose()
        super.onDestroy()
    }

    private fun startOidcSignIn(instanceUrl: String) {
        val revision = sessionManager.sessionState.value.revision
        lifecycleScope.launch {
            val discovered = try {
                MobileAuthDiscovery(allowLocalHttp = BuildConfig.DEBUG).fetch(instanceUrl, BuildConfig.OIDC_REDIRECT_URI)
            } catch (error: kotlinx.coroutines.CancellationException) {
                throw error
            } catch (_: Exception) {
                mainViewModel.reportAuthenticationError("Unable to use this instance. Check its URL and mobile login configuration.")
                return@launch
            }
            if (revision != sessionManager.sessionState.value.revision) return@launch
            val configuration = AuthorizationServiceConfiguration(
                Uri.parse(discovered.authorizationEndpoint), Uri.parse(discovered.tokenEndpoint)
            )
        val verifier = CodeVerifierUtil.generateRandomCodeVerifier()
        val request = AuthorizationRequest.Builder(
            configuration,
            discovered.clientId,
            ResponseTypeValues.CODE,
            Uri.parse(BuildConfig.OIDC_REDIRECT_URI)
        )
            .setScope("medtracker offline_access")
            .setResponseMode(AuthorizationRequest.ResponseMode.QUERY)
            .setCodeVerifier(
                verifier,
                CodeVerifierUtil.deriveCodeVerifierChallenge(verifier),
                "S256"
            )
            .build()

            pendingInstance = discovered.serverUrl
            pendingRevision = revision
            pendingState = request.state
            authorizationResult.launch(authorizationService.getAuthorizationRequestIntent(request))
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MedTrackerApp(
    session: AppSession,
    mainUiState: MainUiState,
    mainViewModel: MainViewModel,
    dashboardViewModel: DashboardViewModel,
    medicationViewModel: MedicationViewModel,
    scheduleViewModel: ScheduleViewModel,
    householdViewModel: HouseholdViewModel,
    healthEventsViewModel: HealthEventsViewModel,
    medicationLookupViewModel: MedicationLookupViewModel,
    administrationViewModel: AdministrationViewModel,
    reportsViewModel: ReportsViewModel,
    profileViewModel: ProfileViewModel,
    weightViewModel: WeightViewModel,
    measurementTracking: AndroidWeightTracking,
    reminderScheduler: ReminderScheduler,
    todayIntent: Intent?,
    onTodayHandled: () -> Unit,
    networkMonitor: NetworkMonitor,
    offlineQueueRepository: OfflineQueueRepository,
    biometricLock: BiometricAppLock,
    onOidcSignIn: (String) -> Unit
) {
    val collectedDashboardUiState by dashboardViewModel.uiState.collectAsStateWithLifecycle()
    val collectedMedUiState by medicationViewModel.uiState.collectAsStateWithLifecycle()
    val collectedSchedUiState by scheduleViewModel.uiState.collectAsStateWithLifecycle()
    val collectedHhUiState by householdViewModel.uiState.collectAsStateWithLifecycle()
    val collectedHealthUiState by healthEventsViewModel.uiState.collectAsStateWithLifecycle()
    val collectedLookupUiState by medicationLookupViewModel.uiState.collectAsStateWithLifecycle()
    val collectedAdminUiState by administrationViewModel.uiState.collectAsStateWithLifecycle()
    val collectedReportsUiState by reportsViewModel.uiState.collectAsStateWithLifecycle()
    val profileUiState by profileViewModel.uiState.collectAsStateWithLifecycle()

    val isOnline by networkMonitor.isOnline.collectAsStateWithLifecycle(initialValue = true)
    val pendingMutations by offlineQueueRepository.pendingMutations.collectAsStateWithLifecycle()

    val dashboardUiState = collectedDashboardUiState.forSession(session)
    val medUiState = collectedMedUiState.forSession(session)
    val schedUiState = collectedSchedUiState.forSession(session)
    val hhUiState = collectedHhUiState.forSession(session)
    val healthUiState = collectedHealthUiState.forSession(session)
    val lookupUiState = collectedLookupUiState.forSession(session)
    val adminUiState = collectedAdminUiState.forSession(session)
    val reportsUiState = collectedReportsUiState.forSession(session)
    val sessionRevision = session.revision

    val context = LocalContext.current

    LaunchedEffect(isOnline, sessionRevision, session.owner) {
        if (isOnline && session.isLoggedIn && session.household != null) {
            dashboardViewModel.flushOfflineQueue(sessionRevision)
        }
    }

    val locked = io.damacus.medtracker.auth.LocalAppPrivacyShielded.current
    LaunchedEffect(sessionRevision, dashboardUiState, locked) {
        val summary = dashboardUiState.widgetSummary(
            java.time.Instant.now(), java.time.ZoneId.systemDefault(), !locked && session.owner != null
        )
        TodayWidget.render(context, summary)
    }

    val reminderPreferences = profileUiState.forSession(session).confirmedPreferences
    LaunchedEffect(
        sessionRevision,
        session.isLoggedIn,
        session.owner,
        dashboardUiState.upcomingDoseOccurrences,
        dashboardUiState.failedOccurrenceScheduleIds,
        dashboardUiState.dashboardData,
        reminderPreferences
    ) {
        if (!session.isLoggedIn || session.household == null) {
            reminderScheduler.cancelAll()
        } else if (session.owner != null) {
            val prefs = reminderPreferences
            val customTimes = prefs?.let {
                ReminderTimes.fromStrings(it.morningTime, it.afternoonTime, it.eveningTime, it.nightTime)
            } ?: ReminderTimes.DEFAULT
            reminderScheduler.syncOccurrences(
                occurrences = dashboardUiState.upcomingDoseOccurrences,
                schedules = dashboardUiState.dashboardData.schedules,
                medications = dashboardUiState.dashboardData.medications,
                people = dashboardUiState.dashboardData.people,
                remindersEnabled = prefs == null || (prefs.enabled && prefs.doseDueEnabled),
                customTimes = customTimes,
                owner = session.owner,
                failedScheduleIds = dashboardUiState.failedOccurrenceScheduleIds,
                privateText = prefs?.privateTextEnabled ?: true,
                preferencesConfirmed = prefs != null,
                scheduleReminderOverrides = prefs?.scheduleReminderOverrides.orEmpty()
            )
        }
    }
    var currentDestination by remember(sessionRevision) { mutableStateOf(AppDestination.Dashboard) }

    var healthRefresh by remember(sessionRevision) { mutableStateOf(0) }
    var showAddMedicationForm by remember(sessionRevision) { mutableStateOf(false) }
    var pendingLookupPrefill by remember(sessionRevision) { mutableStateOf<MedicationLookupResultDto?>(null) }
    var selectedMedication by remember(sessionRevision) { mutableStateOf<MedicationDto?>(null) }
    var showStockRemovalDialog by remember(sessionRevision) { mutableStateOf(false) }
    var showAddScheduleForm by remember(sessionRevision) { mutableStateOf(false) }
    var showInviteDialog by remember(sessionRevision) { mutableStateOf(false) }
    var showHealthEventDialog by remember(sessionRevision) { mutableStateOf(false) }

    val drawerState = rememberDrawerState(initialValue = DrawerValue.Closed)
    val scope = rememberCoroutineScope()

    LaunchedEffect(todayIntent, sessionRevision) {
        val launch = todayIntent ?: return@LaunchedEffect
        onTodayHandled()
        val owner = session.owner ?: return@LaunchedEffect
        val target = if (launch.action == io.damacus.medtracker.notifications.ReminderBroadcastReceiver.ACTION_REVIEW) {
            val token = launch.data?.schemeSpecificPart ?: return@LaunchedEffect
            reminderScheduler.takeAction(owner, token, snooze = false) ?: return@LaunchedEffect
        } else null
        currentDestination = AppDestination.Dashboard
        dashboardViewModel.openToday(sessionRevision, target)
        drawerState.close()
    }

    val hasActiveOverlay = drawerState.isOpen ||
        showStockRemovalDialog ||
        showAddMedicationForm ||
        selectedMedication != null ||
        showAddScheduleForm ||
        showInviteDialog ||
        showHealthEventDialog
    BackHandler(enabled = hasActiveOverlay) {
        when {
            drawerState.isOpen -> scope.launch { drawerState.close() }
            showStockRemovalDialog -> showStockRemovalDialog = false
            showAddMedicationForm -> {
                showAddMedicationForm = false
                pendingLookupPrefill = null
            }
            selectedMedication != null -> selectedMedication = null
            showAddScheduleForm -> showAddScheduleForm = false
            showInviteDialog -> showInviteDialog = false
            showHealthEventDialog -> showHealthEventDialog = false
        }
    }

    val bottomNavDestinations = listOf(
        AppDestination.Dashboard,
        AppDestination.Medications,
        AppDestination.Schedules,
        AppDestination.Household,
        AppDestination.Profile
    )

    Crossfade(
        targetState = session.isLoggedIn && session.household != null && mainUiState.householdSelection == null,
        label = "AuthCrossfade"
    ) { loggedIn ->
        if (loggedIn && session.isLoggedIn && session.household != null && mainUiState.householdSelection == null) {
            ModalNavigationDrawer(
                drawerState = drawerState,
                drawerContent = {
                    ModalDrawerSheet(
                        modifier = Modifier.width(280.dp),
                        drawerContainerColor = MaterialTheme.colorScheme.surface
                    ) {
                        SidebarNavigation(
                            session = session,
                            activeSection = currentDestination.label,
                            onNavigateToProfile = {
                                scope.launch { drawerState.close() }
                                currentDestination = AppDestination.Profile
                            },
                            onNavigateToSection = { section ->
                                scope.launch { drawerState.close() }
                                currentDestination = when (section) {
                                    "Inventory" -> AppDestination.Medications
                                    "Locations" -> AppDestination.Locations
                                    "People" -> AppDestination.Household
                                    "Medication Finder" -> AppDestination.MedicationFinder
                                    "Health" -> AppDestination.Health
                                    "Medicine reviews" -> AppDestination.HealthEvents
                                    "Weight" -> AppDestination.Weight
                                    "Measurements" -> AppDestination.Measurements
                                    "Reports" -> AppDestination.Reports
                                    "Administration" -> AppDestination.Admin
                                    else -> AppDestination.Dashboard
                                }
                            },
                            onLogoutClick = {
                                scope.launch { drawerState.close() }
                                mainViewModel.logout(sessionRevision)
                            },
                            modifier = Modifier.fillMaxHeight()
                        )
                    }
                }
            ) {
                Scaffold(
                    topBar = {
                        TopAppBar(
                            title = {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Surface(
                                        shape = RoundedCornerShape(8.dp),
                                        color = MedTrackerPrimary,
                                        modifier = Modifier.size(28.dp)
                                    ) {
                                        Box(contentAlignment = Alignment.Center) {
                                            Text(
                                                text = BuildConfig.WORDMARK.take(1).uppercase(),
                                                color = Color.White,
                                                fontWeight = FontWeight.Bold,
                                                fontSize = 14.sp
                                            )
                                        }
                                    }
                                    Spacer(modifier = Modifier.width(8.dp))
                                    Text(
                                        text = BuildConfig.WORDMARK,
                                        style = MaterialTheme.typography.titleMedium,
                                        fontWeight = FontWeight.Bold
                                    )
                                }
                            },
                            navigationIcon = {
                                IconButton(onClick = { scope.launch { drawerState.open() } }) {
                                    Icon(imageVector = Icons.Default.Menu, contentDescription = "Menu")
                                }
                            },
                            actions = {
                                IconButton(onClick = { mainViewModel.showHouseholds() }) {
                                    Icon(imageVector = Icons.Default.Home, contentDescription = "Switch household")
                                }
                                IconButton(onClick = {
                                    when (currentDestination) {
                                        AppDestination.Dashboard -> {
                                            profileViewModel.loadNotificationPreferences(session)
                                            dashboardViewModel.refresh(sessionRevision)
                                        }
                                        AppDestination.Medications -> medicationViewModel.loadMedications(session)
                                        AppDestination.Schedules -> scheduleViewModel.loadSchedules(session)
                                        AppDestination.Locations, AppDestination.Household -> {
                                            householdViewModel.loadData(session)
                                            dashboardViewModel.refresh(sessionRevision)
                                        }
                                        AppDestination.Health -> {
                                            healthRefresh++
                                            if (dashboardUiState.dashboardData.people.isEmpty()) {
                                                dashboardViewModel.refresh(sessionRevision)
                                            }
                                            mainViewModel.loadCurrentUser(session)
                                        }
                                        AppDestination.HealthEvents -> healthEventsViewModel.loadHealthEvents(session)
                                        AppDestination.Weight -> weightViewModel.retry()
                                        AppDestination.Measurements -> measurementTracking.refresh()
                                        AppDestination.Admin -> administrationViewModel.loadAdminSettings(session)
                                        AppDestination.Profile -> {
                                            mainViewModel.loadCurrentUser(session)
                                            profileViewModel.loadNotificationPreferences()
                                            dashboardViewModel.refresh(sessionRevision)
                                        }
                                        AppDestination.MedicationFinder, AppDestination.Reports -> dashboardViewModel.refresh(sessionRevision)
                                    }
                                }) {
                                    Icon(imageVector = Icons.Default.Refresh, contentDescription = "Refresh")
                                }
                                IconButton(onClick = { currentDestination = AppDestination.Profile }) {
                                    Icon(imageVector = Icons.Default.Person, contentDescription = "Profile")
                                }
                            },
                            colors = TopAppBarDefaults.topAppBarColors(
                                containerColor = MaterialTheme.colorScheme.background,
                                titleContentColor = MaterialTheme.colorScheme.onBackground
                            )
                        )
                    },
                    bottomBar = {
                        NavigationBar {
                            bottomNavDestinations.forEach { destination ->
                                NavigationBarItem(
                                    selected = (currentDestination == destination),
                                    onClick = { currentDestination = destination },
                                    icon = {
                                        Icon(
                                            imageVector = when (destination) {
                                                AppDestination.Dashboard -> Icons.Default.Home
                                                AppDestination.Medications -> Icons.Default.Medication
                                                AppDestination.Schedules -> Icons.Default.CalendarMonth
                                                AppDestination.Household -> Icons.Default.People
                                                AppDestination.Profile -> Icons.Default.Person
                                                else -> Icons.Default.Home
                                            },
                                            contentDescription = destination.label
                                        )
                                    },
                                    label = { Text(destination.label) }
                                )
                            }
                        }
                    }
                ) { padding ->
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(padding)
                    ) {
                        OfflineSyncBanner(isOnline = isOnline, pendingMutationCount = pendingMutations.count {
                            session.owner != null && it.owner == session.owner
                        })

                        if (currentDestination == AppDestination.Health) {
                            HealthRoute(
                                session = session,
                                dashboard = dashboardUiState.dashboardData,
                                select = { dashboardViewModel.selectPerson(it, sessionRevision) },
                                onMeasurements = { currentDestination = AppDestination.Measurements },
                                onWeight = { currentDestination = AppDestination.Weight },
                                onExit = { currentDestination = AppDestination.Dashboard },
                                referrals = { OwnerReferrals(mainViewModel.sessionState, sessionRevision, it) },
                                loadingPeople = dashboardUiState.isLoading || dashboardUiState.isRefreshing,
                                refresh = healthRefresh,
                                drawerOpen = drawerState.isOpen
                            )
                        } else if (currentDestination == AppDestination.Measurements) {
                            MeasurementsRoute(
                                revision = sessionRevision,
                                owner = session.owner,
                                people = dashboardUiState.dashboardData.people,
                                initialPerson = dashboardUiState.dashboardData.selectedPersonId,
                                online = isOnline,
                                tracking = measurementTracking,
                                onWeightTrends = { currentDestination = AppDestination.Weight }
                            )
                        } else if (currentDestination == AppDestination.Weight) {
                            WeightRoute(
                                revision = sessionRevision,
                                owner = session.owner,
                                people = dashboardUiState.dashboardData.people,
                                initialPerson = dashboardUiState.dashboardData.selectedPersonId,
                                online = isOnline,
                                model = weightViewModel
                            )
                        } else Crossfade(
                            targetState = currentDestination,
                            label = "MainFlowCrossfade"
                        ) { destination ->
                            when (destination) {
                                AppDestination.Health, AppDestination.Weight, AppDestination.Measurements -> Unit
                                AppDestination.Dashboard -> {
                                    DashboardScreen(
                                        session = session,
                                        uiState = dashboardUiState,
                                        onRefresh = { dashboardViewModel.refresh(sessionRevision) },
                                        onSelectPerson = { personId -> dashboardViewModel.selectPerson(personId, sessionRevision) },
                                        onReminderHandled = dashboardViewModel::consumeReminder,
                                        onReviewAsNeeded = { dashboardViewModel.reviewAsNeeded(it, sessionRevision) },
                                        onConfirmAsNeeded = { dashboardViewModel.confirmAsNeeded(sessionRevision, it) },
                                        onRecordDose = { dose -> dashboardViewModel.recordDose(dose.schedule, sessionRevision, dose) },
                                        onAddPersonClick = {
                                            currentDestination = AppDestination.Household
                                            showInviteDialog = true
                                        },
                                        onAddMedicationClick = {
                                            pendingLookupPrefill = null
                                            currentDestination = AppDestination.Medications
                                            showAddMedicationForm = true
                                        },
                                        onManageInventoryClick = {
                                            pendingLookupPrefill = null
                                            currentDestination = AppDestination.Medications
                                            showAddMedicationForm = false
                                            selectedMedication = null
                                        },
                                        onRecordNotTaken = { dose, reason, notes ->
                                            dashboardViewModel.recordDoseNotTaken(dose.schedule, reason, notes, sessionRevision, dose)
                                        },
                                        onReopenDose = { dose ->
                                            dashboardViewModel.reopenDose(dose.schedule, sessionRevision, dose)
                                        },
                                        onRequestAiSuggestions = {
                                            dashboardViewModel.requestAiSuggestions(sessionRevision)
                                        },
                                        onDismissMessage = { dashboardViewModel.clearMessages(sessionRevision) }
                                    )
                                }
                                AppDestination.Medications -> {
                                    if (showAddMedicationForm) {
                                        MedicationFormScreen(
                                            locations = hhUiState.locations,
                                            initialName = pendingLookupPrefill?.name.orEmpty(),
                                            initialCategory = pendingLookupPrefill?.category.orEmpty(),
                                            onBackClick = {
                                                showAddMedicationForm = false
                                                pendingLookupPrefill = null
                                            },
                                            onSubmit = { payload, locId ->
                                                medicationViewModel.createMedication(payload, locId) {
                                                    showAddMedicationForm = false
                                                    pendingLookupPrefill = null
                                                }
                                            }
                                        )
                                    } else if (selectedMedication != null) {
                                        val currentMed = medUiState.medications.find { it.id == selectedMedication?.id } ?: selectedMedication!!
                                        if (showStockRemovalDialog) {
                                            StockRemovalDialog(
                                                medicationName = currentMed.name,
                                                onDismiss = { showStockRemovalDialog = false },
                                                onConfirmRemoval = { qty, reason ->
                                                    val medId = currentMed.id
                                                    if (medId != null) {
                                                        medicationViewModel.recordStockRemoval(medId, qty, reason) {
                                                            showStockRemovalDialog = false
                                                        }
                                                    }
                                                },
                                                onConfirmRemovalWithKey = { qty, reason, submissionId ->
                                                    val medId = currentMed.id
                                                    if (medId != null) {
                                                        medicationViewModel.recordStockRemoval(medId, qty, reason, submissionId) {
                                                            showStockRemovalDialog = false
                                                        }
                                                    }
                                                }
                                            )
                                        }
                                        MedicationDetailScreen(
                                            medication = currentMed,
                                            onBackClick = { selectedMedication = null },
                                            onAdjustStockClick = { showStockRemovalDialog = true },
                                            onAdjustInventory = { newQty, reason ->
                                                currentMed.id?.let { medicationViewModel.adjustInventory(it, newQty, reason) }
                                            },
                                            onMarkOrdered = {
                                                currentMed.id?.let { medicationViewModel.markMedicationOrdered(it) }
                                            },
                                            onMarkReceived = {
                                                currentMed.id?.let { medicationViewModel.markMedicationReceived(it) }
                                            }
                                        )
                                    } else {
                                        MedicationListScreen(
                                            uiState = medUiState,
                                            onSearchChange = { medicationViewModel.updateSearchQuery(it) },
                                            onMedicationClick = { selectedMedication = it },
                                            onAddClick = {
                                                pendingLookupPrefill = null
                                                showAddMedicationForm = true
                                            }
                                        )
                                    }
                                }
                                AppDestination.Schedules -> {
                                    if (showAddScheduleForm) {
                                        ScheduleFormScreen(
                                            people = dashboardUiState.dashboardData.people,
                                            medications = dashboardUiState.dashboardData.medications,
                                            onBackClick = { showAddScheduleForm = false },
                                            onSubmit = { payload ->
                                                scheduleViewModel.createSchedule(payload) {
                                                    dashboardViewModel.refresh(sessionRevision)
                                                    showAddScheduleForm = false
                                                }
                                            }
                                        )
                                    } else {
                                        if (!locked) schedUiState.editor?.let { editor ->
                                            val title = scheduleEditorTitle(
                                                editor.target, dashboardUiState.dashboardData.people,
                                                dashboardUiState.dashboardData.medications
                                            )
                                            if (title == null) {
                                                androidx.compose.material3.AlertDialog(
                                                    onDismissRequest = scheduleViewModel::closeEditor,
                                                    title = { androidx.compose.material3.Text("Check schedule details") },
                                                    text = { androidx.compose.material3.Text("Reload to verify the person and medicine before editing.") },
                                                    confirmButton = {
                                                        androidx.compose.material3.TextButton(onClick = {
                                                            scheduleViewModel.closeEditor()
                                                            dashboardViewModel.refresh(sessionRevision)
                                                            scheduleViewModel.loadSchedules()
                                                        }) { androidx.compose.material3.Text("Reload") }
                                                    },
                                                    dismissButton = {
                                                        androidx.compose.material3.TextButton(onClick = scheduleViewModel::closeEditor) {
                                                            androidx.compose.material3.Text("Cancel")
                                                        }
                                                    }
                                                )
                                            } else ScheduleEditDialog(
                                                editor, title,
                                                onClose = scheduleViewModel::closeEditor,
                                                onReload = { scheduleViewModel.openEditor(editor.target, editor.personal, sessionRevision) },
                                                onSave = { draft, times ->
                                                    scheduleViewModel.saveEditor(editor, draft, times) {
                                                        dashboardViewModel.refresh(sessionRevision)
                                                    }
                                                }
                                            )
                                        }
                                        ScheduleListScreen(
                                            onEdit = { target, personal ->
                                                scheduleViewModel.openEditor(target, personal, sessionRevision)
                                            },
                                            uiState = schedUiState,
                                            people = dashboardUiState.dashboardData.people,
                                            medications = dashboardUiState.dashboardData.medications,
                                            onTogglePause = { scheduleViewModel.togglePauseSchedule(it) },
                                            onAddClick = { showAddScheduleForm = true }
                                        )
                                    }
                                }
                                AppDestination.Locations -> {
                                    LocationListScreen(
                                        locations = hhUiState.locations,
                                        isLoading = hhUiState.isLoading,
                                        onAddClick = {},
                                        onCreateLocation = { name, description ->
                                            householdViewModel.createLocation(name, description)
                                        },
                                        errorMessage = hhUiState.errorMessage
                                    )
                                }
                                AppDestination.Household -> {
                                    if (showInviteDialog) {
                                        InvitationDialog(
                                            onDismiss = { showInviteDialog = false },
                                            onConfirmSend = { email, role ->
                                                householdViewModel.createInvitation(email, role) {
                                                    showInviteDialog = false
                                                }
                                            }
                                        )
                                    }
                                    HouseholdMembersScreen(
                                        people = dashboardUiState.dashboardData.people,
                                        invitations = hhUiState.invitations,
                                        isLoading = hhUiState.isLoading,
                                        onInviteClick = { showInviteDialog = true },
                                        onCreatePerson = { payload ->
                                            householdViewModel.createPerson(payload) {
                                                dashboardViewModel.refresh(sessionRevision)
                                            }
                                        },
                                        errorMessage = hhUiState.errorMessage,
                                        successMessage = hhUiState.successMessage
                                    )
                                }
                                AppDestination.MedicationFinder -> {
                                    MedicationLookupScreen(
                                        results = lookupUiState.results,
                                        isLoading = lookupUiState.isLoading,
                                        onSearch = { query -> medicationLookupViewModel.search(query) },
                                        onAddToMedications = { lookupResult ->
                                            pendingLookupPrefill = lookupResult
                                            currentDestination = AppDestination.Medications
                                            showAddMedicationForm = true
                                        },
                                        errorMessage = lookupUiState.errorMessage
                                    )
                                }
                                AppDestination.HealthEvents -> {
                                    if (showHealthEventDialog) {
                                        HealthEventFormDialog(
                                            people = dashboardUiState.dashboardData.people,
                                            onDismiss = { showHealthEventDialog = false },
                                            onSubmit = { personId, title, notes ->
                                                healthEventsViewModel.createHealthEvent(personId, title, notes) {
                                                    showHealthEventDialog = false
                                                }
                                            },
                                            onSubmitDetailed = { personId, title, notes, eventKind, startedOn ->
                                                healthEventsViewModel.createHealthEvent(
                                                    personId = personId,
                                                    title = title,
                                                    notes = notes,
                                                    eventKind = eventKind,
                                                    startedOn = startedOn
                                                ) {
                                                    showHealthEventDialog = false
                                                }
                                            }
                                        )
                                    }
                                    HealthEventsScreen(
                                        events = healthUiState.events,
                                        header = {
                                            val person = dashboardUiState.dashboardData.people.firstOrNull {
                                                it.id == dashboardUiState.dashboardData.selectedPersonId && it.portableId != null
                                            }
                                            if (person != null) {
                                                TextButton(onClick = { currentDestination = AppDestination.Measurements }) {
                                                    Text("Measurements for ${person.name}")
                                                }
                                                TextButton(onClick = { currentDestination = AppDestination.Weight }) {
                                                    Text("Weight trends for ${person.name}")
                                                }
                                            }
                                        },
                                        onAddEventClick = { showHealthEventDialog = true },
                                        isLoading = healthUiState.isLoading,
                                        errorMessage = healthUiState.errorMessage
                                    )
                                }
                                AppDestination.Reports -> {
                                    ReportsScreen(
                                        uiState = reportsUiState,
                                        onExportZipClick = { reportsViewModel.exportBackupZip() },
                                        onSaveExportToUri = { uri ->
                                            reportsViewModel.savePendingExport(uri.toString()) { bytes ->
                                                context.contentResolver.openOutputStream(uri)?.use { stream ->
                                                    stream.write(bytes)
                                                } ?: throw java.io.IOException("Unable to open selected document.")
                                            }
                                        },
                                        onCancelPendingExport = { reportsViewModel.cancelPendingExport() }
                                    )
                                }
                                AppDestination.Admin -> {
                                    AdministrationScreen(
                                        uiState = adminUiState,
                                        onToggleAiSuggestions = { enabled ->
                                            administrationViewModel.setAiSuggestionsEnabled(enabled)
                                        }
                                    )
                                }
                                AppDestination.Profile -> {
                                    var showHistory by remember(sessionRevision, session.serverUrl, session.user?.id) {
                                        mutableStateOf(false)
                                    }
                                    if (showHistory) {
                                        BackHandler(enabled = !drawerState.isOpen) { showHistory = false }
                                        WithingsHistoryScreen(session = session, onBack = { showHistory = false })
                                    } else {
                                        val available by produceState(false, sessionRevision, session.serverUrl, session.user?.id) {
                                            value = WithingsHistoryClient().available(session.serverUrl, session.accessToken)
                                        }
                                        ProfileScreen(
                                            session = session,
                                            activePerson = dashboardUiState.dashboardData.selectedPerson,
                                            notificationPreferences = profileUiState.notificationPreferences,
                                            isLoadingPreferences = profileUiState.isLoading,
                                            isSavingPreferences = profileUiState.isSaving,
                                            preferencesError = profileUiState.errorMessage,
                                            preferencesStatusMessage = profileUiState.statusMessage,
                                            biometricLockEnabled = biometricLock.appLock.enabled,
                                            biometricLockBusy = biometricLock.isAuthenticating,
                                            biometricLockMessage = biometricLock.message,
                                            onBiometricLockChange = biometricLock::setEnabled,
                                            onUpdateNotificationPreferences = { updated ->
                                                profileViewModel.updateNotificationPreferences(updated)
                                            },
                                            onRetryLoadPreferences = {
                                                profileViewModel.loadNotificationPreferences()
                                            },
                                            onOpenWithingsHistory = if (available) ({ showHistory = true }) else null,
                                            onLogoutClick = { mainViewModel.logout(sessionRevision) }
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            AuthRoute(
                isLoading = mainUiState.isLoading,
                errorMessage = mainUiState.errorMessage,
                householdSelection = mainUiState.householdSelection,
                viewModel = mainViewModel,
                onOidcSignIn = onOidcSignIn
            )
        }
    }
}
