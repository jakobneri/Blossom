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
    /** Wie [assign], aber im Workspace [workspace] (`null` ist der persönliche), etwa für eine Zuordnung aus der Warteschlange. */
    suspend fun assignIn(workspace: String?, request: AssignRequest): AssignResponse
    /** [undo] ist [AssignResponse.undo], unverändert. */
    suspend fun undo(undo: JsonElement): AssignResponse
    suspend fun search(query: String, perField: Int = 5): FieldSearch
    /** Persönlicher Workspace und Teams des Nutzers. */
    suspend fun workspaces(): List<WorkspaceInfo>
    suspend fun members(workspace: String): List<Member>
    /** Fügt hinzu oder ändert die Rolle; [email] gehört zu einem Konto dieser Instanz (sonst 404). */
    suspend fun setMember(workspace: String, email: String, role: String)
    /** 409, wenn es der letzte Inhaber ist. */
    suspend fun removeMember(workspace: String, userId: String)
    suspend fun invite(token: String): InvitePreview
    suspend fun acceptInvite(token: String)
    /** Teams, in denen die Agent-Verbindung [client] arbeiten darf (IDs); der persönliche Workspace gehört immer dazu. */
    suspend fun clientWorkspaces(client: String): List<String>
    suspend fun putClientWorkspaces(client: String, workspaces: List<String>)
    /** Team-Richtlinie: dürfen Agenten im Team schreiben. */
    suspend fun setAgentWrite(workspace: String, on: Boolean)
    /** Überträgt einen Eintrag als Kopie oder (mit [move]) durch Verschieben vom Workspace [from] in [to]. */
    suspend fun share(from: String, to: String, kind: EntryKind, id: String, move: Boolean)
    /** Threads des gewählten Teams. */
    suspend fun threads(): List<ThreadKurz>
    suspend fun thread(id: String): ThreadDetail
    suspend fun startThread(title: String, body: String?, call: List<String>): ThreadDetail
    suspend fun writeThread(id: String, body: String, call: List<String>)
    suspend fun setThreadStatus(id: String, done: Boolean)
    /** Agenten, die man im gewählten Team rufen kann. */
    suspend fun threadAgents(): List<RufbarerAgent>
    /** Fremde Rufe, die der Nutzer als Besitzer des Agenten bestätigen soll. */
    suspend fun callRequests(): List<Anfrage>
    suspend fun decideCall(id: String, accept: Boolean)
    suspend fun backup(): BackupStatus
    suspend fun runBackup()
    /** Zeitpläne für Sicherung und Update; unbekannte Teile bleiben beim Zurückschreiben erhalten. */
    suspend fun schedule(): kotlinx.serialization.json.JsonObject
    suspend fun putSchedule(schedule: kotlinx.serialization.json.JsonObject): kotlinx.serialization.json.JsonObject
    suspend fun clients(): List<Client>
    /** Rechte eines Agenten; [client] `null` ist die Vorlage für neue Agenten. */
    suspend fun rights(client: String?): ClientRights
    /** Ersetzt alle Rechte; 409, wenn [ClientRights.version] nicht mehr stimmt. */
    suspend fun putRights(client: String?, rights: ClientRights): ClientRights
    /** Symbole und Dateien aus den Code-Graphen; ohne Graph oder Recht eine leere Liste. */
    suspend fun symbols(query: String, limit: Int = 20): List<CodeHit>
    /** Die Abläufe im Code („Wege“). */
    suspend fun wege(): List<WegSummary>
    /** Ein Ablauf mit Zeile, Signatur und Doku je Schritt. */
    suspend fun weg(id: String): Weg
    suspend fun createRule(rule: NewRule): SavedRule
    /** Sperrt oder entsperrt einen Eintrag für Agenten; zählt `version` hoch. Nur der Nutzer darf das. */
    suspend fun lock(kind: EntryKind, id: String, version: Long? = null)
    suspend fun unlock(kind: EntryKind, id: String, version: Long? = null)
    /**
     * Ändert Titel (nur bei Notizen, sonst [title] `null`) und Text gegen [version]. 409 heißt: inzwischen geändert.
     * Danach stimmt die gezeigte Fassung nicht mehr, der Eintrag ist neu zu laden.
     */
    suspend fun update(kind: EntryKind, id: String, version: Long, title: String?, text: String)
    /** Setzt einen Schlüssel der Einstellungen, etwa `ui.filing.mode`; [value] `null` setzt auf den Standard zurück. */
    suspend fun setSetting(key: String, value: JsonElement?)
    /** Frühere Fassungen, neueste zuerst; eine Fassung, in der der Eintrag gelöscht ist, trägt [Fassung.deleted]. */
    suspend fun versions(kind: EntryKind, id: String): List<Fassung>
    /** Setzt den Eintrag auf [fassung] zurück; aus dem Papierkorb heißt das Wiederherstellen. [version] ist der heutige Stand. */
    suspend fun restoreVersion(kind: EntryKind, id: String, fassung: Long, version: Long)
    /** Löscht endgültig, nur aus dem Papierkorb. */
    suspend fun purge(kind: EntryKind, id: String, version: Long)
    /** In den Papierkorb. 409, wenn der Eintrag inzwischen geändert wurde. */
    suspend fun remove(kind: EntryKind, id: String, version: Long)
}

/** Filter für `GET /entries`; [unassigned] gilt nicht zusammen mit [field] oder [topic]. */
data class EntryQuery(
    val field: String? = null,
    val topic: String? = null,
    val unassigned: Boolean = false,
    val new: Boolean = false,
    /** Der Papierkorb. */
    val deleted: Boolean = false,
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
