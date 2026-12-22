package com.n3ri.blossom.neu

import kotlinx.serialization.json.JsonElement

/**
 * Zugang zu den Daten der neuen Oberfläche, siehe docs/neu/vertrag.md. Fehler kommen immer als
 * [ApiError]. Dahinter steht [HttpApi] oder zum Entwickeln die `FakeApi`.
 */
interface NeuApi {
    /** Aussehen und Verhalten aus den Einstellungen, Fehlendes mit Standardwerten gefüllt. */
    suspend fun ui(): UiConfig
    suspend fun fields(): FieldsResponse
    suspend fun entries(query: EntryQuery = EntryQuery()): EntryPage
    /** Markiert nichts als gelesen, darf also vorab geladen werden. */
    suspend fun entry(kind: EntryKind, id: String): EntryDetail
    /** Aufrufen, sobald der Text zu sehen ist. */
    suspend fun markRead(items: List<ReadItem>)
    /** Ziel für einen Text, ohne zu speichern. */
    suspend fun suggest(text: String, title: String? = null): SuggestResponse
    /** Mit fester [NewEntry.id] senden: 409 heißt dann „schon angekommen“. */
    suspend fun save(entry: NewEntry): SavedEntry
    /** Alle oder keiner. */
    suspend fun assign(request: AssignRequest): AssignResponse
    /** [undo] ist [AssignResponse.undo], unverändert. */
    suspend fun undo(undo: JsonElement): AssignResponse
    suspend fun search(query: String, perField: Int = 5): FieldSearch
    suspend fun createRule(rule: NewRule): SavedRule
}

/** Filter für `GET /entries`; [unassigned] gilt nicht zusammen mit [field] oder [topic]. */
data class EntryQuery(
    val field: String? = null,
    val topic: String? = null,
    val unassigned: Boolean = false,
    val new: Boolean = false,
    val limit: Int = 50,
    val cursor: String? = null,
)

/** [status] ist der HTTP-Status oder [OFFLINE] oder [UNREADABLE]. [body] fehlt, wenn der Server keinen schickt. */
class ApiError(val status: Int, val body: ApiErrorBody? = null, cause: Throwable? = null) :
    Exception(body?.message ?: "HTTP $status", cause) {
    val code get() = body?.error

    companion object {
        /** Server nicht erreichbar. */
        const val OFFLINE = 0
        /** Antwort nicht lesbar, etwa die Fehlerseite eines Proxys. */
        const val UNREADABLE = -1
    }
}
