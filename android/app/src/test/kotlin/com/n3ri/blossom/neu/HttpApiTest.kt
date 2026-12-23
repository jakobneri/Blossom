package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import io.ktor.client.HttpClient
import io.ktor.client.engine.android.Android
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.Collections
import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonNull
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** Echte Anfragen an einen kleinen Server auf diesem Rechner, Antworten aus docs/neu/beispiele. */
class HttpApiTest {
    private data class Request(val line: String, val auth: String?, val body: String)

    private val requests = Collections.synchronizedList(mutableListOf<Request>())
    private var answer: (Request) -> Pair<Int, String> = { 200 to "{}" }
    private val server = ServerSocket(0, 50, InetAddress.getLoopbackAddress())
    private val loop = thread(isDaemon = true) {
        while (true) (runCatching { server.accept() }.getOrNull() ?: break).use(::serve)
    }

    private fun serve(socket: Socket) {
        val input = socket.getInputStream()
        val head = StringBuilder()
        while (!head.endsWith("\r\n\r\n")) head.append(input.read().also { if (it < 0) return }.toChar())
        val lines = head.lines()
        fun header(name: String) = lines.firstOrNull { it.startsWith("$name:", ignoreCase = true) }?.substringAfter(":")?.trim()
        val body = input.readNBytes(header("Content-Length")?.toInt() ?: 0).decodeToString()
        val request = Request(lines[0].substringBeforeLast(" HTTP"), header("Authorization"), body)
        requests += request
        val (status, text) = answer(request)
        val bytes = text.toByteArray()
        val length = if (status == 204) "" else "Content-Length: ${bytes.size}\r\n"
        socket.getOutputStream().write("HTTP/1.1 $status X\r\n${length}Connection: close\r\n\r\n".toByteArray() + bytes)
    }

    private val http = HttpClient(Android) { expectSuccess = false }
    private var loggedOut = 0
    private var tokens: (Boolean) -> String? = { refresh -> if (refresh) "fresh" else "old" }
    private val address = "http://127.0.0.1:${server.localPort}"
    private val api = HttpApi(http, { address }, { tokens(it) }, { loggedOut++ })

    @After
    fun stop() {
        http.close()
        server.close()
    }

    private fun example(name: String) = File("../../docs/neu/beispiele/$name.json").readText()

    private fun failure(block: suspend () -> Unit): ApiError {
        try {
            runBlocking { block() }
        } catch (e: ApiError) {
            return e
        }
        fail("expected an ApiError")
        throw AssertionError()
    }

    private fun sent(block: suspend () -> Unit): Request {
        requests.clear()
        runBlocking { block() }
        return requests.single()
    }

    @Test
    fun readsUseThePathsOfTheContract() {
        answer = { 200 to example("fields") }
        assertEquals("GET /api/v1/fields", sent { assertEquals(3, api.fields().fields.size) }.line)
        answer = { 200 to example("entries") }
        assertEquals("GET /api/v1/entries?limit=50", sent { api.entries() }.line)
        assertEquals(
            "GET /api/v1/entries?field=reisen&topic=t&new=true&limit=20&cursor=a%2Bb",
            sent { api.entries(EntryQuery("reisen", "t", new = true, limit = 20, cursor = "a+b")) }.line,
        )
        assertEquals(
            "GET /api/v1/entries?unassigned=true&limit=50",
            sent { api.entries(EntryQuery(unassigned = true)) }.line,
        )
        answer = { 200 to example("entry") }
        assertEquals("GET /api/v1/entries/note/x", sent { api.entry(EntryKind.Note, "x") }.line)
        assertEquals("GET /api/v1/entries/knowledge/x", sent { api.entry(EntryKind.Knowledge, "x") }.line)
        answer = { 200 to example("search") }
        assertEquals(
            "GET /api/v1/search/fields?q=gr%C3%BCne+plane+%26+zelt&per_field=3",
            sent { api.search("grüne plane & zelt", 3) }.line.replace("%20", "+"),
        )
        answer = { 200 to example("settings") }
        val request = sent { assertEquals(listOf("reisen", "garten", "server"), api.ui().fields.map { it.id }) }
        assertEquals("GET /api/v1/settings", request.line)
        assertEquals("Bearer old", request.auth)
    }

    @Test
    fun writesSendOnlyKnownKeys() {
        answer = { 204 to "" }
        val read = sent { api.markRead(listOf(ReadItem(EntryKind.Note, "x", 2))) }
        assertEquals("POST /api/v1/entries/read", read.line)
        assertEquals("""{"items":[{"kind":"note","id":"x","version":2}]}""", read.body)
        answer = { 200 to example("suggest") }
        assertEquals("""{"text":"Zelt"}""", sent { api.suggest("Zelt") }.body)
        answer = { 201 to example("entry-saved") }
        val saved = sent { api.save(NewEntry("x", "Tomaten", target = Target(field = "garten", newTopic = "Gemüse"))) }
        assertEquals("""{"id":"x","text":"Tomaten","target":{"field":"garten","new_topic":"Gemüse"}}""", saved.body)
        answer = { 201 to example("rule-saved") }
        val rule = sent { api.createRule(NewRule(listOf("Zelt"), Target(topic = "t"))) }
        assertEquals("POST /api/v1/rules", rule.line)
        assertEquals("""{"words":["Zelt"],"target":{"topic":"t"}}""", rule.body)
    }

    @Test
    fun nullTargetsSurviveAssignAndUndo() {
        answer = { 200 to example("assign-response") }
        val item = AssignItem(EntryKind.Note, "x", 1)
        assertEquals(
            """{"items":[{"kind":"note","id":"x","version":1}],"target":null}""",
            sent { api.assign(AssignRequest(listOf(item), JsonNull)) }.body,
        )
        val undo = runBlocking { api.assign(AssignRequest(listOf(item), JsonNull)).undo }
        assertEquals(undo, BlossomJson.parseToJsonElement(sent { api.undo(undo) }.body))
        assertTrue(requests.single().body.contains("\"target\":null"))
    }

    @Test
    fun refreshesTheTokenOnce() {
        answer = { if (it.auth == "Bearer fresh") 200 to example("fields") else 401 to "" }
        runBlocking { api.fields() }
        assertEquals(listOf("Bearer old", "Bearer fresh"), requests.map { it.auth })
        assertEquals(0, loggedOut)

        requests.clear()
        answer = { 401 to """{"error":"unauthorized","message":"no"}""" }
        assertEquals(401, failure { api.fields() }.status)
        assertEquals(2, requests.size)
        assertEquals(1, loggedOut)

        requests.clear()
        tokens = { null }
        assertEquals(401, failure { api.fields() }.status)
        assertEquals(0, requests.size)
    }

    @Test
    fun locksAndDeletesAddressTheEntryByKind() {
        answer = { 200 to "{}" }
        val lock = sent { api.lock(EntryKind.Knowledge, "k1", 3) }
        assertEquals("POST /api/v1/entries/knowledge/k1/lock", lock.line)
        assertEquals("""{"version":3}""", lock.body)
        val unlock = sent { api.unlock(EntryKind.Note, "n1") }
        assertEquals("POST /api/v1/entries/note/n1/unlock", unlock.line)
        assertEquals("{}", unlock.body)
        answer = { 204 to "" }
        assertEquals("DELETE /api/v1/notes/n1?version=4", sent { api.remove(EntryKind.Note, "n1", 4) }.line)
        assertEquals("DELETE /api/v1/knowledge/k1?version=5", sent { api.remove(EntryKind.Knowledge, "k1", 5) }.line)
    }

    @Test
    fun trashRequestsAndRevisionsMatchTheServer() {
        answer = { 200 to "{\"items\":[],\"total\":0}" }
        assertEquals("GET /api/v1/entries?deleted=true&limit=100", sent { api.entries(EntryQuery(deleted = true, limit = 100)) }.line)
        answer = { 200 to """[{"version":4,"ts":9,"snapshot":{"title":"T","body_md":"A\nB","deleted_at":5}},{"version":3,"ts":7,"snapshot":{"content":"Wissen","deleted_at":null}}]""" }
        val list = runBlocking { api.versions(EntryKind.Note, "n1") }
        assertEquals(
            listOf(Fassung(4, 9, "T", "A\nB", true), Fassung(3, 7, "Wissen", "Wissen", false)),
            list,
        )
        answer = { 200 to "{}" }
        assertEquals("POST /api/v1/notes/n1/revisions/3/restore?version=4", sent { api.restoreVersion(EntryKind.Note, "n1", 3, 4) }.line)
        answer = { 204 to "" }
        assertEquals("DELETE /api/v1/entries/knowledge/k1?permanent=true&version=6", sent { api.purge(EntryKind.Knowledge, "k1", 6) }.line)
    }

    @Test
    fun aSettingIsSetOrReset() {
        assertEquals("""{"set":{"ui.filing.mode":"ask"}}""", settingRequest("ui.filing.mode", kotlinx.serialization.json.JsonPrimitive("ask")))
        assertEquals("""{"set":{"ui.filing.learn":false}}""", settingRequest("ui.filing.learn", kotlinx.serialization.json.JsonPrimitive(false)))
        assertEquals("""{"reset":["ui.side"]}""", settingRequest("ui.side", null))
    }

    @Test
    fun editsTouchOnlyTheFieldsOfTheirKind() {
        // Die Java-Laufzeit der Tests kennt PATCH nicht, Android schon: hier wird nur die Anfrage geprüft.
        assertEquals(
            "/notes/n1" to """{"version":2,"title":"Titel","body_md":"Text"}""",
            updateRequest(EntryKind.Note, "n1", 2, "Titel", "Text"),
        )
        assertEquals(
            "/knowledge/k1" to """{"version":3,"content":"Neu"}""",
            updateRequest(EntryKind.Knowledge, "k1", 3, null, "Neu"),
        )
    }

    @Test
    fun errorsKeepTheirDetails() {
        answer = { 409 to example("error-conflicts") }
        val conflict = failure { api.fields() }
        assertEquals(409, conflict.status)
        assertEquals("conflict", conflict.code)
        assertEquals(2L, conflict.body!!.conflicts.single().currentVersion)

        answer = { 502 to "<html>Bad Gateway</html>" }
        val proxy = failure { api.fields() }
        assertEquals(502, proxy.status)
        assertNull(proxy.body)

        answer = { 200 to "<html>Login</html>" }
        assertEquals(ApiError.UNREADABLE, failure { api.fields() }.status)

        server.close()
        loop.join()
        assertEquals(ApiError.OFFLINE, failure { api.fields() }.status)
    }

    @Test
    fun offlineSaveAndMoveReportOfflineSoNothingIsLost() {
        server.close()
        loop.join()
        val save = failure { api.save(NewEntry(id = "0197a000-0000-7000-8000-000000000001", text = "Text", title = "Titel")) }
        assertEquals(ApiError.OFFLINE, save.status)
        val move = failure { api.assign(AssignRequest(listOf(AssignItem(EntryKind.Note, "0197a000-0000-7000-8000-000000000002", 3)))) }
        assertEquals(ApiError.OFFLINE, move.status)
    }

    @Test
    fun memberBodyNamesEmailAndRole() {
        assertEquals("{\"email\":\"a@example.org\",\"role\":\"admin\"}", memberBody("a@example.org", "admin"))
        assertEquals(listOf("guest", "member", "admin"), grantable("admin"))
        assertEquals(ROLES, grantable("owner"))
        assertTrue(canManage("admin") && !canManage("member"))
    }

    @Test
    fun fieldVisibilityToggles() {
        val all = listOf("a", "b", "c")
        assertEquals(listOf("a", "c"), toggledFields(all, null, "b"))
        assertEquals(listOf("a", "b", "c"), listOf("a", "c").let { toggledFields(all, it, "b") ?: all })
        assertEquals(listOf("c"), toggledFields(all, listOf("a", "c"), "a"))
        val rights = ClientRights(fields = mapOf("w" to listOf("a", "c")))
        assertEquals(emptyMap<String, List<String>>(), withToggledField(rights, "w", all, "b").fields)
        assertEquals(mapOf("w" to listOf("a", "c")), withToggledField(ClientRights(), "w", all, "b").fields)
    }

    @Test
    fun rightsBodyHoldsOnlyVersionAndRights() {
        val body = rightsBody(ClientRights(clientId = "x", name = "Claude", version = 2, delete = false, fields = mapOf("w" to listOf("a"))))
        assertEquals("{\"version\":2,\"read\":true,\"save\":true,\"delete\":false,\"settings\":true,\"fields\":{\"w\":[\"a\"]},\"unassigned\":true}", body)
        assertEquals('h' to 2L, agoOf(0, 2 * 3_600_000L + 5))
        assertNull(agoOf(null, 1))
    }

    @Test
    fun scheduleKeepsTheRestAndSetsTheLocalOffset() {
        val old = BlossomJson.parseToJsonElement("""{"backup":{"enabled":false,"every":"daily","weekday":0,"minute":240},"update":{"enabled":true},"utc_offset_min":0}""") as kotlinx.serialization.json.JsonObject
        val next = scheduleWith(old, 60, enabled = true, every = "weekly", minute = 90)
        assertEquals("""{"update":{"enabled":true},"backup":{"enabled":true,"every":"weekly","weekday":0,"minute":90},"utc_offset_min":60}""", next.toString())
        assertEquals(90, parseClock("1:30"))
        assertNull(parseClock("24:00"))
        assertEquals("04:05", clockOf(245))
    }

    @Test
    fun fieldHelpersFollowTheServerRules() {
        assertEquals("gaerten-2", makeId("Gärten", listOf("gaerten")))
        assertEquals("feld", makeId("!!!", emptyList()))
        val fields = listOf(FieldConfig("a", "A", "#b4c3d0"), FieldConfig("b", "B", "#ff5a36"))
        val created = newField(fields, "Neu")
        assertEquals("#1fa97c", created.color)
        assertEquals("neu", created.id)
        assertEquals(listOf("b", "a"), moved(fields, 0, 1).map { it.id })
        assertEquals(listOf("a", "b"), moved(fields, 0, -1).map { it.id })
        assertTrue(fieldsJson(fields).toString().startsWith("[{\"id\":\"a\",\"name\":\"A\",\"color\":\"#b4c3d0\",\"color_dark\":\"auto\""))
    }
}
