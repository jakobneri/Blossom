package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.encodeToJsonElement
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class FakeApiTest {
    private val api = FakeApi({ File("../../docs/neu/beispiele/$it.json").readText() }, now = { 1_798_000_000_000 })
    private val kompost = "019b4c00-0000-7000-8000-000000000104"

    private fun json(target: Target) = BlossomJson.encodeToJsonElement(target)

    private suspend fun failure(block: suspend () -> Unit): ApiError {
        try {
            block()
        } catch (e: ApiError) {
            return e
        }
        fail("expected an ApiError")
        throw AssertionError()
    }

    private suspend fun loose() = api.entries(EntryQuery(unassigned = true)).items

    @Test
    fun countsMatchTheLists() = runBlocking {
        assertEquals(listOf("reisen", "garten", "server"), api.ui().fields.map { it.id })
        val all = api.fields()
        for (field in all.fields) {
            assertEquals(field.id, api.entries(EntryQuery(field = field.id)).total, field.entries)
            assertEquals(field.id, api.entries(EntryQuery(field = field.id, new = true)).total, field.newEntries)
            field.topics.forEach { assertEquals(it.name, api.entries(EntryQuery(topic = it.id)).total, it.entries) }
        }
        assertEquals(2L, all.unassigned.entries)
        assertEquals(all.fields.sumOf { it.entries } + 2, api.entries().total)
    }

    @Test
    fun pagesCoverEveryEntryOnce() = runBlocking {
        val seen = mutableListOf<EntrySummary>()
        var cursor: String? = null
        do {
            val page = api.entries(EntryQuery(limit = 2, cursor = cursor))
            seen += page.items
            cursor = page.nextCursor
        } while (cursor != null)
        assertEquals(api.entries().items, seen)
        assertEquals(seen.size, seen.distinctBy { it.id }.size)
        assertEquals(422, failure { api.entries(EntryQuery(field = "garten", unassigned = true)) }.status)
        assertEquals(422, failure { api.entries(EntryQuery(cursor = "x")) }.status)
        assertEquals(422, failure { api.entries(EntryQuery(limit = 201)) }.status)
    }

    @Test
    fun readingClearsTheNewMark() = runBlocking {
        val new = api.entries(EntryQuery(new = true)).items.first()
        assertTrue(api.entry(new.kind, new.id).isNew)
        api.markRead(listOf(ReadItem(new.kind, new.id, new.version - 1)))
        assertTrue("an older version changes nothing", api.entry(new.kind, new.id).isNew)
        api.markRead(listOf(ReadItem(new.kind, new.id, new.version), ReadItem(EntryKind.Note, "unknown", 1)))
        assertFalse(api.entry(new.kind, new.id).isNew)
        assertTrue(api.fields().fields.flatMap { it.newest }.none { it.id == new.id })
    }

    @Test
    fun savingFollowsTargetRuleAndTopic() = runBlocking {
        val chosen = api.save(NewEntry("a", "Tomaten erst im Mai", target = Target(field = "garten", newTopic = "Gemüse")))
        assertEquals("Gemüse", chosen.entry.placement?.topic?.name)
        assertEquals(Origin.User, chosen.entry.placement?.origin)
        assertTrue(api.fields().fields.first { it.id == "garten" }.topics.any { it.name == "Gemüse" && it.entries == 1L })

        assertEquals(Origin.Rule, api.save(NewEntry("b", "Neues Zelt kaufen")).entry.placement?.origin)
        assertEquals("rule", api.suggest("neues zelt").suggestion?.reason)
        assertEquals(kompost, api.save(NewEntry("c", "Der Kompost ist voll")).entry.placement?.topic?.id)
        assertNull("only whole words count", api.suggest("Zeltplatz").suggestion)

        assertNull(api.save(NewEntry("d", "Milch\nund Brot")).entry.placement)
        assertEquals("Milch", loose().first { it.id == "d" }.title)
        assertEquals("sending twice means it arrived", 409, failure { api.save(NewEntry("d", "Milch")) }.status)
        assertEquals(422, failure { api.save(NewEntry("e", " ")) }.status)
        assertEquals(404, failure { api.save(NewEntry("e", "x", target = Target(field = "nirgends"))) }.status)
    }

    @Test
    fun assignAndUndoRestoreThePlacement() = runBlocking {
        val before = loose()
        val items = before.map { AssignItem(it.kind, it.id, it.version) }
        val one = items.first().copy(target = json(Target(field = "reisen")))
        val done = api.assign(AssignRequest(listOf(one) + items.drop(1), json(Target(topic = kompost))))
        assertEquals("reisen", done.items.first().placement?.field)
        assertEquals(kompost, done.items.last().placement?.topic?.id)
        assertTrue(loose().isEmpty())
        api.undo(done.undo)
        assertEquals(before.map { it.id }, loose().map { it.id })
        assertEquals("every change counts", before.first().version + 2, loose().first().version)
        val stale = failure { api.undo(done.undo) }
        assertEquals(409, stale.status)
        assertEquals(items.size, stale.body!!.conflicts.size)
    }

    @Test
    fun assignChangesAllOrNothing() = runBlocking {
        val items = loose().map { AssignItem(it.kind, it.id, it.version) }
        val target = json(Target(field = "garten", newTopic = "Neu"))
        val wrong = items.last().copy(target = json(Target(topic = "unknown")))
        assertEquals(404, failure { api.assign(AssignRequest(items.dropLast(1) + wrong, target)) }.status)
        assertEquals(409, failure { api.assign(AssignRequest(listOf(items.first(), items.last().copy(version = 9)), target)) }.status)
        assertEquals(422, failure { api.assign(AssignRequest(items)) }.status)
        assertEquals(items.size, loose().size)
        assertTrue(api.fields().fields.flatMap { it.topics }.none { it.name == "Neu" })
        val gone = api.assign(AssignRequest(listOf(AssignItem(EntryKind.Knowledge, "019b4c00-0000-7000-8000-000000000002")), JsonNull))
        assertNull(gone.items.single().placement)
    }

    @Test
    fun anOfferedRuleSortsTheNextEntry() = runBlocking {
        val item = loose().first { it.title == "Anruf am Montag" }
        val offer = api.assign(AssignRequest(listOf(AssignItem(item.kind, item.id)), json(Target(topic = kompost)))).ruleOffer
        assertNotNull(offer)
        api.save(NewEntry("a", "Ein Anruf fehlt noch"))
        assertEquals(1L, api.createRule(offer!!).assigned)
        assertEquals(Origin.Rule, api.entry(EntryKind.Note, "a").placement?.origin)
        assertEquals(kompost, api.suggest("Anruf").suggestion?.topic?.id)
    }

    @Test
    fun searchGroupsByField() = runBlocking {
        val found = api.search("plane")
        assertEquals("unassigned comes last", null, found.groups.last().field)
        assertEquals(0.0, found.groups.last().share, 0.0)
        assertEquals(1.0, found.groups.sumOf { it.share }, 1e-9)
        assertTrue(found.groups.all { group -> group.hits.all { "**" in it.snippet || "plane" in it.title.lowercase() } })
        assertTrue("plane" in found.best!!.title.lowercase())
        assertTrue(api.search("gibtesnicht").groups.isEmpty())
        assertTrue(api.search(" ").groups.isEmpty())
    }

    @Test
    fun offlineFailsLikeTheRealClient() = runBlocking {
        api.offline = true
        assertEquals(ApiError.OFFLINE, failure { api.fields() }.status)
        api.offline = false
        assertEquals(3, api.fields().fields.size)
    }

    @Test
    fun lockingCountsTheVersionUpAndDeletingChecksIt() = runBlocking {
        val first = loose().first()
        api.lock(first.kind, first.id, first.version)
        val locked = api.entry(first.kind, first.id)
        assertTrue(locked.locked)
        assertEquals(first.version + 1, locked.version)
        api.lock(first.kind, first.id)
        assertEquals("already locked stays as it is", locked.version, api.entry(first.kind, first.id).version)
        api.unlock(first.kind, first.id, locked.version)
        assertFalse(api.entry(first.kind, first.id).locked)
        assertEquals(409, failure { api.remove(first.kind, first.id, first.version) }.status)
        val now = api.entry(first.kind, first.id)
        api.remove(first.kind, first.id, now.version)
        assertEquals(404, failure { api.entry(first.kind, first.id) }.status)
        assertTrue(loose().none { it.id == first.id })
    }

    @Test
    fun editingChecksTheVersionAndKeepsKnowledgeTitles() = runBlocking {
        val first = loose().first()
        api.update(first.kind, first.id, first.version, if (first.kind == EntryKind.Note) "Neuer Titel" else null, "Neuer Text")
        val changed = api.entry(first.kind, first.id)
        assertEquals("Neuer Text", changed.text)
        assertEquals(first.version + 1, changed.version)
        assertEquals(if (first.kind == EntryKind.Note) "Neuer Titel" else first.title, changed.title)
        assertEquals(409, failure { api.update(first.kind, first.id, first.version, null, "Alt") }.status)
        assertEquals(422, failure { api.update(first.kind, first.id, changed.version, null, " ") }.status)
    }

    @Test
    fun deletedEntriesLiveInTheTrashUntilRestoredOrPurged() = runBlocking {
        val items = loose()
        val (a, b) = items[0] to items[1]
        api.remove(a.kind, a.id, a.version)
        api.remove(b.kind, b.id, b.version)
        val trash = api.entries(EntryQuery(deleted = true))
        assertEquals(2L, trash.total)
        assertTrue(loose().none { it.id == a.id || it.id == b.id })

        val gone = trash.items.first { it.id == a.id }
        val newest = api.versions(a.kind, a.id).first { !it.deleted }
        assertEquals(409, failure { api.restoreVersion(a.kind, a.id, newest.version, gone.version + 5) }.status)
        api.restoreVersion(a.kind, a.id, newest.version, gone.version)
        assertTrue(loose().any { it.id == a.id })

        val other = api.entries(EntryQuery(deleted = true)).items.single()
        assertEquals(409, failure { api.purge(b.kind, b.id, other.version + 1) }.status)
        api.purge(b.kind, b.id, other.version)
        assertEquals(0L, api.entries(EntryQuery(deleted = true)).total)
        assertEquals(404, failure { api.entry(b.kind, b.id) }.status)
    }

    @Test
    fun aSettingChangesWhatUiReads() = runBlocking {
        assertEquals("auto", api.ui().filing.mode)
        api.setSetting("ui.filing.mode", kotlinx.serialization.json.JsonPrimitive("ask"))
        api.setSetting("ui.fonts.size", kotlinx.serialization.json.JsonPrimitive(22))
        assertEquals("ask", api.ui().filing.mode)
        assertEquals(22, api.ui().fonts.size)
        api.setSetting("ui.filing.mode", null)
        assertEquals("auto", api.ui().filing.mode)
        assertEquals(422, failure { api.setSetting("editor.x", null) }.status)
    }

    @Test
    fun symbolsFindLabelsAndPaths() = runBlocking {
        assertEquals(listOf("load_config", "Config"), api.symbols("config").map { it.label })
        assertEquals("Reads the file and applies defaults.", api.symbols("load_config").single().doc)
        assertEquals(422, failure { api.symbols("a") }.status)
    }

    @Test
    fun membersCanBeInvitedChangedAndRemoved() = runBlocking {
        assertEquals(listOf("Garten-WG", "Reise-Gruppe"), api.workspaces().filter { it.kind == "team" }.map { it.name })
        api.setMember("t1", "neu@example.org", "member")
        val added = api.members("t1").single { it.email == "neu@example.org" }
        api.setMember("t1", "neu@example.org", "admin")
        assertEquals("admin", api.members("t1").single { it.email == "neu@example.org" }.role)
        assertEquals(404, failure { api.setMember("t1", "fremd@example.org", "member") }.status)
        assertEquals(409, failure { api.removeMember("t1", "u2") }.status)
        api.removeMember("t1", added.userId)
        assertEquals(3, api.members("t1").size)
    }

    @Test
    fun rightsAreVersionedAndTheTemplateIsSeparate() = runBlocking {
        assertEquals(listOf("Claude"), api.clients().filter { it.kind == "agent" }.map { it.name })
        val start = api.rights("c1")
        assertEquals(0, start.version)
        val saved = api.putRights("c1", start.copy(delete = false))
        assertEquals(1, saved.version)
        assertEquals(409, failure { api.putRights("c1", start) }.status)
        assertEquals(true, api.rights(null).delete)
        assertEquals(404, failure { api.rights("nope") }.status)
    }

    @Test
    fun backupRunsAndTheScheduleIsStored() = runBlocking {
        val before = api.backup().last!!.at
        api.runBackup()
        assertEquals(true, api.backup().last!!.at > before)
        api.putSchedule(scheduleWith(api.schedule(), 60, enabled = true))
        assertEquals("true", (api.schedule()["backup"] as kotlinx.serialization.json.JsonObject)["enabled"].toString())
    }

    @Test
    fun aFieldValueChangesOneField() = runBlocking {
        val before = api.ui().fields
        api.setSetting("ui.fields.${before[0].id}.name", kotlinx.serialization.json.JsonPrimitive("Umbenannt"))
        val after = api.ui().fields
        assertEquals("Umbenannt", after[0].name)
        assertEquals(before.drop(1), after.drop(1))
        api.setSetting("ui.fields", fieldsJson(after.reversed()))
        assertEquals(after.reversed().map { it.id }, api.ui().fields.map { it.id })
    }

    @Test
    fun pickAimsListTopicsFilterThemAndOfferNewOnes() = runBlocking {
        val fields = api.fields().fields
        val only = { name: String -> "nur $name" }
        val created = { name: String, field: String -> "$name in $field" }
        val all = pickAims(fields, "", null, only, created)
        assertEquals(fields.size, all.size)
        for ((i, f) in fields.withIndex()) assertEquals(Target(field = f.id), all[i].last().target)
        val topic = fields.flatMap { it.topics }.first()
        val some = pickAims(fields, topic.name.take(3), topic.id, only, created)
        assertEquals(topic.id, some.flatten().first().target.topic)
        assertEquals(true, some.flatten().none { it.target.newTopic != null })
        val none = pickAims(fields, "  zzzqq ", null, only, created)
        assertEquals(fields.map { Target(field = it.id, newTopic = "zzzqq") }, none.map { it.single().target })
    }
}

class FakeApiWorkspacesTest {
    private var current: String? = null
    private val api = FakeApi({ File("../../docs/neu/beispiele/$it.json").readText() }, now = { 1_798_000_000_000 }, workspace = { current })

    @Test
    fun eachWorkspaceHasItsOwnEntries() = runBlocking {
        val mine = api.entries().total
        current = "t1"
        val team = api.entries()
        assertEquals(3L, team.total)
        assertEquals(true, mine != team.total)
        // Ein Eintrag aus dem Team ist im persönlichen Workspace nicht zu finden.
        current = null
        assertEquals(404, runCatching { api.entry(EntryKind.Note, team.items.first().id) }.exceptionOrNull().let { (it as ApiError).status })
    }

    @Test
    fun anEntrySavedForATeamLandsThereEvenAfterTheChoiceChanged() = runBlocking {
        current = null // inzwischen zurück zu „Persönlich“
        val saved = api.save(NewEntry(id = "q1", text = "Aus der Warteschlange", workspace = "t1")).entry
        assertEquals(4L, api.entries().let { current = "t1"; api.entries().total })
        assertEquals(saved.id, api.entry(EntryKind.Note, "q1").id)
        current = null
        assertEquals(404, (runCatching { api.entry(EntryKind.Note, "q1") }.exceptionOrNull() as ApiError).status)
    }

    @Test
    fun aQueuedMoveRunsInItsOwnWorkspace() = runBlocking {
        current = "t1"
        val id = api.entries().items.first().id
        current = null
        val moved = api.assignIn("t1", AssignRequest(listOf(AssignItem(EntryKind.Note, id)), BlossomJson.encodeToJsonElement(Target(field = "garten"))))
        assertEquals("garten", moved.items.single().placement?.field)
    }
}
