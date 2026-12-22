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

class DraftSharesTest {
    private val ids = listOf("a", "b", "c")
    private fun suggestion(field: String, confidence: Double) = Suggestion(field, null, confidence, "embedding")

    @Test
    fun fieldsGrowWithTheirSuggestion() {
        val suggest = SuggestResponse(suggestion("b", 0.8), listOf(suggestion("a", 0.2), suggestion("a", 0.1)))
        val shares = draftShares(ids, suggest, listOf(1.0, 1.0, 1.0))
        assertEquals(1, shares.lead)
        assertEquals(0.1 + 0.62 * 0.2, shares.weights[0], 1e-9)
        assertEquals(0.1 + 0.62 * 0.8, shares.weights[1], 1e-9)
        assertEquals("no suggestion, only the minimum", 0.1, shares.weights[2], 1e-9)
    }

    @Test
    fun withoutSuggestionTheStartShareStays() {
        val shares = draftShares(ids, null, listOf(3.0, 2.0, 1.0))
        assertEquals(-1, shares.lead)
        assertEquals(listOf(3.0, 2.0, 1.0), shares.weights)
    }

    @Test
    fun aNoteOrAWordWithoutHitsIsADraft() {
        val none = FieldSearch("x", emptyList())
        assertTrue(isDrafting("Tomaten: im Mai pflanzen", null))
        assertTrue(isDrafting("Zwiebel", none))
        assertFalse(isDrafting("Zwiebel", null))
        assertFalse(isDrafting("  ", none))
    }

    @Test
    fun codeShowsWhenTheInputLooksLikeCodeOrNothingElseMatches() {
        assertTrue(looksLikeCode("loadConfig"))
        assertTrue(looksLikeCode("Store::open"))
        assertTrue(looksLikeCode("main.rs"))
        assertFalse(looksLikeCode("Tomaten"))
        assertEquals("run", codeQuery("run()"))
        assertNull(codeQuery("a"))
        val hit = CodeHit("g", "n", "k", "tomaten", null, null, null, 0)
        assertTrue(showsCode("loadConfig", listOf(hit), null))
        assertTrue(showsCode("Tomaten", listOf(hit), null))
        assertFalse(showsCode("Tomaten", emptyList(), null))
        val found = FieldSearch("x", listOf(FieldHits("f", 1.0, 1, false, emptyList())))
        assertTrue(showsCode("xyz", listOf(hit), found))
    }
}
