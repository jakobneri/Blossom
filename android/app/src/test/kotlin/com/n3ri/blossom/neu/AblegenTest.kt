package com.n3ri.blossom.neu

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AblegenTest {
    @Test
    fun shortWordsSearchSentencesSave() {
        assertFalse(isNote("Tomaten"))
        assertFalse(isNote("Pi Backup"))
        assertTrue(isNote("Tomaten: im Mai pflanzen"))
        assertTrue(isNote("eins zwei drei vier fünf"))
        assertTrue(isNote("Erste Zeile\nZweite"))
        assertTrue(isNote("a".repeat(31)))
    }

    @Test
    fun splitsTitleAndText() {
        assertEquals(Split("Tomaten", "im Mai pflanzen"), splitNote("Tomaten: im Mai pflanzen"))
        assertEquals(Split("Einkauf", "Milch, Brot"), splitNote("Einkauf\nMilch, Brot"))
        assertEquals(Split(null, "Tomaten im Mai pflanzen"), splitNote("  Tomaten im Mai pflanzen "))
        assertEquals("an abbreviation is no title", Split(null, "z. B. so"), splitNote("z. B. so"))
        assertEquals(Split(null, "Nur Titel:"), splitNote("Nur Titel:"))
    }

    private fun suggestion(reason: String, confidence: Double) = Suggestion("garten", null, confidence, reason)

    @Test
    fun asksOnlyWhenTheModeOrTheSuggestionCallsForIt() {
        assertTrue(mustAsk("auto", null))
        assertFalse(mustAsk("auto", suggestion("embedding", 0.3)))
        assertFalse(mustAsk("ask", suggestion("rule", 1.0)))
        assertTrue(mustAsk("ask", suggestion("embedding", 0.99)))
        assertTrue(mustAsk("unsure", suggestion("embedding", 0.8)))
        assertFalse(mustAsk("unsure", suggestion("embedding", 0.95)))
    }
}
