package com.n3ri.blossom.neu

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Ein frischer Server hat keine Felder (Server 0.6.x, „Felder wachsen aus dem Inhalt“): Start und Suche dürfen nicht abstürzen. */
class OhneFelderTest {
    private val sizes = listOf(Size(390.0, 844.0), Size(1440.0, 900.0), Size(844.0, 390.0))

    @Test
    fun layoutOfNoFieldsIsEmpty() {
        for (size in sizes) {
            assertEquals(emptyList<Double>(), shares(emptyList(), evening = false, compact = isCompact(size)))
            for (right in listOf(true, false)) {
                val frame = startFrame(emptyList(), size, right)
                assertTrue(frame.bounds.size <= 1)
                assertEquals(emptyList<List<Polygon>>(), wedges(frame, size).take(frame.bounds.size - 1).filter { false })
            }
        }
    }

    @Test
    fun responseWithoutFieldsDecodes() {
        val text = """{"fields":[],"unassigned":{"entries":0,"new_entries":0},"settings_version":0}"""
        val all = com.n3ri.blossom.data.BlossomJson.decodeFromString(FieldsResponse.serializer(), text)
        assertTrue(all.fields.isEmpty())
    }
}
