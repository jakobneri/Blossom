package com.n3ri.blossom.neu

import com.n3ri.blossom.R
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element

class TexteTest {
    /** Name (bei Mehrzahl mit Menge) → Text. */
    private fun texts(folder: String): Map<String, String> {
        val file = File("src/main/res/$folder/strings_neu.xml")
        val items = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file).documentElement.getElementsByTagName("*")
        return (0 until items.length).map { items.item(it) as Element }.filter { it.tagName != "plurals" }.associate {
            val name = if (it.tagName == "item") (it.parentNode as Element).getAttribute("name") + "/" + it.getAttribute("quantity") else it.getAttribute("name")
            name to it.textContent
        }
    }

    private val german = texts("values")
    private val english = texts("values-en")

    @Test
    fun bothLanguagesHaveTheSameTexts() {
        assertEquals(german.keys, english.keys)
        fun slots(text: String) = Regex("%\\d\\$[sd]").findAll(text).map { it.value }.toSortedSet()
        german.forEach { (name, text) -> assertEquals(name, slots(text), slots(english.getValue(name))) }
    }

    @Test
    fun textsFollowTheGlossary() {
        val banned = Regex("Notiz|Wissen|Merken|Vergessen|Hauptthema|Bereich|unsortiert|Aufräumen|Workspace|–|—", RegexOption.IGNORE_CASE)
        german.forEach { (name, text) -> assertTrue("$name: $text", !banned.containsMatchIn(text)) }
    }

    @Test
    fun everyErrorHasAReason() {
        assertEquals(R.string.neu_reason_offline, reasonOf(ApiError(ApiError.OFFLINE)))
        assertEquals(R.string.neu_reason_unauthorized, reasonOf(ApiError(401)))
        assertEquals(R.string.neu_reason_not_found, reasonOf(ApiError(404)))
        assertEquals(R.string.neu_reason_server, reasonOf(ApiError(ApiError.UNREADABLE)))
        assertEquals(R.string.neu_reason_server, reasonOf(IllegalStateException()))
    }
}
