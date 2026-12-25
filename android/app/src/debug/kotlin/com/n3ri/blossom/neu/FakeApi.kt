package com.n3ri.blossom.neu

import kotlinx.serialization.json.put
import android.content.Context
import com.n3ri.blossom.data.BlossomJson
import com.n3ri.blossom.data.UuidV7
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** [FakeApi] mit den Beispielen, die der Debug-Build als Assets mitbringt. */
fun fakeApi(context: Context, delayMs: Long = 150, workspace: () -> String? = { null }) =
    FakeApi({ name -> context.assets.open("$name.json").use { it.readBytes().decodeToString() } }, delayMs, workspace = workspace)

/**
 * [NeuApi] ohne Server, nur im Debug-Build. Beginnt mit docs/neu/beispiele, merkt sich Änderungen bis
 * zum Neustart und hält sich an die Regeln aus docs/neu/vertrag.md. Statt nach Bedeutung sortiert sie
 * nur nach Regeln und Themennamen ein. Zahlen zählt sie aus den vorhandenen Einträgen.
 */
class FakeApi(
    private val example: (name: String) -> String,
    private val delayMs: Long = 0,
    private val now: () -> Long = System::currentTimeMillis,
    /** Der gewählte Team-Workspace; `null` ist der persönliche. Jedes Team hat seine eigenen Einträge. */
    private val workspace: () -> String? = { null },
) : NeuApi {
    /** Jede Anfrage scheitert wie ohne Netz. */
    @Volatile
    var offline = false

    private val lock = Mutex()
    private val base: FieldsResponse = load("fields")
    private val topics = base.fields.flatMap { it.topics }.toMutableList()
    private val rules = mutableListOf(load<SavedRule>("rule-saved").rule)
    private val personalEntries = LinkedHashMap<String, EntryDetail>()
    private val teamEntries = mutableMapOf<String, LinkedHashMap<String, EntryDetail>>()
    private val trashes = mutableMapOf<String?, LinkedHashMap<String, EntryDetail>>()
    /** Der Workspace der Anfrage, die gerade läuft (die Antworten laufen nacheinander unter der Sperre). */
    private var scope: String? = null
    private val entries: LinkedHashMap<String, EntryDetail> get() = scope?.let { teamEntries.getOrPut(it) { teamSeed(it) } } ?: personalEntries
    private val trash: LinkedHashMap<String, EntryDetail> get() = trashes.getOrPut(scope) { LinkedHashMap() }
    private var teams = listOf(
        WorkspaceInfo("u1", "personal", "Persönlich", "me", "owner"),
        WorkspaceInfo("t1", "team", "Garten-WG", "garten", "admin"),
        WorkspaceInfo("t2", "team", "Reise-Gruppe", "reise", "guest"),
    )
    private val people = mutableMapOf("t1" to mutableListOf(
        Member("u1", "ich@example.org", "Ich", "admin"),
        Member("u2", "owner@example.org", null, "owner"),
        Member("u3", "gast@example.org", "Gast", "guest"),
    ))
    private val accounts = setOf("ich@example.org", "owner@example.org", "gast@example.org", "neu@example.org")
    private val clientList = listOf(Client("c1", "Claude", "agent", kotlinx.serialization.json.JsonPrimitive(System.currentTimeMillis() - 3_600_000)), Client("c2", "Pixel", "android"))
    private val rightsOf = mutableMapOf<String, ClientRights>()
    private var backupLast: BackupLast? = BackupLast(System.currentTimeMillis() - 86_400_000, true)
    private var plan: kotlinx.serialization.json.JsonObject = kotlinx.serialization.json.buildJsonObject {
        put("backup", kotlinx.serialization.json.buildJsonObject {
            put("enabled", false); put("every", "daily"); put("weekday", 0); put("minute", 240)
        })
        put("update", kotlinx.serialization.json.buildJsonObject { put("enabled", false) })
        put("utc_offset_min", 0)
    }
    private val code = listOf(
        CodeHit("g1", "beispiel", "n1", "load_config", "function", "src/config.rs", "L88", 7, "pub fn load_config(path: &Path) -> Result<Config, ConfigError>", "Reads the file and applies defaults."),
        CodeHit("g1", "beispiel", "n2", "Config", "struct", "src/config.rs", "L12", 4),
        CodeHit("g1", "beispiel", "n3", "main", "function", "src/main.rs", "L3", 2, "fn main()", null),
    )

    init {
        val search: FieldSearch = load("search")
        val details = listOf(load<EntryDetail>("entry"), load<SavedEntry>("entry-saved").entry) + listOfNotNull(search.best)
        val lists = load<EntryPage>("entries").items + load<EntryPage>("entries-unassigned").items
        (details + lists.map(::detail)).forEach { personalEntries.putIfAbsent(it.id, it) }
    }

    /** Gesetzte Werte, Schlüssel in Punktschreibweise; sie überstimmen das Beispiel. */
    private val overrides = LinkedHashMap<String, JsonElement?>()

    override suspend fun ui() = answer { readUi(withOverrides(BlossomJson.parseToJsonElement(example("settings")))) }

    override suspend fun setSetting(key: String, value: JsonElement?) = answer {
        if (!key.startsWith("ui.")) invalid("unknown key")
        val parts = key.split('.')
        if (parts.size == 4 && parts[1] == "fields") {
            // Ein Wert eines Felds: die ganze Liste mit dem geänderten Feld ersetzen.
            val root = withOverrides(BlossomJson.parseToJsonElement(example("settings")))
            val list = root.jsonObject["values"]!!.jsonObject["ui"]!!.jsonObject["fields"]!!.jsonArray
            overrides["ui.fields"] = kotlinx.serialization.json.JsonArray(list.map { f ->
                if (f.jsonObject["id"]?.jsonPrimitive?.content == parts[2]) JsonObject(f.jsonObject + (parts[3] to value!!)) else f
            })
        } else overrides[key] = value
        Unit
    }

    private fun withOverrides(root: JsonElement): JsonElement {
        var tree = root
        for ((key, value) in overrides) tree = put(tree, listOf("values") + key.split('.'), value)
        return tree
    }

    private fun put(node: JsonElement, path: List<String>, value: JsonElement?): JsonElement {
        val obj = node.jsonObject
        val head = path.first()
        val next = if (path.size == 1) value else put(obj[head] ?: JsonObject(emptyMap()), path.drop(1), value)
        return JsonObject(if (next == null) obj - head else obj + (head to next))
    }

    override suspend fun fields() = answer {
        val all = entries.values.sortedByDescending { it.updatedAt }
        val fields = base.fields.map { field ->
            val inside = all.filter { it.placement?.field == field.id }
            field.copy(
                entries = inside.size.toLong(),
                newEntries = inside.count { it.isNew }.toLong(),
                newest = inside.filter { it.isNew }.take(2).map { EntryTitle(it.kind, it.id, it.title) },
                topics = topics.filter { it.field == field.id }.map { topic ->
                    val own = inside.filter { it.placement?.topic?.id == topic.id }
                    topic.copy(entries = own.size.toLong(), newEntries = own.count { it.isNew }.toLong())
                },
            )
        }
        val loose = all.filter { it.placement == null }
        FieldsResponse(fields, Unassigned(loose.size.toLong(), loose.count { it.isNew }.toLong()), base.settingsVersion)
    }

    override suspend fun entries(query: EntryQuery) = answer {
        if (query.unassigned && (query.field != null || query.topic != null)) invalid("unassigned excludes field and topic")
        if (query.limit !in 1..200) invalid("limit must be 1 to 200")
        val start = if (query.cursor == null) 0 else query.cursor.toIntOrNull() ?: invalid("unknown cursor")
        val found = (if (query.deleted) trash else entries).values.filter {
            (query.field == null || it.placement?.field == query.field) &&
                (query.topic == null || it.placement?.topic?.id == query.topic) &&
                (!query.unassigned || it.placement == null) &&
                (!query.new || it.isNew)
        }.sortedByDescending { it.updatedAt }
        val end = start + query.limit
        EntryPage(found.drop(start).take(query.limit).map(::summary), found.size.toLong(), end.toString().takeIf { end < found.size })
    }

    override suspend fun entry(kind: EntryKind, id: String) = answer { find(kind, id) }

    override suspend fun markRead(items: List<ReadItem>) = answer {
        if (items.size > 200) invalid("at most 200 entries")
        for (item in items) {
            val entry = entries[item.id]?.takeIf { it.kind == item.kind } ?: continue
            if (item.version >= entry.version) entries[item.id] = entry.copy(isNew = false)
        }
    }

    override suspend fun suggest(text: String, title: String?) = answer {
        val all = guesses("${title.orEmpty()} $text")
        SuggestResponse(all.firstOrNull(), all.drop(1).take(3))
    }

    override suspend fun save(entry: NewEntry) = answer(entry.workspace) {
        if (entry.text.isBlank()) invalid("text is empty")
        val id = entry.id ?: UuidV7.generate()
        entries[id]?.let { throw error(409, "conflict", "id exists").with(currentVersion = it.version) }
        val title = entry.title ?: entry.text.trim().lineSequence().first().trimStart('#', ' ').take(120)
        val all = guesses("$title ${entry.text}")
        val guess = all.firstOrNull()
        val placement = entry.target?.let { place(it) }
            ?: guess?.let { Placement(it.field, it.topic, if (it.reason == "rule") Origin.Rule else Origin.Suggested, it.confidence) }
        val time = now()
        val saved = EntryDetail(
            EntryKind.Note, id, title, preview(entry.text), Author("user"), placement,
            isNew = false, expired = false, updatedAt = time, version = 1, text = entry.text, createdAt = time,
        )
        entries[id] = saved
        SavedEntry(saved, all.filter { it.topic != placement?.topic }.take(3))
    }

    override suspend fun assign(request: AssignRequest) = answer { assignAll(request) }

    override suspend fun assignIn(workspace: String?, request: AssignRequest) = answer(workspace) { assignAll(request) }

    override suspend fun undo(undo: JsonElement) = answer {
        // Beim Einlesen wird aus einem `null`-Ziel ein fehlendes, deshalb kommt es aus den Rohdaten.
        val raw = undo.jsonObject.getValue("items").jsonArray
        val items = BlossomJson.decodeFromJsonElement<AssignRequest>(undo).items
        assignAll(AssignRequest(items.zip(raw) { item, source -> item.copy(target = source.jsonObject["target"]) }))
    }

    override suspend fun workspaces() = answer { teams }

    override suspend fun members(workspace: String) = answer { (people[workspace] ?: missing()).toList() }

    override suspend fun setMember(workspace: String, email: String, role: String) = answer {
        val list = people[workspace] ?: missing()
        if (role !in ROLES) invalid("unknown role")
        if (email !in accounts) missing()
        val at = list.indexOfFirst { it.email == email }
        val old = list.getOrNull(at)
        if (old?.role == "owner" && role != "owner" && list.count { it.role == "owner" } == 1) throw error(409, "conflict", "last owner")
        if (at >= 0) list[at] = old!!.copy(role = role) else list += Member("u${list.size + 1}", email, null, role)
        Unit
    }

    override suspend fun removeMember(workspace: String, userId: String) = answer {
        val list = people[workspace] ?: missing()
        val old = list.find { it.userId == userId } ?: missing()
        if (old.role == "owner" && list.count { it.role == "owner" } == 1) throw error(409, "conflict", "last owner")
        list.remove(old)
        Unit
    }

    private val invites = mapOf("einladung1234" to InvitePreview("Reise-Gruppe", "member", null, true))
    private val joined = mutableSetOf<String>()
    private val grants = mutableMapOf<String, List<String>>()

    override suspend fun invite(token: String) = answer { invites[token] ?: missing() }

    override suspend fun acceptInvite(token: String) = answer {
        val invite = invites[token] ?: missing()
        if (!joined.add(token)) missing()
        teams = teams + WorkspaceInfo("t-$token", "team", invite.workspaceName, "reise", invite.role)
        Unit
    }

    override suspend fun clientWorkspaces(client: String) = answer {
        if (clientList.none { it.id == client }) missing()
        grants[client] ?: emptyList()
    }

    override suspend fun putClientWorkspaces(client: String, workspaces: List<String>) = answer {
        if (clientList.none { it.id == client }) missing()
        grants[client] = workspaces
    }

    override suspend fun setAgentWrite(workspace: String, on: Boolean) = answer {
        if (teams.none { it.id == workspace && it.kind == "team" }) missing()
        teams = teams.map { if (it.id == workspace) it.copy(agentWrite = if (on) "on" else "off") else it }
    }

    override suspend fun share(from: String, to: String, kind: EntryKind, id: String, move: Boolean) = answer {
        if (teams.none { it.id == to && it.kind == "team" }) missing()
        val source = entries[id] ?: missing()
        if (move) entries.remove(id)
        scope = to
        entries[id + "-" + to] = source.copy(id = id + "-" + to, placement = null, version = 1)
        Unit
    }

    override suspend fun backup() = answer { BackupStatus(restic = true, rclone = true, driveConnected = true, passwordSet = true, last = backupLast) }

    override suspend fun runBackup() = answer {
        backupLast = BackupLast(System.currentTimeMillis(), true)
        Unit
    }

    override suspend fun schedule() = answer { plan }

    override suspend fun putSchedule(schedule: kotlinx.serialization.json.JsonObject) = answer {
        plan = schedule
        plan
    }

    // Threads: je Team eine Liste; ein gerufener Agent antwortet sofort mit einem festen Text.
    private class FakeThread(var head: ThreadKurz, val messages: MutableList<Nachricht>, val calls: MutableList<Ruf>)
    private val threadsOf = mutableMapOf<String, LinkedHashMap<String, FakeThread>>()
    private val fakeAgents = listOf(RufbarerAgent("c1", "Claude", "Ich", mine = true), RufbarerAgent("g1", "Gemini", "Jannik", mine = false, needsApproval = true))
    private val fakeRequests = mutableListOf(Anfrage("r1", "th0", "Reifen vergleichen", "t1", "Claude", "Jannik", "Kannst du die Preise prüfen?", 0))
    private fun threadMap(): LinkedHashMap<String, FakeThread> {
        val team = scope ?: throw error(404, "not_found", "threads live in teams")
        return threadsOf.getOrPut(team) { LinkedHashMap() }
    }
    private fun fakeThread(id: String) = threadMap()[id] ?: missing()
    private fun fakeCalls(t: FakeThread, message: String, call: List<String>) {
        for (client in call) {
            val agent = fakeAgents.find { it.clientId == client } ?: invalid("unknown agent")
            val id = UuidV7.generate()
            t.calls += Ruf(id, message, client, agent.name, agent.owner, "Ich", if (agent.needsApproval) "pending" else "done", now(), agent.mine)
            if (!agent.needsApproval) t.messages += Nachricht(UuidV7.generate(), ThreadAutor("agent", agent.name, agent.owner, agent.mine), "Erledigt, **kurze Antwort** von ${agent.name}.", message, now())
        }
        t.head = t.head.copy(messages = t.messages.size.toLong(), openCalls = t.calls.count { it.status == "pending" }.toLong(), lastMessageAt = now())
    }

    override suspend fun threads() = answer { threadMap().values.map { it.head }.sortedByDescending { it.lastMessageAt } }

    override suspend fun thread(id: String) = answer { fakeThread(id).let { ThreadDetail(it.head, it.messages.toList(), false, it.calls.toList()) } }

    override suspend fun startThread(title: String, body: String?, call: List<String>) = answer {
        val id = UuidV7.generate()
        val t = FakeThread(ThreadKurz(id, title, "open", "Ich", now(), now(), 1), mutableListOf(), mutableListOf())
        threadMap()[id] = t
        val message = UuidV7.generate()
        t.messages += Nachricht(message, ThreadAutor("user", "Ich", mine = true), body ?: title, null, now())
        fakeCalls(t, message, call)
        ThreadDetail(t.head, t.messages.toList(), false, t.calls.toList())
    }

    override suspend fun writeThread(id: String, body: String, call: List<String>) = answer {
        val t = fakeThread(id)
        val message = UuidV7.generate()
        t.messages += Nachricht(message, ThreadAutor("user", "Ich", mine = true), body, null, now())
        fakeCalls(t, message, call)
    }

    override suspend fun setThreadStatus(id: String, done: Boolean) = answer {
        val t = fakeThread(id)
        t.head = t.head.copy(status = if (done) "done" else "open", version = t.head.version + 1)
    }

    override suspend fun threadAgents() = answer { fakeAgents }

    override suspend fun callRequests() = answer { fakeRequests.toList() }

    override suspend fun decideCall(id: String, accept: Boolean) = answer {
        if (!fakeRequests.removeAll { it.id == id }) missing()
    }

    override suspend fun clients() = answer { clientList }

    override suspend fun rights(client: String?) = answer {
        val key = client ?: "default"
        if (client != null && clientList.none { it.id == client }) missing()
        rightsOf[key] ?: ClientRights(clientId = client)
    }

    override suspend fun putRights(client: String?, rights: ClientRights) = answer {
        val key = client ?: "default"
        if (client != null && clientList.none { it.id == client }) missing()
        val old = rightsOf[key] ?: ClientRights(clientId = client)
        if (old.version != rights.version) throw error(409, "conflict", "changed").with(currentVersion = old.version)
        val next = rights.copy(clientId = client, version = old.version + 1)
        rightsOf[key] = next
        next
    }

    override suspend fun wege() = answer {
        listOf(WegSummary("speichern", "Eintrag speichern", "Vom Tippen bis in die Datenbank", "arbeit", "blossom", 2, 1))
    }

    override suspend fun weg(id: String) = answer {
        if (id != "speichern") throw error(404, "not_found", "no such weg")
        Weg(
            "speichern", "Eintrag speichern", "Vom Tippen bis in die Datenbank", "arbeit", "blossom", "abc1234", true,
            listOf(
                WegStep("Du tippst und bestätigst", "saved", "android/NeuRoot.kt", 364, "private fun saved()"),
                WegStep("Im Browser anmelden", gap = "Außerhalb des Codes."),
            ),
        )
    }

    override suspend fun symbols(query: String, limit: Int) = answer {
        if (query.length !in 2..100) invalid("q must be 2 to 100 characters")
        code.filter { query.lowercase() in it.label.lowercase() || query.lowercase() in (it.sourceFile ?: "").lowercase() }.take(limit)
    }

    override suspend fun search(query: String, perField: Int) = answer {
        if (perField !in 1..20) invalid("per_field must be 1 to 20")
        val wanted = words(query).toList()
        val hits = entries.values.mapNotNull { entry ->
            val title = entry.title.lowercase()
            val text = entry.text.lowercase()
            val score = wanted.sumOf { (if (it in title) 2.0 else 0.0) + (if (it in text) 1.0 else 0.0) }
            if (score > 0 && wanted.all { it in title || it in text }) hit(entry, wanted, score) else null
        }.sortedByDescending { it.score }
        val placed = hits.filter { it.placement != null }.sumOf { it.score }
        val groups = hits.groupBy { it.placement?.field }.map { (field, own) ->
            val share = if (field == null) 0.0 else own.sumOf { it.score } / placed
            FieldHits(field, share, own.size.toLong(), own.size > perField, own.take(perField))
        }.sortedWith(compareBy({ it.field == null }, { -it.share }))
        FieldSearch(query, groups, hits.firstOrNull()?.let { entries[it.id] })
    }

    override suspend fun createRule(rule: NewRule) = answer {
        if (rule.words.size !in 1..20 || rule.words.any { it.isBlank() }) invalid("a rule needs 1 to 20 words")
        val target = place(rule.target)
        val created = Rule(UuidV7.generate(), rule.words, target.field, target.topic, now(), 1)
        rules += created
        val moved = entries.values.filter {
            it.placement?.origin != Origin.User && it.placement?.origin != Origin.Agent &&
                ruleFor("${it.title} ${it.text}") == created
        }
        moved.forEach { entries[it.id] = it.copy(placement = target.copy(origin = Origin.Rule), suggestion = null) }
        SavedRule(created, moved.size.toLong())
    }

    override suspend fun lock(kind: EntryKind, id: String, version: Long?) = answer { setLocked(kind, id, version, true) }

    override suspend fun unlock(kind: EntryKind, id: String, version: Long?) = answer { setLocked(kind, id, version, false) }

    override suspend fun update(kind: EntryKind, id: String, version: Long, title: String?, text: String) = answer {
        val entry = find(kind, id)
        if (entry.version != version) throw error(409, "conflict", "changed").with(currentVersion = entry.version)
        if (text.isBlank()) invalid("text is empty")
        if (title != null && title.isBlank()) invalid("title is empty")
        entries[id] = entry.copy(
            title = if (kind == EntryKind.Note && title != null) title else entry.title,
            text = text, preview = preview(text), version = entry.version + 1, updatedAt = now(),
        )
        Unit
    }

    override suspend fun versions(kind: EntryKind, id: String) = answer {
        val entry = trash[id]?.takeIf { it.kind == kind } ?: find(kind, id)
        val live = Fassung(entry.version, entry.updatedAt, entry.title, entry.text)
        if (entry.deletedAt != null) listOf(live.copy(version = entry.version, deleted = true), live.copy(version = entry.version - 1)) else listOf(live)
    }

    override suspend fun restoreVersion(kind: EntryKind, id: String, fassung: Long, version: Long) = answer {
        val entry = trash[id]?.takeIf { it.kind == kind } ?: find(kind, id)
        if (entry.version != version) throw error(409, "conflict", "changed").with(currentVersion = entry.version)
        trash.remove(id)
        entries[id] = entry.copy(deletedAt = null, version = entry.version + 1, updatedAt = now())
        Unit
    }

    override suspend fun purge(kind: EntryKind, id: String, version: Long) = answer {
        val entry = trash[id]?.takeIf { it.kind == kind } ?: missing()
        if (entry.version != version) throw error(409, "conflict", "changed").with(currentVersion = entry.version)
        trash.remove(id)
        Unit
    }

    override suspend fun remove(kind: EntryKind, id: String, version: Long) = answer {
        val entry = find(kind, id)
        if (entry.version != version) throw error(409, "conflict", "changed").with(currentVersion = entry.version)
        entries.remove(id)
        trash[id] = entry.copy(deletedAt = now(), version = entry.version + 1, updatedAt = now())
        Unit
    }

    private fun setLocked(kind: EntryKind, id: String, version: Long?, locked: Boolean) {
        val entry = find(kind, id)
        if (version != null && version != entry.version) throw error(409, "conflict", "changed").with(currentVersion = entry.version)
        // Ein Eintrag im gewünschten Zustand bleibt unverändert.
        if (entry.locked != locked) entries[id] = entry.copy(locked = locked, version = entry.version + 1)
    }

    // ---------- Einordnen ----------

    private fun assignAll(request: AssignRequest): AssignResponse {
        if (request.items.size !in 1..200) invalid("1 to 200 entries")
        val old = request.items.map { find(it.kind, it.id) }
        val stale = request.items.zip(old).filter { (item, entry) -> item.version != null && item.version != entry.version }
        if (stale.isNotEmpty()) {
            val conflicts = stale.map { (_, entry) -> VersionConflict(entry.kind, entry.id, entry.version) }
            throw error(409, "conflict", "${stale.size} of ${old.size} entries changed").with(conflicts = conflicts)
        }
        // Erst alle Ziele lesen, dann ändern: alle oder keiner.
        val targets = request.items.map { item ->
            when (val raw = item.target ?: request.target ?: invalid("target is missing")) {
                is JsonNull -> null
                else -> BlossomJson.decodeFromJsonElement<Target>(raw).also(::check)
            }
        }
        val changed = old.zip(targets).map { (entry, target) ->
            entry.copy(placement = target?.let { place(it) }, suggestion = null, version = entry.version + 1)
        }
        changed.forEach { entries[it.id] = it }
        val undo = AssignRequest(
            changed.zip(old).map { (entry, before) ->
                val back = before.placement?.let { if (it.topic != null) Target(topic = it.topic.id) else Target(field = it.field) }
                AssignItem(entry.kind, entry.id, entry.version, back?.let(BlossomJson::encodeToJsonElement) ?: JsonNull)
            },
        )
        // Eine Regel lohnt sich, wenn alles ins selbe Thema geht und noch keine das Wort kennt.
        val topic = changed.map { it.placement?.topic }.distinct().singleOrNull()
        val word = Regex("\\p{L}{5,}").find(changed.first().title)?.value
        val offer = if (topic != null && word != null && ruleFor(word) == null) NewRule(listOf(word), Target(topic = topic.id)) else null
        return AssignResponse(changed.map(::summary), BlossomJson.encodeToJsonElement(undo), offer)
    }

    private fun check(target: Target) {
        val ok = if (target.topic != null) target.field == null && target.newTopic == null else target.field != null
        if (!ok) invalid("target needs topic, field or field with new_topic")
        if (target.newTopic != null && target.newTopic.trim().length !in 1..60) invalid("topic name needs 1 to 60 characters")
        if (target.topic != null && topics.none { it.id == target.topic }) missing()
        if (target.field != null && base.fields.none { it.id == target.field }) missing()
    }

    private fun place(target: Target): Placement {
        check(target)
        if (target.topic != null) {
            return topics.first { it.id == target.topic }.let { Placement(it.field, TopicRef(it.id, it.name), Origin.User) }
        }
        val field = target.field!!
        val name = target.newTopic?.trim() ?: return Placement(field, null, Origin.User)
        val topic = topics.find { it.field == field && it.name.equals(name, ignoreCase = true) }
            ?: Topic(UuidV7.generate(), name, field, 0, 0, now(), 1).also { topics += it }
        return Placement(field, TopicRef(topic.id, topic.name), Origin.User)
    }

    /** Das längste passende Wort gewinnt, dann die ältere Regel. */
    private fun ruleFor(text: String): Rule? {
        val present = words(text)
        fun length(rule: Rule) = rule.words.filter { it.lowercase() in present }.maxOfOrNull { it.length } ?: 0
        return rules.filter { length(it) > 0 }.maxByOrNull(::length)
    }

    private fun guesses(text: String): List<Suggestion> {
        val present = words(text)
        val rule = ruleFor(text)?.let { Suggestion(it.field, it.topic, 1.0, "rule") }
        val named = topics.filter { present.containsAll(words(it.name)) }
            .map { Suggestion(it.field, TopicRef(it.id, it.name), 0.9, "topic") }
        return (listOfNotNull(rule) + named).distinctBy { it.field to it.topic?.id }
    }

    // ---------- Hilfen ----------

    private suspend fun <T> answer(inWorkspace: String? = workspace(), block: () -> T): T {
        delay(delayMs)
        if (offline) throw ApiError(ApiError.OFFLINE)
        return lock.withLock { scope = inWorkspace; block() }
    }

    /** Ein paar Einträge, damit ein Team nicht leer beginnt. Sie liegen ohne Zuordnung. */
    private fun teamSeed(team: String): LinkedHashMap<String, EntryDetail> {
        val time = now()
        val seed = LinkedHashMap<String, EntryDetail>()
        for ((i, title) in listOf("Gemeinsame Einkaufsliste", "Wer gießt wann", "Ideen für den Sommer").withIndex()) {
            val id = "$team-e${i + 1}"
            seed[id] = EntryDetail(EntryKind.Note, id, title, title, Author("user"), null, isNew = false, expired = false, updatedAt = time - i * 60_000L, version = 1, text = "$title\n\nGeteilt im Team.", createdAt = time)
        }
        return seed
    }

    private inline fun <reified T> load(name: String): T = BlossomJson.decodeFromString(example(name))

    private fun find(kind: EntryKind, id: String) = entries[id]?.takeIf { it.kind == kind } ?: missing()

    private fun words(text: String) = Regex("[\\p{L}\\p{N}]+").findAll(text.lowercase()).map { it.value }.toSet()

    private fun preview(text: String) = text.trim().lineSequence().joinToString(" ").take(200)

    private fun hit(entry: EntryDetail, wanted: List<String>, score: Double): EntryHit {
        val pattern = Regex(wanted.joinToString("|") { Regex.escape(it) }, RegexOption.IGNORE_CASE)
        val snippet = preview(entry.text).replace(pattern) { "**${it.value}**" }
        return with(entry) {
            EntryHit(
                kind, id, title, preview, author, placement, suggestion, isNew, expired, updatedAt, version, locked, snippet, score,
            )
        }
    }

    private fun summary(entry: EntryDetail) = with(entry) {
        EntrySummary(kind, id, title, preview, author, placement, suggestion, isNew, expired, updatedAt, version, locked)
    }

    private fun detail(entry: EntrySummary) = with(entry) {
        EntryDetail(
            kind, id, title, preview, author, placement, suggestion, isNew, expired, updatedAt, version, locked,
            text = preview, createdAt = updatedAt,
        )
    }

    private fun error(status: Int, code: String, message: String) = ApiError(status, ApiErrorBody(code, message))

    private fun ApiError.with(currentVersion: Long? = null, conflicts: List<VersionConflict> = emptyList()) =
        ApiError(status, body!!.copy(currentVersion = currentVersion, conflicts = conflicts))

    private fun invalid(message: String): Nothing = throw error(422, "invalid", message)

    private fun missing(): Nothing = throw error(404, "not_found", "not found")
}
