package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Vergleicht Leiste und Treffer mit dem Web. Die Vorlage schreibt android/tools/satz-vorlage.ts. */
class SucheTest {
    @Serializable
    private data class RowCase(val x: Double, val y: Double, val right: Boolean, val cut: Boolean, val fs: Double, val text: String)

    @Serializable
    private data class FieldCase(val name: List<Double>?, val rows: List<RowCase>)

    @Serializable
    private data class Case(val width: Double, val height: Double, val value: String, val bar: List<Double>, val bounds: List<Double>, val fields: List<FieldCase>)

    private object Widths : Measure {
        override fun name(text: String) = text.length * 52.0
        override fun bearings(text: String) = Bearings(8.0, 2.0)
        override fun body(text: String, bold: Boolean) = text.length * if (bold) 55.0 else 50.0
    }

    private fun read(name: String) = javaClass.getResource("/$name.json")!!.readText()
    private val cases: List<Case> = Json.decodeFromString(read("suche"))
    private val search: FieldSearch = BlossomJson.decodeFromString(read("suche-antwort"))
    private val ids = listOf("reisen", "garten", "server", "musik", "lesen")
    private val names = listOf("Reisen", "Garten", "Server", "Küche", "Musik")

    @Test
    fun barAndHitsAreSetLikeOnTheWeb() {
        for (case in cases) {
            val size = Size(case.width, case.height)
            val label = "${case.width.toInt()}x${case.height.toInt()} ${case.value}"
            val weights = searchWeights(ids.map { id -> search.groups.find { it.field == id }?.share ?: 0.0 })
            val lead = weights.indexOf(weights.max())
            val layout = searchLayout(weights, lead, barSize(case.value, false, 0, size, Widths), size)
            val bar = layout.bar
            listOf(bar.x, bar.y, bar.width, bar.height, bar.radius).zip(case.bar).forEach { (a, e) -> assertEquals(label, e, a, 0.01) }
            layout.frame.bounds.toList().zip(case.bounds).forEach { (a, e) -> assertEquals(label, e, a, 0.01) }
            ids.forEachIndexed { i, id ->
                val expected = case.fields[i]
                val block = fitSearchField(layout, i, names[i], hitsOf(search, id), i == lead, size, Widths, scaleOf(size), flowMargins(isCompact(size), scaleOf(size)), budgetMs = 60_000)
                val at = "$label, $id"
                if (expected.name == null) return@forEachIndexed assertEquals(at, null, block)
                assertNotNull(at, block)
                listOf(block!!.name.x, block.name.y, block.name.size).zip(expected.name).forEach { (a, e) -> assertEquals(at, e, a, 0.01) }
                assertEquals(at, expected.rows.map { it.text }, block.rows.map { row -> row.words.joinToString(" ") { it.text + it.after } })
                expected.rows.zip(block.rows).forEach { (e, a) ->
                    assertEquals(at, e.y, a.y, 0.01)
                    assertEquals(at, e.fs, a.p.size, 0.01)
                    // Rechtsbündige Schritte rückt das Web ab der zweiten Zeile über den Rand hinaus.
                    if (!(a.right && a.p.indent > 0)) assertEquals(at, e.x, a.x, 0.01)
                }
            }
        }
    }

    @Test
    fun wordsKeepCommandsWholeAndMarkWhatWasFound() {
        val words = toWords("Vorher `plane --spannen`, dann [[Planung]] und **Regen**.", listOf("plan"))
        assertEquals(listOf("Vorher", "plane --spannen", "dann", "Planung", "und", "Regen."), words.map { it.text })
        assertTrue(words[1].code)
        assertEquals(",", words[1].after)
        assertEquals(listOf(Part("Plan", true), Part("ung", false)), words[3].parts)
        assertEquals(listOf(Part("Regen", true), Part(".", false)), words[5].parts)
        assertEquals(null, words[0].parts)
    }

    @Test
    fun largeTextMakesTheBarTallerButNotWiderThanThePhone() {
        val size = Size(390.0, 844.0)
        val usual = barSize("plane", false, 1, size, Widths)
        val large = barSize("plane", false, 1, size, Widths, text = 2.0)
        assertEquals(usual.width, large.width, 1e-9)
        assertEquals(usual.height * 2, large.height, 1e-9)
    }
}
