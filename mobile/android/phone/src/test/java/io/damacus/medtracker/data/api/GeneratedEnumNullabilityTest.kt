package io.damacus.medtracker.data.api

import io.medtracker.client.infrastructure.Serializer
import io.medtracker.client.models.Medication
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GeneratedEnumNullabilityTest {
    @Test
    fun nullableEnumWorksBeforeAnyHandwrittenApiGatewayIsConstructed() {
        val adapter = Serializer.moshi.adapter(Medication.ReorderStatus::class.java)

        assertNull(adapter.fromJson("null"))
        assertEquals("null", adapter.toJson(null))
        assertEquals(Medication.ReorderStatus.unknown_default_open_api, adapter.fromJson("\"future_status\""))
    }
}
