package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import io.ktor.client.HttpClient
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.content.TextContent
import java.io.IOException
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.long
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.JsonElement

/**
 * [NeuApi] über `/api/v1`. [token] liefert ein gültiges Token oder `null` ohne Anmeldung, mit `true`
 * ein frisch erneuertes. [loggedOut] läuft, wenn der Server auch das frische ablehnt.
 */
class HttpApi(
    private val http: HttpClient,
    private val server: () -> String,
    private val token: suspend (refresh: Boolean) -> String?,
    private val loggedOut: suspend () -> Unit,
    /** Der gewählte Team-Workspace (ID); `null` ist der persönliche. Geht als `X-Workspace` an die Inhalts-Endpunkte. */
    private val workspace: () -> String? = { null },
) : NeuApi {
    override suspend fun ui() = readUi(get<JsonElement>("/settings"))

    override suspend fun fields(): FieldsResponse = get("/fields")

    override suspend fun entries(query: EntryQuery): EntryPage = get(
        "/entries",
        "field" to query.field,
        "topic" to query.topic,
        "unassigned" to "true".takeIf { query.unassigned },
        "new" to "true".takeIf { query.new },
        "deleted" to "true".takeIf { query.deleted },
        "limit" to query.limit.toString(),
        "cursor" to query.cursor,
    )

    override suspend fun entry(kind: EntryKind, id: String): EntryDetail =
        get("/entries/${segment(kind)}/$id")

    override suspend fun markRead(items: List<ReadItem>) {
        call(HttpMethod.Post, "/entries/read", BlossomJson.encodeToString(ReadRequest(items)))
    }

    override suspend fun suggest(text: String, title: String?): SuggestResponse =
        post("/entries/suggest", SuggestRequest(text, title))

    // Ein neuer Eintrag trägt seinen Workspace selbst: Er kann in der Warteschlange gelegen haben, während gewechselt wurde.
    override suspend fun save(entry: NewEntry): SavedEntry = post("/entries", entry.copy(workspace = null), entry.workspace)

    override suspend fun assign(request: AssignRequest): AssignResponse = post("/entries/assign", request)

    override suspend fun assignIn(workspace: String?, request: AssignRequest): AssignResponse = post("/entries/assign", request, workspace)

    override suspend fun undo(undo: JsonElement): AssignResponse = post("/entries/assign", undo)

    override suspend fun search(query: String, perField: Int): FieldSearch =
        get("/search/fields", "q" to query, "per_field" to perField.toString())

    override suspend fun workspaces(): List<WorkspaceInfo> = get("/workspaces")

    override suspend fun members(workspace: String): List<Member> = get("/workspaces/$workspace/members")

    override suspend fun setMember(workspace: String, email: String, role: String) {
        call(HttpMethod.Put, "/workspaces/$workspace/members", memberBody(email, role))
    }

    override suspend fun removeMember(workspace: String, userId: String) {
        call(HttpMethod.Delete, "/workspaces/$workspace/members/$userId", null)
    }

    override suspend fun invite(token: String): InvitePreview = get("/invites/$token")

    override suspend fun acceptInvite(token: String) {
        call(HttpMethod.Post, "/invites/$token/accept", "{}")
    }

    override suspend fun clientWorkspaces(client: String): List<String> = get<ClientTeams>("/clients/$client/workspaces").workspaces

    override suspend fun putClientWorkspaces(client: String, workspaces: List<String>) {
        call(HttpMethod.Put, "/clients/$client/workspaces", BlossomJson.encodeToString(ClientTeams(workspaces)))
    }

    override suspend fun setAgentWrite(workspace: String, on: Boolean) {
        call(HttpMethod.Patch, "/workspaces/$workspace", buildJsonObject { put("agent_write", if (on) "on" else "off") }.toString())
    }

    override suspend fun share(from: String, to: String, kind: EntryKind, id: String, move: Boolean) {
        call(HttpMethod.Post, "/workspaces/$from/share", shareBody(to, kind, id, move))
    }

    override suspend fun backup(): BackupStatus = get("/backup")

    override suspend fun runBackup() {
        call(HttpMethod.Post, "/backup/run", "{}")
    }

    override suspend fun schedule(): kotlinx.serialization.json.JsonObject = get("/schedule")

    override suspend fun putSchedule(schedule: kotlinx.serialization.json.JsonObject): kotlinx.serialization.json.JsonObject =
        read(call(HttpMethod.Put, "/schedule", schedule.toString()))

    override suspend fun clients(): List<Client> = get("/clients")

    override suspend fun rights(client: String?): ClientRights = get("/clients/${client ?: "default"}/rights")

    override suspend fun putRights(client: String?, rights: ClientRights): ClientRights =
        read(call(HttpMethod.Put, "/clients/${client ?: "default"}/rights", rightsBody(rights)))

    override suspend fun wege(): List<WegSummary> = get("/wege")

    override suspend fun weg(id: String): Weg = get("/wege/$id")

    override suspend fun symbols(query: String, limit: Int): List<CodeHit> =
        get("/code-graphs/symbols", "q" to query, "limit" to limit.toString())

    override suspend fun createRule(rule: NewRule): SavedRule = post("/rules", rule)

    override suspend fun lock(kind: EntryKind, id: String, version: Long?) {
        call(HttpMethod.Post, "/entries/${segment(kind)}/$id/lock", versionBody(version))
    }

    override suspend fun unlock(kind: EntryKind, id: String, version: Long?) {
        call(HttpMethod.Post, "/entries/${segment(kind)}/$id/unlock", versionBody(version))
    }

    override suspend fun update(kind: EntryKind, id: String, version: Long, title: String?, text: String) {
        val (path, body) = updateRequest(kind, id, version, title, text)
        call(HttpMethod.Patch, path, body)
    }

    override suspend fun setSetting(key: String, value: JsonElement?) {
        call(HttpMethod.Patch, "/settings", settingRequest(key, value))
    }

    override suspend fun versions(kind: EntryKind, id: String): List<Fassung> {
        val list = readList(call(HttpMethod.Get, "/${kindPath(kind)}/$id/revisions", null))
        return list.map { Fassung(it.version, it.ts, it.title, it.text, it.deleted) }
    }

    override suspend fun restoreVersion(kind: EntryKind, id: String, fassung: Long, version: Long) {
        call(HttpMethod.Post, "/${kindPath(kind)}/$id/revisions/$fassung/restore", null, listOf("version" to version.toString()))
    }

    override suspend fun purge(kind: EntryKind, id: String, version: Long) {
        call(HttpMethod.Delete, "/entries/${segment(kind)}/$id", null, listOf("permanent" to "true", "version" to version.toString()))
    }

    override suspend fun threads(): List<ThreadKurz> = get("/threads")

    override suspend fun thread(id: String): ThreadDetail = get("/threads/$id")

    override suspend fun startThread(title: String, body: String?, call: List<String>): ThreadDetail =
        post("/threads", NewThreadRequest(title, body, call))

    override suspend fun writeThread(id: String, body: String, call: List<String>) {
        call(HttpMethod.Post, "/threads/$id/messages", BlossomJson.encodeToString(NewMessageRequest(body, call)))
    }

    override suspend fun setThreadStatus(id: String, done: Boolean) {
        call(HttpMethod.Patch, "/threads/$id", BlossomJson.encodeToString(ThreadStatusRequest(if (done) "done" else "open")))
    }

    override suspend fun threadAgents(): List<RufbarerAgent> = get("/threads/agents")

    override suspend fun callRequests(): List<Anfrage> = get("/agent-calls")

    override suspend fun decideCall(id: String, accept: Boolean) {
        call(HttpMethod.Post, "/agent-calls/$id/${if (accept) "approve" else "deny"}", null)
    }

    private fun kindPath(kind: EntryKind) = if (kind == EntryKind.Note) "notes" else "knowledge"

    override suspend fun remove(kind: EntryKind, id: String, version: Long) {
        call(HttpMethod.Delete, "/${kindPath(kind)}/$id", null, listOf("version" to version.toString()))
    }

    private fun segment(kind: EntryKind) = if (kind == EntryKind.Note) "note" else "knowledge"

    private fun versionBody(version: Long?) = if (version == null) "{}" else "{\"version\":$version}"

    private suspend inline fun <reified T> get(path: String, vararg query: Pair<String, String?>): T =
        read(call(HttpMethod.Get, path, null, query.toList()))

    private suspend inline fun <reified B, reified T> post(path: String, body: B, inWorkspace: String? = workspace()): T =
        read(call(HttpMethod.Post, path, BlossomJson.encodeToString(body), inWorkspace = inWorkspace))

    private inline fun <reified T> read(text: String): T = try {
        BlossomJson.decodeFromString(text)
    } catch (e: SerializationException) {
        throw ApiError(ApiError.UNREADABLE, cause = e)
    }

    private suspend fun call(
        method: HttpMethod,
        path: String,
        json: String?,
        query: List<Pair<String, String?>> = emptyList(),
        inWorkspace: String? = workspace(),
    ): String = try {
        var (status, text) = attempt(method, path, json, query, token(false) ?: throw ApiError(401), inWorkspace)
        if (status == 401) {
            val (again, answer) = attempt(method, path, json, query, token(true) ?: throw ApiError(401), inWorkspace)
            if (again == 401) loggedOut()
            status = again
            text = answer
        }
        if (status !in 200..299) {
            throw ApiError(status, runCatching { BlossomJson.decodeFromString<ApiErrorBody>(text) }.getOrNull())
        }
        text
    } catch (e: IOException) {
        throw ApiError(ApiError.OFFLINE, cause = e)
    }

    private suspend fun attempt(
        method: HttpMethod,
        path: String,
        json: String?,
        query: List<Pair<String, String?>>,
        token: String,
        inWorkspace: String?,
    ): Pair<Int, String> {
        val res = http.request(server() + "/api/v1" + path) {
            this.method = method
            header(HttpHeaders.Authorization, "Bearer $token")
            header(HttpHeaders.Accept, "application/json")
            workspaceHeader(path, inWorkspace)?.let { header("X-Workspace", it) }
            query.forEach { (key, value) -> if (value != null) parameter(key, value) }
            if (json != null) setBody(TextContent(json, ContentType.Application.Json))
        }
        return res.status.value to res.bodyAsText()
    }
}

/** Pfad und Inhalt von `PATCH`: Notizen tragen Titel und `body_md`, Wissen nur `content`. */
internal fun updateRequest(kind: EntryKind, id: String, version: Long, title: String?, text: String): Pair<String, String> {
    val body = buildJsonObject {
        put("version", version)
        if (kind == EntryKind.Note) {
            if (title != null) put("title", title)
            put("body_md", text)
        } else put("content", text)
    }
    return "/${if (kind == EntryKind.Note) "notes" else "knowledge"}/$id" to body.toString()
}

/** Eine Fassung, wie `GET /{notes,knowledge}/{id}/revisions` sie liefert: der Inhalt steht in `snapshot`. */
internal fun readList(text: String): List<Fassung> = try {
    BlossomJson.parseToJsonElement(text).jsonArray.map { item ->
        val row = item.jsonObject
        val snapshot = row.getValue("snapshot").jsonObject
        fun field(name: String) = snapshot[name]?.takeIf { it !is JsonNull }?.jsonPrimitive?.content
        val body = field("body_md") ?: field("content") ?: ""
        Fassung(
            version = row.getValue("version").jsonPrimitive.long,
            ts = row.getValue("ts").jsonPrimitive.long,
            title = field("title") ?: body.lineSequence().first(),
            text = body,
            deleted = snapshot["deleted_at"]?.takeIf { it !is JsonNull } != null,
        )
    }
} catch (e: Exception) {
    when (e) {
        is SerializationException, is NoSuchElementException, is IllegalArgumentException, is IllegalStateException -> throw ApiError(ApiError.UNREADABLE, cause = e)
        else -> throw e
    }
}

/** Inhalt von `PATCH /settings`: ein Wert wird gesetzt, `null` setzt den Schlüssel zurück. */
internal fun settingRequest(key: String, value: JsonElement?): String = buildJsonObject {
    if (value == null) put("reset", kotlinx.serialization.json.JsonArray(listOf(kotlinx.serialization.json.JsonPrimitive(key))))
    else put("set", buildJsonObject { put(key, value) })
}.toString()

/** Pfade, die immer dem Nutzer gehören und keinen Workspace kennen. Alles andere arbeitet im gewählten. */
private val PERSONAL = listOf("/settings", "/workspaces", "/clients", "/invites", "/backup", "/schedule", "/fonts", "/health", "/agent-calls", "/agent-wake")

/** Der Wert für `X-Workspace`, oder `null`, wo er nicht gilt. */
internal fun workspaceHeader(path: String, workspace: String?): String? =
    workspace?.takeIf { w -> PERSONAL.none { path == it || path.startsWith("$it/") } }

internal fun shareBody(to: String, kind: EntryKind, id: String, move: Boolean): String = buildJsonObject {
    put("to", to)
    put("kind", if (kind == EntryKind.Note) "note" else "knowledge")
    put("id", id)
    put("mode", if (move) "move" else "copy")
}.toString()

internal fun memberBody(email: String, role: String): String = buildJsonObject {
    put("email", email)
    put("role", role)
}.toString()

/** Der Rumpf des PUT: nur Version und Rechte, unbekannte Schlüssel lehnt der Server ab. */
internal fun rightsBody(r: ClientRights): String = buildJsonObject {
    put("version", r.version)
    put("read", r.read)
    put("save", r.save)
    put("delete", r.delete)
    put("settings", r.settings)
    put("fields", buildJsonObject {
        for ((workspace, ids) in r.fields) put(workspace, kotlinx.serialization.json.JsonArray(ids.map { kotlinx.serialization.json.JsonPrimitive(it) }))
    })
    put("unassigned", r.unassigned)
}.toString()

/** `HH:MM` als Minuten seit Mitternacht, sonst `null`. */
fun parseClock(text: String): Int? {
    val m = Regex("([01]?\\d|2[0-3]):([0-5]\\d)").matchEntire(text.trim()) ?: return null
    return m.groupValues[1].toInt() * 60 + m.groupValues[2].toInt()
}

fun clockOf(minute: Int): String = "%02d:%02d".format(minute / 60, minute % 60)

/** Der Zeitplan mit geänderter Sicherung und der Ortszeit dieses Geräts ([offsetMin] gegenüber UTC); der Rest bleibt. */
fun scheduleWith(
    schedule: kotlinx.serialization.json.JsonObject,
    offsetMin: Int,
    enabled: Boolean? = null,
    every: String? = null,
    weekday: Int? = null,
    minute: Int? = null,
): kotlinx.serialization.json.JsonObject {
    val slot = schedule["backup"] as? kotlinx.serialization.json.JsonObject ?: kotlinx.serialization.json.JsonObject(emptyMap())
    val next = buildJsonObject {
        for ((k, v) in slot) put(k, v)
        if (enabled != null) put("enabled", enabled)
        if (every != null) put("every", every)
        if (weekday != null) put("weekday", weekday)
        if (minute != null) put("minute", minute)
    }
    return buildJsonObject {
        for ((k, v) in schedule) if (k != "backup" && k != "utc_offset_min") put(k, v)
        put("backup", next)
        put("utc_offset_min", offsetMin)
    }
}
