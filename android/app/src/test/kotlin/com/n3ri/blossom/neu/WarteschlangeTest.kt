package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import java.io.File
import kotlinx.serialization.json.encodeToJsonElement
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

class VerschiebungenTest {
    @get:Rule val folder = TemporaryFolder()

    private fun queue(vararg moves: QueuedMove) = Verschiebungen(File(folder.root, "moves.json")).also { q -> moves.forEach(q::add) }
    private fun move(id: String, entry: String = "e-$id") = QueuedMove(
        id, AssignRequest(listOf(AssignItem(EntryKind.Note, entry, version = 3)), BlossomJson.encodeToJsonElement(Target.serializer(), Target(field = "garten"))),
    )
    private fun run(q: Verschiebungen, assign: suspend (QueuedMove) -> Unit) = kotlinx.coroutines.runBlocking { flushMoves(q, assign) }

    @Test
    fun movesSurviveARestartInOrderWithTheirVersions() {
        queue(move("a"), move("b"))
        val again = queue()
        assertEquals(listOf("a", "b"), again.all().map { it.id })
        assertEquals(3L, again.all().first().request.items.single().version)
    }

    @Test
    fun movedInAirplaneModeArrivesOnceInOrderWhenTheNetworkReturns() {
        val q = queue(move("a"), move("b"))
        assertEquals(Flush.Retry, run(q) { throw ApiError(ApiError.OFFLINE) })
        assertEquals(2, q.size())
        val sent = mutableListOf<String>()
        assertEquals(Flush.Done, run(q) { sent += it.request.items.single().id })
        assertEquals(listOf("e-a", "e-b"), sent)
        assertEquals(0, q.size())
        assertFalse(File(folder.root, "moves.json").exists())
    }

    @Test
    fun aRefusedMoveDropsOutAndTheNextOneStillGoesOut() {
        val q = queue(move("a"), move("b"))
        val sent = mutableListOf<String>()
        // 409: der Eintrag wurde inzwischen geändert, die neuere Änderung gilt.
        assertEquals(Flush.Done, run(q) { if (it.request.items.single().id == "e-a") throw ApiError(409) else sent += it.request.items.single().id })
        assertEquals(listOf("e-b"), sent)
        assertEquals(0, q.size())
        // Die abgelehnte wird einmal gemeldet, dann ist der Zähler leer.
        assertEquals(1, q.takeDropped())
        assertEquals(0, q.takeDropped())
    }

    @Test
    fun signedOutKeepsEverything() {
        val q = queue(move("a"))
        assertEquals(Flush.SignedOut, run(q) { throw ApiError(401) })
        assertEquals(1, q.size())
    }
}

class AltlastenTest {
    @Test
    fun anOldNoteBecomesAnEntryWithTheSameIdAndItsTagsInTheText() {
        val old = com.n3ri.blossom.outbox.OutboxNote("id-1", "Einkauf", "Milch\n", "Inbox/", "haushalt\nliste", 1)
        val entry = com.n3ri.blossom.outbox.entryOf(old)
        assertEquals("id-1", entry.id)
        assertEquals("Einkauf", entry.title)
        assertEquals("Milch\n\n#haushalt #liste", entry.text)
        assertEquals(null, entry.target)
    }

    @Test
    fun anOldNoteWithoutTagsOrTitleStaysAsItWas() {
        val entry = com.n3ri.blossom.outbox.entryOf(com.n3ri.blossom.outbox.OutboxNote("id-2", " ", "Text", null, "", 1))
        assertEquals("Text", entry.text)
        assertEquals(null, entry.title)
    }
}

class BereichWarteschlangeTest {
    @get:Rule val folder = TemporaryFolder()

    @Test
    fun anEntryKeepsItsWorkspaceInTheFileWhileTheChoiceChanges() {
        val q = Warteschlange(File(folder.root, "q.json"))
        q.add(NewEntry(id = "a", text = "für das Team", workspace = "t1"))
        q.add(NewEntry(id = "b", text = "für mich"))
        val again = Warteschlange(File(folder.root, "q.json")).all()
        assertEquals(listOf("t1", null), again.map { it.workspace })
    }

    @Test
    fun theWorkspaceIsNotPartOfTheRequestBody() {
        val body = BlossomJson.encodeToString(NewEntry.serializer(), NewEntry(id = "a", text = "x", workspace = null))
        assertEquals(false, body.contains("workspace"))
    }

    @Test
    fun aQueuedMoveKeepsItsWorkspace() {
        val q = Verschiebungen(File(folder.root, "m.json"))
        q.add(QueuedMove("m1", AssignRequest(listOf(AssignItem(EntryKind.Note, "e", 1))), "t1"))
        assertEquals("t1", Verschiebungen(File(folder.root, "m.json")).all().single().workspace)
    }

    @Test
    fun theWorkerSendsEachEntryToItsOwnWorkspace() {
        val q = Warteschlange(File(folder.root, "q.json"))
        q.add(NewEntry(id = "a", text = "x", workspace = "t1"))
        q.add(NewEntry(id = "b", text = "y"))
        val seen = mutableListOf<Pair<String?, String?>>()
        kotlinx.coroutines.runBlocking { flush(q) { seen += it.id to it.workspace } }
        assertEquals(listOf<Pair<String?, String?>>("a" to "t1", "b" to null), seen)
    }
}
