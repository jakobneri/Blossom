package com.n3ri.blossom.neu

import com.n3ri.blossom.data.Settings
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ServerStandardTest {
    @Test
    fun loggedInWithoutStoredServerKeepsTheOldDefault() {
        assertTrue(Settings.legacyServerToKeep(stored = null, loggedIn = true))
    }

    @Test
    fun newInstallationsAndStoredServersStayAsTheyAre() {
        assertFalse(Settings.legacyServerToKeep(stored = null, loggedIn = false))
        assertFalse(Settings.legacyServerToKeep(stored = "https://example.org", loggedIn = true))
    }
}
