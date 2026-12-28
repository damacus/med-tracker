package io.damacus.medtracker.ui.dashboard

import io.damacus.medtracker.BuildConfig
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ExitToApp
import androidx.compose.material.icons.automirrored.filled.InsertDriveFile
import androidx.compose.material.icons.automirrored.filled.ShowChart
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.CheckCircleOutline
import androidx.compose.material3.FilterChip
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.material.icons.filled.HealthAndSafety
import androidx.compose.material.icons.filled.Inventory
import androidx.compose.material.icons.filled.Inventory2
import androidx.compose.material.icons.filled.LocationOn
import androidx.compose.material.icons.filled.Medication
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.UnfoldMore
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.damacus.medtracker.data.AppSession
import io.damacus.medtracker.data.model.AiSuggestionDto
import io.damacus.medtracker.data.model.AsNeededMedicine
import io.damacus.medtracker.data.model.MedicationDto
import io.damacus.medtracker.data.model.PersonDto
import io.damacus.medtracker.ui.dose.DoseOutcomeDialog
import io.damacus.medtracker.ui.theme.MedTrackerPrimary
import io.damacus.medtracker.ui.theme.StatEmeraldGreen
import java.time.LocalDate
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.util.Locale
import io.damacus.medtracker.auth.LocalAppPrivacyShielded

@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun DashboardScreen(
    session: AppSession,
    uiState: DashboardUiState,
    modifier: Modifier = Modifier,
    onRefresh: () -> Unit,
    onSelectPerson: (Long?) -> Unit,
    onRecordDose: (TodayDose) -> Unit,
    onReminderHandled: () -> Unit = {},
    onReviewAsNeeded: (AsNeededMedicine?) -> Unit = {},
    onConfirmAsNeeded: (Long?) -> Unit = {},
    onAddPersonClick: () -> Unit = {},
    onAddMedicationClick: () -> Unit = {},
    onManageInventoryClick: () -> Unit = onAddMedicationClick,
    onRecordNotTaken: (TodayDose, String, String) -> Unit = { _, _, _ -> },
    onReopenDose: (TodayDose) -> Unit = {},
    onRequestAiSuggestions: () -> Unit = {},
    onDismissMessage: () -> Unit = {}
) {
    val snackbarHostState = remember { SnackbarHostState() }
    var now by remember(session.revision) { mutableStateOf(java.time.Instant.now()) }
    LaunchedEffect(
        session.revision, uiState.dashboardData.selectedPersonId, uiState.timelineLoadedAt,
        uiState.isRefreshing, uiState.takingScheduleId
    ) {
        while (true) {
            now = java.time.Instant.now()
            if (uiState.needsTimelineRefresh(now, java.time.ZoneId.systemDefault())) onRefresh()
            kotlinx.coroutines.delay(60_000L - now.toEpochMilli() % 60_000L)
        }
    }
    var outcomeDialogItem by remember(
        session.revision, uiState.dashboardData, uiState.upcomingDoseOccurrences, uiState.isRefreshing
    ) { mutableStateOf<TodayDose?>(null) }

    LaunchedEffect(uiState.reminderReview) {
        uiState.reminderReview?.let {
            outcomeDialogItem = it
            onReminderHandled()
        }
    }

    LaunchedEffect(uiState.errorMessage) {
        uiState.errorMessage?.let {
            snackbarHostState.showSnackbar(it)
            onDismissMessage()
        }
    }

    LaunchedEffect(uiState.actionSuccessMessage) {
        uiState.actionSuccessMessage?.let {
            snackbarHostState.showSnackbar(it)
            onDismissMessage()
        }
    }

    outcomeDialogItem?.let { item ->
        DoseOutcomeDialog(
            doseDetails = listOfNotNull(item.person?.name, item.amountLabel(), item.timeLabel).joinToString(" · "),
            correcting = item.status == DoseStatus.NOT_TAKEN,
            medicationName = item.medication?.displayName ?: item.medication?.name ?: "Medication",
            onDismiss = { outcomeDialogItem = null },
            onConfirmTaken = {
                outcomeDialogItem = null
                onRecordDose(item)
            },
            onConfirmNotTaken = { reason, notes ->
                outcomeDialogItem = null
                onRecordNotTaken(item, reason, notes)
            },
            onConfirmReopen = {
                outcomeDialogItem = null
                onReopenDose(item)
            }
        )
    }

    PullToRefreshBox(
        isRefreshing = uiState.isRefreshing,
        onRefresh = {
            if (!uiState.isLoading && !uiState.isRefreshing && !uiState.asNeededSubmitting && uiState.takingScheduleId == null) onRefresh()
        },
        modifier = modifier.fillMaxSize()
    ) {
        if (uiState.isLoading) {
            Box(
                modifier = Modifier.fillMaxSize(),
                contentAlignment = Alignment.Center
            ) {
                CircularProgressIndicator(color = MedTrackerPrimary)
            }
        } else {
            val dashboard = uiState.dashboardData
            val scheduleItems = uiState.timeline(now)
            var dueOnly by rememberSaveable(session.revision, dashboard.selectedPersonId) { mutableStateOf(false) }
            val visibleItems = if (dueOnly) scheduleItems.filter { it.isDueNow } else scheduleItems
            val user = session.user
            val activePerson = dashboard.selectedPerson
            val greetingName = activePerson?.name?.split(" ")?.firstOrNull()
                ?: user?.name?.split(" ")?.firstOrNull()
                ?: "User"

            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 88.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                // 1. Greeting & Active Person Card
                item {
                    GreetingAndPersonHeader(
                        greetingName = greetingName,
                        people = dashboard.people,
                        selectedPerson = activePerson,
                        userName = user?.name ?: "User",
                        onSelectPerson = onSelectPerson,
                        onAddPersonClick = onAddPersonClick
                    )
                }

                // 2. Overview Metric Stat Cards Row
                item {
                    ScheduleSummary(scheduleItems, dueOnly) { dueOnly = it }
                }

                // 3. Today's Schedule Section (Full Width)
                item {
                    TodaysScheduleSection(
                        scheduleItems = visibleItems,
                        dueOnly = dueOnly && scheduleItems.isNotEmpty(),
                        refreshing = uiState.isRefreshing || uiState.asNeededSubmitting,
                        incomplete = uiState.failedOccurrenceScheduleIds?.isNotEmpty() != false,
                        takingScheduleId = uiState.takingScheduleId,
                        onOpenOutcomeDialog = { outcomeDialogItem = it },
                        pauseController = uiState.pauseController
                    )
                }

                if (uiState.asNeededUnavailable || uiState.visibleAsNeeded.isNotEmpty()) {
                    item { AsNeededSection(uiState, onReviewAsNeeded, onConfirmAsNeeded) }
                }

                uiState.pauseController?.let { controller ->
                    item {
                        val pauseState by controller.state.collectAsState()
                        MedicationPauseControls(
                            state = pauseState,
                            personId = dashboard.selectedPersonId,
                            controller = controller,
                            displayedScheduleIds = visibleItems.mapNotNull { it.schedule.portableId }.toSet()
                        )
                    }
                }

                // 4. Inventory & Stock Alerts Section (Full Width)
                item {
                    StockInventorySection(
                        lowStockMeds = dashboard.lowStockMedications,
                        onManageInventoryClick = onManageInventoryClick
                    )
                }

                // 5. Smart Insights Section (Full Width, opt-in)
                item {
                    SmartInsightsSection(
                        suggestions = dashboard.aiSuggestions,
                        isLoading = uiState.isLoadingAiSuggestions,
                        requested = uiState.aiSuggestionsRequested,
                        onRequestInsights = onRequestAiSuggestions
                    )
                }

                // 7. Version Footer
                item {
                    val versionLabel = dashboard.capabilities?.let { "API ${it.apiVersion}" } ?: "App v1.0.0"
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 8.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = versionLabel,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.6f)
                        )
                    }
                }
            }
        }

        // Primary Action FAB - Add Medication
        ExtendedFloatingActionButton(
            onClick = onAddMedicationClick,
            icon = { Icon(imageVector = Icons.Default.Add, contentDescription = null) },
            text = { Text("Add Medication", fontWeight = FontWeight.Bold) },
            containerColor = MedTrackerPrimary,
            contentColor = Color.White,
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(16.dp)
        )

        SnackbarHost(
            hostState = snackbarHostState,
            modifier = Modifier.align(Alignment.BottomCenter)
        )
    }
}

@Composable
internal fun SidebarNavigation(
    session: AppSession,
    activeSection: String,
    modifier: Modifier = Modifier,
    onNavigateToProfile: () -> Unit,
    onNavigateToSection: (String) -> Unit = {},
    onLogoutClick: () -> Unit
) {
    val user = session.user
    val userName = user?.name ?: "User"
    val userRole = user?.role?.replaceFirstChar { it.uppercase() } ?: "Owner"
    val userInitials = userName
        .split(" ")
        .mapNotNull { it.firstOrNull()?.toString() }
        .take(2)
        .joinToString("")
        .ifBlank { "U" }

    Surface(
        modifier = modifier.fillMaxHeight(),
        color = MaterialTheme.colorScheme.surface,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.6f))
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.SpaceBetween
        ) {
            Column {
                // MedTracker Brand Logo
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 12.dp)
                ) {
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = MedTrackerPrimary,
                        modifier = Modifier.size(36.dp)
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Text(
                                text = BuildConfig.WORDMARK.take(1).uppercase(),
                                color = Color.White,
                                fontWeight = FontWeight.Black,
                                fontSize = 18.sp
                            )
                        }
                    }
                    Spacer(modifier = Modifier.width(12.dp))
                    Text(
                        text = BuildConfig.WORDMARK,
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onSurface
                    )
                }

                Spacer(modifier = Modifier.height(16.dp))

                // Navigation Items
                val navItems = listOf(
                    NavigationItem("Dashboard", Icons.Default.Schedule, isSelected = activeSection == "Home" || activeSection == "Dashboard"),
                    NavigationItem("Inventory", Icons.Default.Inventory2, isSelected = activeSection == "Meds" || activeSection == "Inventory"),
                    NavigationItem("Locations", Icons.Default.LocationOn, isSelected = activeSection == "Locations"),
                    NavigationItem("People", Icons.Default.Person, isSelected = activeSection == "Family" || activeSection == "People"),
                    NavigationItem("Medication Finder", Icons.Default.Search, isSelected = activeSection == "Finder" || activeSection == "Medication Finder"),
                    NavigationItem("Health", Icons.Default.HealthAndSafety, isSelected = activeSection == "Health"),
                    NavigationItem("Medicine reviews", Icons.AutoMirrored.Filled.InsertDriveFile, isSelected = activeSection == "Reviews" || activeSection == "Medicine reviews"),
                    NavigationItem("Measurements", Icons.AutoMirrored.Filled.ShowChart, isSelected = activeSection == "Measurements"),
                    NavigationItem("Weight", Icons.AutoMirrored.Filled.ShowChart, isSelected = activeSection == "Weight"),
                    NavigationItem("Reports", Icons.Default.Warning, isSelected = activeSection == "Reports"),
                    NavigationItem("Administration", Icons.Default.AdminPanelSettings, isSelected = activeSection == "Admin" || activeSection == "Administration")
                )

                navItems.forEach { item ->
                    val isSelected = item.isSelected
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = if (isSelected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 2.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .clickable { onNavigateToSection(item.label) }
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Icon(
                                imageVector = item.icon,
                                contentDescription = item.label,
                                tint = if (isSelected) MedTrackerPrimary else MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(20.dp)
                            )
                            Spacer(modifier = Modifier.width(12.dp))
                            Text(
                                text = item.label,
                                style = MaterialTheme.typography.bodyMedium,
                                fontWeight = if (isSelected) FontWeight.Bold else FontWeight.Medium,
                                color = if (isSelected) MedTrackerPrimary else MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                    }
                }
            }

            // Bottom User Profile & Sign Out
            Column(modifier = Modifier.fillMaxWidth()) {
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = MaterialTheme.colorScheme.surfaceVariant,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .clickable { onNavigateToProfile() }
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.primaryContainer,
                            modifier = Modifier.size(36.dp)
                        ) {
                            Box(contentAlignment = Alignment.Center) {
                                Text(
                                    text = userInitials,
                                    style = MaterialTheme.typography.labelMedium,
                                    fontWeight = FontWeight.Bold,
                                    color = MedTrackerPrimary
                                )
                            }
                        }
                        Spacer(modifier = Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = userName,
                                style = MaterialTheme.typography.bodyMedium,
                                fontWeight = FontWeight.Bold,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(
                                text = userRole,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                    }
                }

                Spacer(modifier = Modifier.height(12.dp))

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .clickable { onLogoutClick() }
                        .padding(horizontal = 8.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Filled.ExitToApp,
                        contentDescription = "Sign Out",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(18.dp)
                    )
                    Spacer(modifier = Modifier.width(10.dp))
                    Text(
                        text = "Sign Out",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        fontWeight = FontWeight.Medium
                    )
                }
            }
        }
    }
}

private data class NavigationItem(
    val label: String,
    val icon: ImageVector,
    val isSelected: Boolean
)

@Composable
private fun GreetingAndPersonHeader(
    greetingName: String,
    people: List<PersonDto>,
    selectedPerson: PersonDto?,
    userName: String,
    onSelectPerson: (Long?) -> Unit,
    onAddPersonClick: () -> Unit
) {
    val today = LocalDate.now()
    val dateText = today.format(DateTimeFormatter.ofPattern("EEEE, MMM dd", Locale.ENGLISH)).uppercase()
    val hour = LocalTime.now().hour
    val greetingPrefix = when {
        hour < 12 -> "Good morning"
        hour < 17 -> "Good afternoon"
        else -> "Good evening"
    }

    var dropdownExpanded by remember { mutableStateOf(false) }
    val activeDisplayName = selectedPerson?.name ?: userName
    val initials = activeDisplayName
        .split(" ")
        .mapNotNull { it.firstOrNull()?.toString() }
        .take(2)
        .joinToString("")
        .ifBlank { "U" }

    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Column {
            Text(
                text = dateText,
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.8f),
                letterSpacing = 1.2.sp
            )
            Spacer(modifier = Modifier.height(2.dp))
            Text(
                text = "$greetingPrefix, $greetingName",
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.onSurface
            )
        }

        // Person Switcher Card
        ElevatedCard(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(16.dp),
            colors = CardDefaults.elevatedCardColors(
                containerColor = MaterialTheme.colorScheme.surface
            )
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.primaryContainer,
                        modifier = Modifier.size(40.dp)
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Text(
                                text = initials,
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.Bold,
                                color = MedTrackerPrimary
                            )
                        }
                    }
                    Spacer(modifier = Modifier.width(12.dp))
                    Column {
                        Text(
                            text = activeDisplayName,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                            color = MaterialTheme.colorScheme.onSurface
                        )
                        Text(
                            text = if (selectedPerson == null) "Viewing All Family" else "Active Profile",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                }

                Box {
                    AssistChip(
                        onClick = { dropdownExpanded = true },
                        label = { Text("Switch") },
                        trailingIcon = {
                            Icon(
                                imageVector = Icons.Default.UnfoldMore,
                                contentDescription = "Switch person",
                                modifier = Modifier.size(16.dp)
                            )
                        },
                        colors = AssistChipDefaults.assistChipColors(
                            containerColor = MaterialTheme.colorScheme.surfaceVariant
                        )
                    )

                    if (!LocalAppPrivacyShielded.current) DropdownMenu(
                        expanded = dropdownExpanded,
                        onDismissRequest = { dropdownExpanded = false }
                    ) {
                        DropdownMenuItem(
                            text = { Text("All Family Members") },
                            onClick = {
                                dropdownExpanded = false
                                onSelectPerson(null)
                            }
                        )
                        people.forEach { person ->
                            DropdownMenuItem(
                                text = { Text(person.name) },
                                onClick = {
                                    dropdownExpanded = false
                                    onSelectPerson(person.id)
                                }
                            )
                        }
                        DropdownMenuItem(
                            text = {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Icon(imageVector = Icons.Default.PersonAdd, contentDescription = null, modifier = Modifier.size(18.dp))
                                    Spacer(modifier = Modifier.width(8.dp))
                                    Text("Add Family Member")
                                }
                            },
                            onClick = {
                                dropdownExpanded = false
                                onAddPersonClick()
                            }
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ScheduleSummary(
    items: List<TodayDose>,
    dueOnly: Boolean,
    onFilter: (Boolean) -> Unit
) {
    if (items.isEmpty()) return
    val due = items.count { it.isDueNow }
    val taken = items.count { it.status == DoseStatus.TAKEN }
    val skipped = items.count { it.status == DoseStatus.NOT_TAKEN }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text("Today's schedule", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Text("$taken taken", style = MaterialTheme.typography.bodyMedium)
            Text("$skipped not taken", style = MaterialTheme.typography.bodyMedium)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = !dueOnly,
                onClick = { onFilter(false) },
                label = { Text("All (${items.size})") }
            )
            FilterChip(
                selected = dueOnly,
                onClick = { onFilter(true) },
                label = { Text("Due now ($due)") }
            )
        }
    }
}

private fun TodayDose.amountLabel(): String {
    val amount = schedule.doseAmount ?: medication?.doseAmount ?: return "Dose unspecified"
    val unit = schedule.doseUnit ?: medication?.doseUnit ?: return "Dose unit unspecified"
    return "${amount.toBigDecimal().stripTrailingZeros().toPlainString()} $unit"
}

@Composable
private fun TodaysScheduleSection(
    scheduleItems: List<TodayDose>,
    incomplete: Boolean,
    takingScheduleId: Long?,
    dueOnly: Boolean,
    refreshing: Boolean,
    onOpenOutcomeDialog: (TodayDose) -> Unit,
    pauseController: MedicationPauseController? = null
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        if (incomplete) {
            Text("Some doses could not be loaded. Pull down to retry.", color = MaterialTheme.colorScheme.error)
        }
        if (scheduleItems.isEmpty() && !incomplete) {
            OutlinedCard(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(16.dp),
                colors = CardDefaults.outlinedCardColors(containerColor = MaterialTheme.colorScheme.surface)
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(24.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Icon(
                        imageVector = Icons.Default.CheckCircleOutline,
                        contentDescription = null,
                        tint = StatEmeraldGreen,
                        modifier = Modifier.size(36.dp)
                    )
                    Spacer(modifier = Modifier.height(8.dp))
                    Text(
                        text = if (dueOnly) "Nothing due now" else "No scheduled doses today",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onSurface
                    )
                    Text(
                        text = if (dueOnly) "Choose All to see the full schedule." else "Pull down to refresh.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                val shown = mutableSetOf<Long?>()
                scheduleItems.forEach { item ->
                    ScheduleDoseCard(
                        item = item,
                        isTaking = takingScheduleId != null && takingScheduleId == item.schedule.id,
                        enabled = item.canUpdate && !refreshing && takingScheduleId == null,
                        onOutcomeClick = { onOpenOutcomeDialog(item) }
                    )
                    if (shown.add(item.schedule.id)) {
                        pauseController?.let { SchedulePauseActions(it, item.schedule.portableId) }
                    }
                }
            }
        }
    }
}

@Composable
private fun ScheduleDoseCard(
    item: TodayDose,
    isTaking: Boolean,
    enabled: Boolean,
    onOutcomeClick: () -> Unit
) {
    val schedule = item.schedule
    val med = item.medication
    val statusLabel = listOfNotNull(item.timeLabel, item.status.label).joinToString(" · ")

    ElevatedCard(
        modifier = Modifier
            .fillMaxWidth()
            .then(if (enabled) Modifier.clickable(onClick = onOutcomeClick) else Modifier),
        shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.elevatedCardColors(containerColor = MaterialTheme.colorScheme.surface)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                modifier = Modifier.weight(1f),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = MaterialTheme.colorScheme.primaryContainer,
                    modifier = Modifier.size(44.dp)
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(
                            imageVector = Icons.Default.Medication,
                            contentDescription = null,
                            tint = MedTrackerPrimary,
                            modifier = Modifier.size(24.dp)
                        )
                    }
                }

                Spacer(modifier = Modifier.width(14.dp))

                Column {
                    Text(
                        text = med?.displayName ?: med?.name ?: "Medication",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onSurface
                    )
                    Text(
                        text = listOfNotNull(item.amountLabel(), schedule.frequency).joinToString(" · "),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                    item.person?.name?.let { personName ->
                        Text(
                            text = "For $personName",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurface,
                            fontWeight = FontWeight.SemiBold
                        )
                    }
                    Text(
                        text = statusLabel,
                        style = MaterialTheme.typography.labelLarge,
                        color = if (item.status == DoseStatus.OVERDUE) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
                        fontWeight = FontWeight.Bold
                    )
                }
            }

            Spacer(modifier = Modifier.width(10.dp))

            if (item.canUpdate) {
                if (item.isDueNow) {
                    Button(
                        onClick = onOutcomeClick,
                        enabled = enabled,
                        shape = RoundedCornerShape(12.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = MedTrackerPrimary)
                    ) {
                        if (isTaking) {
                            CircularProgressIndicator(
                                modifier = Modifier.size(16.dp),
                                strokeWidth = 2.dp,
                                color = Color.White
                            )
                        } else {
                            Icon(
                                imageVector = Icons.Default.Check,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp)
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(text = "Take", fontWeight = FontWeight.Bold)
                        }
                    }
                } else {
                    OutlinedButton(
                        onClick = onOutcomeClick,
                        enabled = enabled,
                        shape = RoundedCornerShape(12.dp)
                    ) {
                        Text(text = "Update")
                    }
                }
            }
        }
    }
}

@Composable
private fun StockInventorySection(
	lowStockMeds: List<MedicationDto>,
	onManageInventoryClick: () -> Unit
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Text(
            text = "Inventory & Stock",
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold,
            color = MaterialTheme.colorScheme.onSurface
        )
        Spacer(modifier = Modifier.height(10.dp))

        OutlinedCard(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(16.dp),
            colors = CardDefaults.outlinedCardColors(containerColor = MaterialTheme.colorScheme.surface)
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            imageVector = Icons.Default.Inventory,
                            contentDescription = null,
                            tint = MedTrackerPrimary,
                            modifier = Modifier.size(22.dp)
                        )
                        Spacer(modifier = Modifier.width(10.dp))
                        Column {
                            Text(
                                text = if (lowStockMeds.isEmpty()) "Stock Level Good" else "${lowStockMeds.size} Low Stock Alert(s)",
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.Bold,
                                color = MaterialTheme.colorScheme.onSurface
                            )
                            Text(
                                text = if (lowStockMeds.isEmpty()) "All tracked medications have adequate supply." else lowStockMeds.joinToString(", ") { it.name },
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                    }
                }

                Spacer(modifier = Modifier.height(12.dp))

                OutlinedButton(
                    onClick = onManageInventoryClick,
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(12.dp)
                ) {
                    Text("Manage Inventory & Refills", fontWeight = FontWeight.SemiBold)
                }
            }
        }
    }
}

@Composable
private fun SmartInsightsSection(
    suggestions: List<AiSuggestionDto> = emptyList(),
    isLoading: Boolean = false,
    requested: Boolean = false,
    onRequestInsights: () -> Unit = {}
) {
    val topSuggestion = suggestions.firstOrNull()

    Column(modifier = Modifier.fillMaxWidth()) {
        Text(
            text = "Smart Insights",
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold,
            color = MaterialTheme.colorScheme.onSurface
        )
        Spacer(modifier = Modifier.height(10.dp))

        OutlinedCard(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(16.dp),
            colors = CardDefaults.outlinedCardColors(containerColor = MaterialTheme.colorScheme.surface)
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        color = MaterialTheme.colorScheme.primaryContainer,
                        modifier = Modifier.size(36.dp)
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Filled.ShowChart,
                                contentDescription = null,
                                tint = MedTrackerPrimary,
                                modifier = Modifier.size(20.dp)
                            )
                        }
                    }
                    Spacer(modifier = Modifier.width(10.dp))
                    Text(
                        text = when {
                            isLoading -> "Loading Smart Insights..."
                            topSuggestion != null -> topSuggestion.title
                            requested -> "No Smart Insights Available"
                            else -> "On-Demand Smart Insights"
                        },
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onSurface
                    )
                }

                when {
                    isLoading -> {
                        Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator(
                                modifier = Modifier.size(24.dp),
                                strokeWidth = 2.dp,
                                color = MedTrackerPrimary
                            )
                        }
                    }
                    topSuggestion != null -> {
                        Text(
                            text = topSuggestion.text,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                        OutlinedButton(
                            onClick = onRequestInsights,
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(12.dp)
                        ) {
                            Text("Refresh Smart Insights", fontWeight = FontWeight.SemiBold)
                        }
                    }
                    requested -> {
                        Text(
                            text = "No suggestions available right now.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                        OutlinedButton(
                            onClick = onRequestInsights,
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(12.dp)
                        ) {
                            Text("Try Again", fontWeight = FontWeight.SemiBold)
                        }
                    }
                    else -> {
                        Text(
                            text = "Request optional AI-powered medication suggestions when you need them.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                        OutlinedButton(
                            onClick = onRequestInsights,
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(12.dp)
                        ) {
                            Text("Get Smart Insights", fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
    }
}
