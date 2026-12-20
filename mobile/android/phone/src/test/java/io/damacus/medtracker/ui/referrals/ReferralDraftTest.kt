package io.damacus.medtracker.ui.referrals

import io.medtracker.client.models.PersonalReferralEvidenceUpdate.Kind
import io.medtracker.client.models.ReferralClosureReason
import io.medtracker.client.models.ReferralStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class ReferralDraftTest {
    private val draft = ReferralDraft("Fictional MRI", status = ReferralStatus.planned, source = "Discussion")

    @Test fun eventDateNeverDefaultsToTheDateOfEntry() {
        assertNull(draft.evidence().eventDate)
        for (date in listOf("2026", "0000-05", "2026-13", "2026-02-29", "2026-2", "2026-02-30")) {
            assertNotNull(date, draft.copy(date = date).problem(null))
        }
        for (date in listOf("2024-02", "2024-02-29")) {
            val historical = draft.copy(date = date, kind = Kind.historical)
            assertNull(historical.problem(ReferralStatus.booked))
            assertEquals(date, historical.evidence().eventDate)
        }
        assertNotNull(draft.copy(kind = Kind.historical).problem(ReferralStatus.sent))
        assertNotNull(draft.problem(ReferralStatus.sent))
        assertNull(draft.copy(kind = Kind.correction).problem(ReferralStatus.sent))
    }

    @Test fun preservesWordingOnlyForClosure() {
        val closed = draft.copy(status = ReferralStatus.closed,
            reason = ReferralClosureReason.withdrawn_by_patient, wording = "In their own words")
        assertEquals(closed.reason, closed.evidence().closureReason)
        assertEquals(closed.wording, closed.evidence().closureWording)
        val attended = closed.copy(status = ReferralStatus.attended).evidence()
        assertNull(attended.closureReason)
        assertNull(attended.closureWording)
    }
}
