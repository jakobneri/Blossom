package com.n3ri.blossom.data

import com.n3ri.blossom.auth.AuthManager
import io.ktor.client.HttpClient
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.HttpResponse
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.content.TextContent
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNamingStrategy

@OptIn(ExperimentalSerializationApi::class)
val BlossomJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    encodeDefaults = true
    namingStrategy = JsonNamingStrategy.SnakeCase
}

/** REST-Client für `/api/v1` (Spec §10). Holt das Token vor jeder Anfrage und erneuert es bei 401 einmal. */
class BlossomApi(
    private val http: HttpClient,
    private val settings: Settings,
    private val auth: AuthManager,
) {
    /** Server-Version aus `/health` (öffentlich); null, wenn nicht lesbar. */
    suspend fun serverVersion(): String? = runCatching {
        val res = http.request(settings.server + "/health")
        Regex("\"version\"\\s*:\\s*\"([^\"]+)\"").find(res.bodyAsText())?.groupValues?.get(1)
    }.getOrNull()

    suspend fun folder(path: String): FolderListing = get("/folders/list", "path" to path)
    suspend fun folders(): List<FolderEntry> = get("/folders")
    suspend fun createFolder(path: String) {
        call(HttpMethod.Post, "/folders", BlossomJson.encodeToString(PathReq(path)), emptyList())
    }
    suspend fun moveFolder(from: String, to: String) {
        call(HttpMethod.Post, "/folders/move", BlossomJson.encodeToString(FolderMoveReq(from, to)), emptyList())
    }
    /** Löscht den Ordner samt Inhalt; Notizen landen im Papierkorb. */
    suspend fun deleteFolder(path: String) {
        call(HttpMethod.Delete, "/folders", null, listOf("path" to path, "recursive" to "true"))
    }
    suspend fun moveNotes(ids: List<String>, folder: String) {
        call(HttpMethod.Post, "/notes/move", BlossomJson.encodeToString(NotesMoveReq(ids, folder)), emptyList())
    }
    /** Titel ändern; der Dateiname im Pfad zieht mit. */
    suspend fun renameNote(id: String, title: String, version: Long?): Note =
        send(HttpMethod.Post, "/notes/$id/rename", BlossomJson.encodeToString(RenameReq(title, version)))
    suspend fun note(id: String): Note = get("/notes/$id")
    suspend fun createNote(n: NewNote): Note = send(HttpMethod.Post, "/notes", BlossomJson.encodeToString(n))
    suspend fun updateNote(id: String, p: NotePatch): Note =
        send(HttpMethod.Patch, "/notes/$id", BlossomJson.encodeToString(p))
    suspend fun deleteNote(id: String, version: Long) {
        call(HttpMethod.Delete, "/notes/$id", null, listOf("version" to version.toString()))
    }

    suspend fun notesByTag(tag: String): List<NoteSummary> = get("/notes", "tag" to tag, "limit" to "100")

    suspend fun knowledgeItem(id: String): Knowledge = get("/knowledge/$id")

    suspend fun search(q: String, scope: String): List<SearchHit> =
        get("/search", "q" to q, "scope" to scope, "limit" to "30")

    suspend fun knowledge(offset: Int = 0, limit: Int = 100): List<Knowledge> =
        get("/knowledge", "limit" to limit.toString(), "offset" to offset.toString())

    suspend fun forgetKnowledge(id: String, version: Long) {
        call(HttpMethod.Delete, "/knowledge/$id", null, listOf("version" to version.toString()))
    }

    /** Rohes JSON von `/stats` (die Statistik-Ansicht liest nur Teile davon). */
    suspend fun codeGraphs(): List<CodeGraphSummary> = get("/code-graphs")
    suspend fun codeSymbols(q: String, limit: Int = 20): List<CodeSymbolHit> =
        get("/code-graphs/symbols", "q" to q, "limit" to limit.toString())

    /** Rohes JSON von `/settings` (ADR 0012). */
    suspend fun settingsJson(): String = call(HttpMethod.Get, "/settings", null, emptyList()).bodyAsText()

    suspend fun statsJson(days: Int): String = call(HttpMethod.Get, "/stats", null, listOf("days" to days.toString())).bodyAsText()

    private suspend inline fun <reified T> get(path: String, vararg query: Pair<String, String>): T =
        BlossomJson.decodeFromString(call(HttpMethod.Get, path, null, query.toList()).bodyAsText())

    private suspend inline fun <reified T> send(method: HttpMethod, path: String, json: String): T =
        BlossomJson.decodeFromString(call(method, path, json, emptyList()).bodyAsText())

    private suspend fun call(
        method: HttpMethod,
        path: String,
        json: String?,
        query: List<Pair<String, String>>,
    ): HttpResponse {
        var res = attempt(method, path, json, query, auth.accessToken() ?: throw NotLoggedInException())
        if (res.status.value == 401) {
            val fresh = auth.accessToken(forceRefresh = true) ?: throw NotLoggedInException()
            res = attempt(method, path, json, query, fresh)
            if (res.status.value == 401) {
                auth.logout(revoke = false)
                throw NotLoggedInException()
            }
        }
        if (res.status.value >= 400) {
            val err = runCatching { BlossomJson.decodeFromString<ErrorBody>(res.bodyAsText()) }.getOrNull()
            throw ApiException(
                res.status.value,
                err?.error ?: "http_${res.status.value}",
                err?.message?.ifBlank { null } ?: "Fehler ${res.status.value}",
                err?.currentVersion,
            )
        }
        return res
    }

    private suspend fun attempt(
        method: HttpMethod,
        path: String,
        json: String?,
        query: List<Pair<String, String>>,
        token: String,
    ): HttpResponse = http.request(settings.server + "/api/v1" + path) {
        this.method = method
        header(HttpHeaders.Authorization, "Bearer $token")
        header(HttpHeaders.Accept, "application/json")
        query.forEach { (k, v) -> parameter(k, v) }
        if (json != null) setBody(TextContent(json, ContentType.Application.Json))
    }
}
