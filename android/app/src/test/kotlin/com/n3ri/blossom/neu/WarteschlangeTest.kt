package com.n3ri.blossom.neu

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class WarteschlangeTest {
    @get:Rule val folder = TemporaryFolder()

    private fun queue() = Warteschlange(File(folder.root, "queue.json"))
    private fun entry(id: String, text: String = "Text") = NewEntry(id = id, text = text, title = "Titel", target = Target(field = "garten"))

    @Test
    fun keepsEntriesInOrderAndSurvivesRestart() {
        queue().apply { add(entry("a")); add(entry("b")) }
        assertEquals(listOf("a", "b"), queue().all().map { it.id })
        assertEquals(Target(field = "garten"), queue().all().first().target)
    }

    @Test
    fun addingTheSameIdReplacesIt() {
        val q = queue()
        q.add(entry("a", "alt")); q.add(entry("a", "neu"))
        assertEquals(listOf("neu"), q.all().map { it.text })
    }

    @Test
    fun removingTheLastEntryDeletesTheFile() {
        val q = queue()
        q.add(entry("a")); q.remove("a")
        assertEquals(emptyList<NewEntry>(), q.all())
        assertFalse(File(folder.root, "queue.json").exists())
    }

    @Test
    fun anEntryWithoutIdIsRefused() {
        assertThrows(IllegalArgumentException::class.java) { queue().add(NewEntry(text = "x")) }
    }
}
