package com.n3ri.blossom.neu

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Vergleicht den Satz mit dem Web. Die Vorlage schreibt android/tools/satz-vorlage.ts. */
class SatzTest {
    @Serializable
    private data class RowCase(val x: Double, val y: Double, val right: Boolean, val cut: Boolean, val fs: Double, val text: String)

    @Serializable
    private data class FieldCase(val name: List<Double>?, val rows: List<RowCase>)

    @Serializable
    private data class Case(val width: Double, val height: Double, val count: Int, val start: List<FieldCase>, val rough: List<FieldCase>, val fan: List<List<Double>?>)

    private object Widths : Measure {
        override fun name(text: String) = text.length * 52.0
        override fun bearings(text: String) = Bearings(8.0, 2.0)
        override fun body(text: String, bold: Boolean) = text.length * if (bold) 55.0 else 50.0
    }

    private val cases: List<Case> = Json.decodeFromString(javaClass.getResource("/satz.json")!!.readText())
    private val names = listOf("Reisen", "Garten", "Server", "Küche", "Musik", "Lesen", "Sport", "Fotos", "Werkstatt", "Familie", "Sprachen", "Finanzen")
    private val topics = listOf("Italien", "Bahnfahren", "Alte Karten", "Zelt", "Fähren", "Kosten")
    private val titles = listOf("Packliste für das Zelt", "Neue Fahrpläne ab Mai")

    private fun field(i: Int) = FieldText(
        names[i],
        if (i % 3 > 0) "${i % 3} neu" else "",
        titles.take(i % 3).mapIndexed { k, title -> EntryTitle(EntryKind.entries.first(), "$k", title) },
        topics.take(i * 5 % 7),
    )

    private fun startOf(case: Case): Pair<Size, Frame> {
        val size = Size(case.width, case.height)
        val parts = shares(List(case.count) { Weighted(1 + it % 3 * 0.4, 1.0, 1.0) }, evening = false, compact = isCompact(size))
        return size to startFrame(parts, size, right = true)
    }

    private fun setting(size: Size, frame: Frame, rough: Boolean = false): Setting {
        val scale = scaleOf(size)
        return Setting(size, Widths, scale, listOf(Circle(frame.dot.x, frame.dot.y, frame.radius + (if (isCompact(size)) 8 else 18) * scale)), rough)
    }

    private fun compare(label: String, expected: List<Double>?, actual: NameBox?) {
        if (expected == null) return assertEquals(label, null, actual)
        assertNotNull(label, actual)
        listOf(actual!!.x, actual.y, actual.size).zip(expected).forEach { (a, e) -> assertEquals(label, e, a, 0.01) }
    }

    @Test
    fun startPageIsSetLikeOnTheWeb() {
        for (case in cases) for (rough in listOf(false, true)) {
            val (size, frame) = startOf(case)
            wedges(frame, size).forEachIndexed { i, parts ->
                val label = "${case.width.toInt()}x${case.height.toInt()}, ${case.count} fields, field $i, rough $rough"
                val expected = (if (rough) case.rough else case.start)[i]
                val block = fitStart(parts.maxBy(::area), field(i), setting(size, frame, rough))
                compare(label, expected.name, block?.name)
                val rows = block?.rows.orEmpty()
                assertEquals(label, expected.rows.map { it.text }, rows.map { row -> row.words.joinToString(" ") { it.text + it.after } })
                expected.rows.zip(rows).forEach { (e, a) ->
                    assertEquals(label, e.x, a.x, 0.01)
                    assertEquals(label, e.y, a.y, 0.01)
                    assertEquals(label, e.fs, a.p.size, 0.01)
                    assertEquals(label, e.right, a.right)
                    assertEquals(label, e.cut, a.cut)
                }
            }
        }
    }

    @Test
    fun fanAndHeadingAreSetLikeOnTheWeb() {
        for (case in cases) {
            val size = Size(case.width, case.height)
            val frame = openFrame(0, case.count, size)
            val o = Setting(size, Widths, scaleOf(size))
            wedges(frame, size).forEachIndexed { i, parts ->
                val name = if (i == 0) pageHeading(names[0], o) else fitFanName(parts.maxBy(::area), names[i], size.height, o)
                compare("${case.width.toInt()}x${case.height.toInt()}, ${case.count} fields, field $i", case.fan[i], name)
            }
        }
    }

    @Test
    fun everyFieldKeepsItsNameOnAPhone() {
        val size = Size(360.0, 780.0)
        for (n in 1..12) {
            val frame = startFrame(shares(List(n) { Weighted(1.0 + it % 3, 1.0, 1.0) }, evening = false, compact = true), size, right = true)
            wedges(frame, size).forEachIndexed { i, parts ->
                assertNotNull("$n fields, field $i", fitStart(parts.maxBy(::area), field(i), setting(size, frame)))
            }
        }
    }

    @Test
    fun textStaysInsideTheSystemBars() {
        val size = Size(412.0, 915.0)
        val frame = startFrame(shares(List(5) { Weighted(1.0, 1.0, 1.0) }, evening = false, compact = true), size, right = true)
        val margins = flowMargins(true, scaleOf(size)).copy(top = 70.0, bottom = 60.0)
        val o = Setting(size, Widths, scaleOf(size), listOf(Circle(frame.dot.x, frame.dot.y, frame.radius + 8)), margins = margins)
        wedges(frame, size).forEachIndexed { i, parts ->
            val block = fitStart(parts.maxBy(::area), field(i), o)!!
            assertTrue("field $i", block.top >= 70 - 0.01 && block.bottom <= 915 - 60 + 6.01)
        }
    }
}
