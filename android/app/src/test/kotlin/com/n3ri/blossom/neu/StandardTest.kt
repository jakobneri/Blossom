package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import org.junit.Assert.assertEquals
import org.junit.Test

class StandardTest {
    private fun ui(json: String) = readUi(BlossomJson.parseToJsonElement("""{"values":{"ui":$json}}"""))

    @Test
    fun missingValuesComeFromTheDefaults() {
        assertEquals(DEFAULT_UI, readUi(BlossomJson.parseToJsonElement("""{"version":0,"values":{}}""")))
        assertEquals(DEFAULT_UI, ui("{}"))
        val some = ui("""{"side":"left","colors":{"calm":80,"dot":null},"motion":{"open":{"duration_ms":300}}}""")
        assertEquals("left", some.side)
        assertEquals(DEFAULT_UI.colors.copy(calm = 80), some.colors)
        assertEquals(300, some.motion.open.durationMs)
        assertEquals(DEFAULT_UI.motion.open.curve, some.motion.open.curve)
        assertEquals(DEFAULT_UI.motion.grow, some.motion.grow)
        assertEquals(DEFAULT_UI.fields, some.fields)
    }

    @Test
    fun anUnreadableSectionLeavesTheOthersAlone() {
        val some = ui("""{"side":"left","fonts":{"size":"groß"},"fields":[{"id":"garten","name":"Garten","color":"#bfd941"}],"later":{"a":1}}""")
        assertEquals("left", some.side)
        assertEquals(DEFAULT_UI.fonts, some.fonts)
        assertEquals(listOf("garten"), some.fields.map { it.id })
    }

    @Test
    fun colorsAcceptOnlyHex() {
        assertEquals("#0a0a0a", validColor(" #0A0A0A "))
        assertEquals(null, validColor("oklch(0.5 0.1 20)"))
        assertEquals(null, validColor("#fff"))
    }
}
