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

class FlushTest {
    @get:Rule val folder = TemporaryFolder()

    private fun queue(vararg entries: NewEntry) = Warteschlange(File(folder.root, "queue.json")).also { q -> entries.forEach(q::add) }
    private fun entry(id: String, target: Target? = null) = NewEntry(id = id, text = "Text $id", target = target)
    private fun run(q: Warteschlange, save: suspend (NewEntry) -> Unit) = kotlinx.coroutines.runBlocking { flush(q, save) }

    @Test
    fun sendsEverythingAndEmptiesTheQueue() {
        val sent = mutableListOf<String>()
        val q = queue(entry("a"), entry("b"))
        assertEquals(Flush.Done, run(q) { sent += it.id!! })
        assertEquals(listOf("a", "b"), sent)
        assertEquals(0, q.size())
    }

    @Test
    fun aMissingTargetFilesTheEntryWithoutOne() {
        val received = mutableListOf<NewEntry>()
        val q = queue(entry("a", Target(topic = "gone")))
        val result = run(q) { if (it.target != null) throw ApiError(422) else received += it }
        assertEquals(Flush.Done, result)
        assertEquals(listOf<Target?>(null), received.map { it.target })
        assertEquals(0, q.size())
    }

    @Test
    fun anEntryTheServerRefusesStaysInTheQueue() {
        val q = queue(entry("a", Target(topic = "gone")), entry("b"))
        val sent = mutableListOf<String>()
        val result = run(q) { if (it.id == "a") throw ApiError(400) else sent += it.id!! }
        assertEquals("the next entry still goes out", listOf("b"), sent)
        assertEquals(Flush.Done, result)
        assertEquals(listOf("a"), q.all().map { it.id })
        assertEquals(1, q.size())
    }

    @Test
    fun anEntryWithoutTargetThatIsRefusedStays() {
        val q = queue(entry("a"))
        run(q) { throw ApiError(404) }
        assertEquals(listOf("a"), q.all().map { it.id })
    }

    @Test
    fun signedOutAndOfflineKeepEverythingAndStop() {
        val q = queue(entry("a"), entry("b"))
        assertEquals(Flush.SignedOut, run(q) { throw ApiError(401) })
        assertEquals(Flush.Retry, run(q) { throw ApiError(ApiError.OFFLINE) })
        assertEquals(Flush.Retry, run(q) { throw ApiError(503) })
        assertEquals(2, q.size())
    }

    @Test
    fun conflictMeansArrived() {
        val q = queue(entry("a"))
        assertEquals(Flush.Done, run(q) { throw ApiError(409) })
        assertEquals(0, q.size())
    }

    @Test
    fun savedInAirplaneModeArrivesOnceInOrderWhenTheNetworkReturns() {
        val q = queue(entry("a"), entry("b"))
        val sent = mutableListOf<String>()
        // Flugmodus: nichts geht hinaus, nichts geht verloren.
        assertEquals(Flush.Retry, run(q) { throw ApiError(ApiError.OFFLINE) })
        assertEquals(listOf("a", "b"), q.all().map { it.id })
        // Netz zurück, aber die Antwort auf den ersten Eintrag geht verloren: er kommt ein zweites Mal und gilt als angekommen.
        var first = true
        assertEquals(Flush.Done, run(q) { e ->
            if (first) { first = false; sent += e.id!!; throw ApiError(409) }
            sent += e.id!!
        })
        assertEquals(listOf("a", "b"), sent)
        assertEquals(0, q.size())
    }
}
