package io.damacus.medtracker.ui.referrals

import io.medtracker.client.models.PersonalReferralEvidenceInput
import io.medtracker.client.models.PersonalReferralEvidenceUpdate.Kind
import io.medtracker.client.models.ReferralClosureReason
import io.medtracker.client.models.ReferralStatus
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeParseException

internal data class ReferralDraft(
    val title: String = "",
    val kind: Kind = Kind.current,
    val status: ReferralStatus? = null,
    val source: String = "",
    val date: String = "",
    val facts: String = "",
    val notes: String = "",
    val window: String = "",
    val reason: ReferralClosureReason? = null,
    val wording: String = ""
) {
    fun problem(current: ReferralStatus?): String? = when {
        current == null && title.isBlank() -> "Enter what the referral is for."
        status == null -> "Choose a status supported by the evidence."
        kind == Kind.current && current != null && status < current ->
            "Choose Correction to move the status back, or Historical for an earlier event."
        source.isBlank() -> "Enter a source, such as personal recollection."
        kind == Kind.historical && date.isBlank() -> "Enter a month or full date for historical evidence."
        date.isNotBlank() && !validDate(date) -> "Use YYYY-MM or YYYY-MM-DD with a valid month or date."
        listOf(title, source, window).any { it.tooLong(250) } ->
            "Use up to 250 characters each for the title, source and expected window."
        listOf(facts, notes, wording).any { it.tooLong(4000) } ->
            "Use up to 4,000 characters each for updates, notes and closure wording."
        else -> null
    }

    fun evidence() = PersonalReferralEvidenceInput(
        status = requireNotNull(status),
        source = source,
        eventDate = date.ifBlank { null },
        factualUpdate = facts.ifBlank { null },
        privateNotes = notes.ifBlank { null },
        expectedWindow = window.ifBlank { null },
        closureReason = reason.takeIf { status == ReferralStatus.closed },
        closureWording = wording.takeIf { status == ReferralStatus.closed && it.isNotBlank() }
    )
}

private fun String.tooLong(limit: Int) = codePointCount(0, length) > limit

private fun validDate(value: String): Boolean = try {
    !value.startsWith("0000") && when (value.length) {
        7 -> YearMonth.parse(value).toString() == value
        10 -> LocalDate.parse(value).toString() == value
        else -> false
    }
} catch (_: DateTimeParseException) {
    false
}
