package com.n3ri.blossom

import com.n3ri.blossom.auth.AuthManager
import com.n3ri.blossom.auth.Pkce
import com.n3ri.blossom.data.ServerVersion
import com.n3ri.blossom.update.AppUpdater
import com.n3ri.blossom.update.GhAsset
import com.n3ri.blossom.update.GhRelease
import com.n3ri.blossom.data.BlossomJson
import com.n3ri.blossom.data.Note
import com.n3ri.blossom.data.NotePatch
import com.n3ri.blossom.data.Settings
import com.n3ri.blossom.data.UserSettings
import com.n3ri.blossom.ui.theme.parseHexColor
import androidx.compose.ui.graphics.Color
import com.n3ri.blossom.data.CodeSymbolHit
import com.n3ri.blossom.ui.MdBlock
import com.n3ri.blossom.ui.Screen
import com.n3ri.blossom.ui.codeHits
import com.n3ri.blossom.ui.inlineMarkdown
import com.n3ri.blossom.ui.parseMarkdown
import com.n3ri.blossom.ui.parseTags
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
    fun jsonUsesSnakeCaseAndSkipsNulls() {
        val n = BlossomJson.decodeFromString<Note>(
            """{"id":"1","path":"a.md","title":"A","body_md":"x","tags":[],"source":"web","created_at":1,"updated_at":2,"deleted_at":null,"version":3,"extra":true}""",
        )
        assertEquals("x", n.bodyMd)
        assertEquals(2L, n.updatedAt)
        assertEquals("""{"body_md":"y","version":3}""", BlossomJson.encodeToString(NotePatch(bodyMd = "y", version = 3)))
    }

    @Test
    fun parsesMarkdownBlocks() {
        val b = parseMarkdown("---\ntags: [a]\n---\n# Titel\n\nText\nweiter\n\n- [x] fertig\n  1. eins\n> Zitat\n```\ncode\n```\n---")
        assertEquals(MdBlock.Heading(1, "Titel"), b[0])
        assertEquals(MdBlock.Paragraph("Text\nweiter"), b[1])
        assertEquals(MdBlock.Item(0, "☑", "fertig"), b[2])
        assertEquals(MdBlock.Item(1, "1.", "eins"), b[3])
        assertEquals(MdBlock.Quote("Zitat"), b[4])
        assertEquals(MdBlock.Code("code"), b[5])
        assertEquals(MdBlock.Rule, b[6])
    }

    @Test
    fun inlineMarkdownStripsMarkers() {
        val s = inlineMarkdown("**fett** und *kursiv*, `code`, [[Ziel|Alias]] und [Link](https://x.y) snake_case_name")
        assertEquals("fett und kursiv, code, Alias und Link snake_case_name", s.text)
        assertFalse(s.text.contains("*"))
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
    fun parsesTags() {
        assertEquals(listOf("a", "b-c", "d"), parseTags("#a, b-c  d,a"))
    }

    @Test
    fun codeSymbolsAndDeepLinks() {
        val json = """[{"graph_id":"g1","graph_name":"blossom","key":"crates_x::run","label":"run()","kind":"function",
            "source_file":"crates/x.rs","source_location":"L4","degree":3,"extra":1}]"""
        val hits = codeHits(BlossomJson.decodeFromString<List<CodeSymbolHit>>(json))
        assertEquals("run()", hits[0].title)
        assertEquals("blossom  ·  crates/x.rs:L4", hits[0].path)
        assertEquals("Funktion", hits[0].snippet)

        val screen = Screen.Code("g1", "a b::c")
        assertEquals("code/g1?symbol=a+b%3A%3Ac", screen.page)
        assertEquals(screen, Screen.parse(screen.key))
        assertEquals(Screen.Code("g1"), Screen.parse(Screen.Code("g1").key))
        assertEquals("code/g1", Screen.Code("g1").page)
    }

    @Test
    fun userSettingsTakeOnlyChangedUiColors() {
        val json = """{"version":3,"changed":["ui.colors.accent","graph.physics.gravity"],
            "values":{"ui":{"colors":{"accent":"#112233","background":"#0d0f15"}},"graph":{"physics":{"gravity":0.2}}},
            "toml":"","warnings":[]}"""
        assertEquals(mapOf("ui.colors.accent" to Color(0xFF112233)), UserSettings.uiColors(json))
        assertEquals(Color(0x80AABBCC), parseHexColor("#aabbcc80"))
        assertEquals(null, parseHexColor("#abc"))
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

    @Test
    fun releaseOpensTheNewInterfaceUnlessTheOldOneWasChosen() {
        assertTrue(neuWanted(null, debug = false))
        assertTrue(neuWanted("1", debug = false))
        assertFalse(neuWanted("0", debug = false))
        // Der Debug-Build bleibt bei der alten Oberfläche, bis jemand die neue öffnet.
        assertFalse(neuWanted(null, debug = true))
        assertTrue(neuWanted("1", debug = true))
        assertFalse(neuWanted("0", debug = true))
    }
}
