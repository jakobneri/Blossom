package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import org.junit.Test
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull

class ThreadsTest {
    @Test
    fun `thread answers decode with snake_case names and unknown keys`() {
        val json = """{"thread":{"id":"t","title":"Reifen","status":"open","created_by":"Anna","created_at":1,"last_message_at":2,"version":1,"unread":2,"messages":1,"open_calls":1,"extra":1},
            "messages":[{"id":"m","author":{"kind":"agent","name":"Claude","owner":"Anna","mine":false},"body_md":"**Hallo**","reply_to":null,"created_at":3}],
            "more":false,"calls":[{"id":"c","message_id":"m","client_id":"x","agent":"Claude","owner":"Anna","requested_by":"Bob","status":"pending","created_at":4,"mine":false}]}"""
        val d = BlossomJson.decodeFromString<ThreadDetail>(json)
        assertEquals("Reifen", d.thread.title)
        assertEquals(1, d.thread.openCalls)
        assertEquals("Anna", d.messages[0].author.owner)
        assertNull(d.messages[0].replyTo)
        assertEquals("pending", d.calls[0].status)
    }

    @Test
    fun `requests to the server use snake_case`() {
        assertEquals("""{"title":"A","body_md":"B","call":["x"]}""", BlossomJson.encodeToString(NewThreadRequest("A", "B", listOf("x"))))
        assertEquals("""{"body_md":"B","call":[]}""", BlossomJson.encodeToString(NewMessageRequest("B")))
    }

    @Test
    fun `toggling an agent adds and removes it`() {
        assertEquals(setOf("a"), toggledCall(emptySet(), "a"))
        assertEquals(emptySet<String>(), toggledCall(setOf("a"), "a"))
    }

    @Test
    fun `an entry from a message keeps the text and names the thread`() {
        val m = Nachricht("m", ThreadAutor("agent", "Claude"), "  Ergebnis  ", null, 0)
        val e = entryFromMessage("Reifen vergleichen", m)
        assertEquals("Ergebnis", e.text)
        assertEquals("Reifen vergleichen", e.title)
    }

    @Test
    fun `thread targets survive a restart`() {
        assertEquals(Ziel.Thread("abc"), Ziel.parse(Ziel.Thread("abc").key))
        assertEquals(Ziel.Threads, Ziel.parse(Ziel.Threads.key))
        assertEquals(listOf(Ziel.Start, Ziel.Threads, Ziel.Thread("abc")), open(open(listOf(Ziel.Start), Ziel.Threads), Ziel.Thread("abc")))
    }
}
