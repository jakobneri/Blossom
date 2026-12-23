package com.n3ri.blossom.neu

import org.junit.Assert.assertEquals
import org.junit.Test

class AuszeichnungTest {
    @Test
    fun blocksAreHeadingsListsStepsAndParagraphs() {
        assertEquals(
            listOf(
                MdBlock.Heading(1, "Titel"),
                MdBlock.Paragraph("Einleitung"),
                MdBlock.Heading(2, "Unter"),
                MdBlock.Bullets(listOf("eins", "zwei")),
                MdBlock.Steps(listOf("a", "b")),
                MdBlock.Heading(2, "Noch tiefer"),
            ),
            blocksOf("# Titel\nEinleitung\n## Unter\n- eins\n* zwei\n1. a\n2. b\n\n### Noch tiefer"),
        )
    }

    @Test
    fun spansNestAndLeaveLoneStarsAlone() {
        assertEquals(
            listOf("Text", "Bold", "Text", "Italic", "Text", "Underline", "Text", "Code", "Text", "Link"),
            spansOf("a **b** *c* ++d++ `e` [[f]]").map { it::class.simpleName },
        )
        assertEquals(
            listOf(MdSpan.Underline(listOf(MdSpan.Text("fett "), MdSpan.Bold(listOf(MdSpan.Text("und"))), MdSpan.Text(" unterstrichen")))),
            spansOf("++fett **und** unterstrichen++"),
        )
        assertEquals(listOf(MdSpan.Text("2 * 3 * 4")), spansOf("2 * 3 * 4"))
    }

    @Test
    fun plainDropsTheMarks() {
        assertEquals("Titel\na b c d", plain("## Titel\n- **a** ++b++ *c* [[d]]"))
    }

    @Test
    fun wrappingTogglesTheMark() {
        val on = wrapSelection("ein Wort hier", 4, 8, "**")
        assertEquals("ein **Wort** hier", on.value)
        assertEquals(6 to 10, on.start to on.end)
        assertEquals("ein Wort hier", wrapSelection(on.value, on.start, on.end, "**").value)
        val empty = wrapSelection("ab", 1, 1, "*")
        assertEquals("a**b", empty.value)
        assertEquals(2, empty.start)
    }

    @Test
    fun prefixingTogglesHeadingsBulletsAndNumbers() {
        val h = prefixLines("Titel\nText", 2, 2, "# ")
        assertEquals("# Titel\nText", h.value)
        assertEquals("Titel\nText", prefixLines(h.value, 0, 0, "# ").value)
        assertEquals("## Titel", prefixLines("# Titel", 0, 0, "## ").value)
        val list = prefixLines("a\nb\nc", 0, 5, "- ")
        assertEquals("- a\n- b\n- c", list.value)
        assertEquals("1. a\n2. b\n3. c", prefixLines(list.value, 0, list.value.length, "1. ").value)
    }
}
