package io.damacus.medtracker.wear

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

class WordmarkTest {
    @Test
    fun builtNameMatchesTheSharedWordmark() {
        assertEquals(File("../../../assets/wordmark.txt").readText().trim(), BuildConfig.WORDMARK)
    }
}
