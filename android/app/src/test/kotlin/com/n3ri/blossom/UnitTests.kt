package com.n3ri.blossom

import com.n3ri.blossom.auth.AuthManager
import com.n3ri.blossom.auth.Pkce
import com.n3ri.blossom.data.ServerVersion
import com.n3ri.blossom.update.AppUpdater
import com.n3ri.blossom.update.GhAsset
import com.n3ri.blossom.update.GhRelease
import com.n3ri.blossom.data.Settings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UnitTests {
    @Test
    fun pkceIsBase64UrlSha256() {
        assertEquals(
            "RDwjlsfKa0dBwwmOi-9aJnMd02TLdXunqC6oYsLeB40",
            Pkce.challenge("dBjftJeZ4CVP-mJ92K1ggSj9uMRpsQvb9pjUxnasTJk"),
        )
        assertTrue(Pkce.random().length >= 43)
    }

    @Test
    fun scopesFollowServer() {
        assertEquals(AuthManager.SCOPES, AuthManager.scopesFor(null))
        assertEquals(
            "notes:read notes:write knowledge:read knowledge:write",
            AuthManager.scopesFor(listOf("notes:read", "notes:write", "knowledge:read", "knowledge:write")),
        )
    }

    @Test
    fun normalizesServer() {
        assertEquals("https://blossom.n3ri.com", Settings.normalizeServer(" blossom.n3ri.com/ "))
        assertEquals("http://localhost:8161", Settings.normalizeServer("http://localhost:8161"))
    }

    @Test
    fun uuidV7HasVersionVariantAndTime() {
        val id = com.n3ri.blossom.data.UuidV7.generate(0x0123456789ABL)
        assertTrue(Regex("^01234567-89ab-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$").matches(id))
        val a = com.n3ri.blossom.data.UuidV7.generate(1000)
        val b = com.n3ri.blossom.data.UuidV7.generate(2000)
        assertTrue(a < b)
    }

    @Test
    fun captureTitles() {
        assertEquals("example.org", CaptureActivity.titleFrom("https://www.example.org/x?y\nmehr"))
        assertEquals("Einkauf", CaptureActivity.titleFrom("\n# Einkauf\n- Milch"))
        assertEquals("Notiz", CaptureActivity.titleFrom("  "))
    }

    @Test
    fun comparesServerVersions() {
        assertTrue(ServerVersion.isTooOld("0.1.9", "0.2.0"))
        assertTrue(ServerVersion.isTooOld("0.2", "0.2.1"))
        assertFalse(ServerVersion.isTooOld("0.2.0", "0.2.0"))
        assertFalse(ServerVersion.isTooOld("1.0.0-rc1", "0.9.9"))
        assertFalse(ServerVersion.isTooOld("garbage", "0.2.0"))
        assertEquals(listOf(0, 2, 0), ServerVersion.parse("v0.2.0+build"))
    }

    @Test
    fun appUpdaterPicksNewestStableAndroidRelease() {
        val apk = listOf(GhAsset("blossom.apk", "https://example.com/blossom.apk", 10, "sha256:" + "a".repeat(64)))
        val latest = AppUpdater.pickLatest(
            listOf(
                GhRelease("server-v9.0.0", "u", assets = apk),
                GhRelease("android-v0.7.3", "u073", assets = apk),
                GhRelease("android-v0.10.0", "u0100", body = "neu", assets = apk),
                GhRelease("android-v0.11.0", "rc", prerelease = true, assets = apk),
                GhRelease("android-v0.12.0", "ohne-apk"),
            ),
        )!!
        assertEquals("0.10.0", latest.version)
        assertEquals("a".repeat(64), latest.sha256)
        assertTrue(AppUpdater.isNewer("0.10.0", "0.9.9"))
        assertFalse(AppUpdater.isNewer("0.7.2", "0.7.2"))
        assertFalse(AppUpdater.isNewer("0.7.1", "0.7.2"))
    }
}
