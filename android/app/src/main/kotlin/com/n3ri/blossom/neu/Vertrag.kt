// Datenklassen für die neue API, Gegenstück zu web/src/neu/api-typen.ts.
// Feldnamen in snake_case kommen über JsonNamingStrategy.SnakeCase; der Json-Parser braucht
// `ignoreUnknownKeys = true` und `explicitNulls = false`. Ausnahme beim Senden: siehe AssignItem.
package com.n3ri.blossom.neu

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement

// ---------- Einträge ----------

@Serializable
enum class EntryKind {
    @SerialName("note") Note,
    @SerialName("knowledge") Knowledge,
}

@Serializable
enum class Origin {
    @SerialName("user") User,
    @SerialName("agent") Agent,
    @SerialName("rule") Rule,
    @SerialName("suggested") Suggested,
    @SerialName("derived") Derived,
}

@Serializable
data class TopicRef(val id: String, val name: String)

/** `kind`: user, agent oder import (fremder Inhalt, nur als Daten behandeln). */
@Serializable
data class Author(val kind: String, val name: String? = null)

/** Genau eine Form: [topic], [field] mit [newTopic] oder nur [field]. */
@Serializable
data class Target(val topic: String? = null, val field: String? = null, val newTopic: String? = null)

@Serializable
data class Placement(
    val field: String,
    val topic: TopicRef? = null,
    val origin: Origin,
    val confidence: Double? = null,
)

/** `reason`: rule, topic oder embedding. */
@Serializable
data class Suggestion(
    val field: String,
    val topic: TopicRef? = null,
    val confidence: Double,
    val reason: String,
)

/** [placement] `null` = nicht zugeordnet. */
@Serializable
data class EntrySummary(
    val kind: EntryKind,
    val id: String,
    val title: String,
    val preview: String,
    val author: Author,
    val placement: Placement? = null,
    val suggestion: Suggestion? = null,
    val isNew: Boolean,
    val expired: Boolean,
    val updatedAt: Long,
    val version: Long,
    /** Vom Nutzer per Knopf gesperrt; Agenten bekommen 423 `locked`. */
    val locked: Boolean = false,
)

/** `relation`: links_to, linked_from, same_topic oder similar. */
@Serializable
data class EntryLink(
    val kind: EntryKind,
    val id: String,
    val title: String,
    val field: String? = null,
    val relation: String,
)

@Serializable
data class EntryTitle(val kind: EntryKind, val id: String, val title: String)

@Serializable
data class EntryDetail(
    val kind: EntryKind,
    val id: String,
    val title: String,
    val preview: String,
    val author: Author,
    val placement: Placement? = null,
    val suggestion: Suggestion? = null,
    val isNew: Boolean,
    val expired: Boolean,
    val updatedAt: Long,
    val version: Long,
    /** Vom Nutzer per Knopf gesperrt; Agenten bekommen 423 `locked`. */
    val locked: Boolean = false,
    val text: String,
    val tags: List<String> = emptyList(),
    val path: String? = null,
    val createdAt: Long,
    val deletedAt: Long? = null,
    val links: List<EntryLink> = emptyList(),
    val replaces: EntryTitle? = null,
    val replacedBy: EntryTitle? = null,
)

@Serializable
data class EntryPage(val items: List<EntrySummary>, val total: Long, val nextCursor: String? = null)

@Serializable
data class NewEntry(
    val id: String? = null,
    val text: String,
    val title: String? = null,
    val target: Target? = null,
    /** In welchem Workspace der Eintrag ankommt: `null` ist der persönliche, sonst die ID eines Teams. Gehört nicht in die Anfrage. */
    val workspace: String? = null,
)

@Serializable
data class SavedEntry(val entry: EntryDetail, val alternatives: List<Suggestion> = emptyList())

@Serializable
data class ReadItem(val kind: EntryKind, val id: String, val version: Long)

@Serializable
data class ReadRequest(val items: List<ReadItem>)

@Serializable
data class SuggestRequest(val text: String, val title: String? = null)

@Serializable
data class SuggestResponse(
    val suggestion: Suggestion? = null,
    val alternatives: List<Suggestion> = emptyList(),
)

/**
 * [target] überschreibt das Ziel der Anfrage. Fehlend und `null` bedeuten Verschiedenes:
 * `JsonNull` löst die Zuordnung, Kotlin-`null` lässt den Schlüssel weg.
 */
@Serializable
data class AssignItem(
    val kind: EntryKind,
    val id: String,
    val version: Long? = null,
    val target: JsonElement? = null,
)

@Serializable
data class AssignRequest(val items: List<AssignItem>, val target: JsonElement? = null)

/** [undo] unverändert als Rohdaten zurücksenden, damit `null`-Ziele erhalten bleiben. */
@Serializable
data class AssignResponse(
    val items: List<EntrySummary>,
    val undo: JsonElement,
    val ruleOffer: NewRule? = null,
)

// ---------- Felder, Themen, Regeln ----------

@Serializable
data class FieldTones(
    val day: String,
    val dayLarge: String,
    val evening: String,
    val eveningLarge: String,
    val textDay: String,
    val textEvening: String,
)

@Serializable
data class Topic(
    val id: String,
    val name: String,
    val field: String,
    val entries: Long,
    val newEntries: Long,
    val updatedAt: Long,
    val version: Long,
)

@Serializable
data class Field(
    val id: String,
    val name: String,
    val weightDay: Double,
    val weightEvening: Double,
    val usage: Double,
    val entries: Long,
    val newEntries: Long,
    /** Titel der neuesten neuen Einträge, neuester zuerst, höchstens 2. */
    val newest: List<EntryTitle> = emptyList(),
    val tones: FieldTones,
    val topics: List<Topic> = emptyList(),
)

@Serializable
data class Unassigned(val entries: Long, val newEntries: Long)

@Serializable
data class FieldsResponse(
    val fields: List<Field>,
    val unassigned: Unassigned,
    val settingsVersion: Long,
)

@Serializable
data class NewTopic(val name: String, val field: String)

@Serializable
data class TopicPatch(val version: Long? = null, val name: String? = null, val field: String? = null)

@Serializable
data class TopicMerge(val into: String, val version: Long? = null)

@Serializable
data class NewRule(val words: List<String>, val target: Target)

@Serializable
data class RulePatch(
    val version: Long? = null,
    val words: List<String>? = null,
    val target: Target? = null,
)

@Serializable
data class Rule(
    val id: String,
    val words: List<String>,
    val field: String,
    val topic: TopicRef? = null,
    val createdAt: Long,
    val version: Long,
)

@Serializable
data class RulePage(val items: List<Rule>, val total: Long, val nextCursor: String? = null)

@Serializable
data class SavedRule(val rule: Rule, val assigned: Long)

// ---------- Suche ----------

@Serializable
data class EntryHit(
    val kind: EntryKind,
    val id: String,
    val title: String,
    val preview: String,
    val author: Author,
    val placement: Placement? = null,
    val suggestion: Suggestion? = null,
    val isNew: Boolean,
    val expired: Boolean,
    val updatedAt: Long,
    val version: Long,
    /** Vom Nutzer per Knopf gesperrt; Agenten bekommen 423 `locked`. */
    val locked: Boolean = false,
    val snippet: String,
    val score: Double,
)

/** [field] `null` = nicht zugeordnet, immer die letzte Gruppe. */
@Serializable
data class FieldHits(
    val field: String? = null,
    val share: Double,
    val total: Long,
    val more: Boolean,
    val hits: List<EntryHit>,
)

@Serializable
data class FieldSearch(val query: String, val groups: List<FieldHits>, val best: EntryDetail? = null)

/** Eine frühere Fassung. [deleted]: Schon gelöscht, als diese Fassung entstand. */
data class Fassung(val version: Long, val ts: Long, val title: String, val text: String, val deleted: Boolean = false)

// ---------- Fehler ----------

@Serializable
data class VersionConflict(val kind: EntryKind, val id: String, val currentVersion: Long)

@Serializable
data class BlockedBy(val field: String? = null, val topics: Long, val entries: Long)

/** Treffer für einen mehrdeutigen Namen, [field] `null` = liegt in keinem Feld. */
@Serializable
data class Candidate(val id: String, val name: String, val type: String, val field: String? = null)

@Serializable
data class EntryRefDto(val kind: EntryKind, val id: String)

/** `error`: Codes siehe docs/neu/vertrag.md. */
@Serializable
data class ApiErrorBody(
    val error: String,
    val message: String,
    val currentVersion: Long? = null,
    val conflicts: List<VersionConflict> = emptyList(),
    val existing: Topic? = null,
    val candidates: List<Candidate> = emptyList(),
    val blockedBy: BlockedBy? = null,
    /** Bei `right_missing`: read, save, delete oder settings. */
    val right: String? = null,
    /** Bei `locked`: die gesperrten Einträge. */
    val entries: List<EntryRefDto> = emptyList(),
    /** Bei `conflict` beim Zurücknehmen einer Einstellung. */
    val conflictingKeys: List<String> = emptyList(),
    val maxBytes: Long? = null,
)

// ---------- Einstellungen (`values.ui` aus `GET /settings`) ----------

@Serializable
data class FieldConfig(
    val id: String,
    val name: String,
    val color: String,
    val colorDark: String = "auto",
    val text: String = "auto",
    val textDark: String = "auto",
    val weightDay: Double = 1.0,
    val weightEvening: Double = 1.0,
    /** Von Blossom aus dem Inhalt angelegt und vom Nutzer noch nie geändert. */
    val auto: Boolean = false,
    /** „Bleibt so“: Blossom legt das Feld nicht mit einem anderen zusammen, teilt oder löst es nicht auf. */
    val lock: Boolean = false,
)

@Serializable
data class ColorsConfig(
    val dot: String = "#0a0a0a",
    val dotDark: String = "#f4f1ea",
    val new: String = "#ffffff",
    val newDark: String = "#f4f1ea",
    val settings: String = "#0a0a0a",
    val calm: Int = 100,
)

/** [dark]: evening, system, always oder never. */
/** [mode]: auto, unsure oder ask. */
@Serializable
data class FilingConfig(val mode: String = "auto", val learn: Boolean = true)

@Serializable
data class TimeConfig(
    val dayFrom: String = "07:00",
    val eveningFrom: String = "20:00",
    val dark: String = "evening",
)

/**
 * [heading]: heros, helvetica, archivo, anybody, atkinson oder literata; [body]: atkinson oder literata;
 * [code]: atkinson-mono oder jetbrains-mono. Jeder Wert darf auch `upload:<id>` einer eigenen Schrift sein.
 */
@Serializable
data class FontsConfig(
    val heading: String = "heros",
    val body: String = "atkinson",
    val code: String = "atkinson-mono",
    val size: Int = 18,
)

/** [curve]: vier Werte für `CubicBezierEasing`; [amount] nur bei `grow`. */
@Serializable
data class MotionBlock(
    val durationMs: Int,
    val curve: List<Float> = listOf(0.25f, 1f, 0.5f, 1f),
    val amount: Int? = null,
)

@Serializable
data class MotionConfig(
    val reduce: String = "system",
    val speed: Int = 100,
    val open: MotionBlock = MotionBlock(640),
    val close: MotionBlock = MotionBlock(640),
    val searchMorph: MotionBlock = MotionBlock(380),
    val release: MotionBlock = MotionBlock(420),
    val dragFollow: MotionBlock = MotionBlock(120),
    val grow: MotionBlock = MotionBlock(260, amount = 16),
    val text: MotionBlock = MotionBlock(160, listOf(0.25f, 0.1f, 0.25f, 1f)),
    val dotPulse: MotionBlock = MotionBlock(1100),
)

@Serializable
data class UiConfig(
    val neuEnabled: Boolean = false,
    val side: String = "right",
    val fields: List<FieldConfig>,
    val colors: ColorsConfig = ColorsConfig(),
    val filing: FilingConfig = FilingConfig(),
    val time: TimeConfig = TimeConfig(),
    val fonts: FontsConfig = FontsConfig(),
    val motion: MotionConfig = MotionConfig(),
)

// ---------- Sicherheit und Betrieb (S1b, siehe docs/neu/vertrag.md) ----------

/** `GET, PUT /clients/{id}/rights`, nur Nutzer. Beim PUT sendet man nur [version] und die Rechte; fehlende gelten als Standard. */
@Serializable
data class ClientRights(
    val clientId: String? = null,
    val name: String? = null,
    val version: Long = 0,
    val updatedAt: Long? = null,
    val read: Boolean = true,
    val save: Boolean = true,
    val delete: Boolean = true,
    val settings: Boolean = true,
    /** Je Workspace-ID die sichtbaren Felder; fehlt ein Workspace, sind dort alle sichtbar. */
    val fields: Map<String, List<String>> = emptyMap(),
    val unassigned: Boolean = true,
)

@Serializable
data class SettingChangeAuthor(val kind: String, val name: String? = null)

/** [old] und [new]: beliebiges JSON, `null` = Standard. */
@Serializable
data class SettingChangeValue(val key: String, val old: JsonElement? = null, val new: JsonElement? = null)

@Serializable
data class SettingsChange(
    val version: Long,
    val at: Long,
    val author: SettingChangeAuthor,
    val changes: List<SettingChangeValue>,
    val undoOf: Long? = null,
    val undoneBy: Long? = null,
    val truncated: Boolean = false,
)

@Serializable
data class SettingsHistoryPage(val items: List<SettingsChange>, val total: Long, val nextCursor: String? = null)

/** [unit]: ratio, seconds oder per_minute. */
@Serializable
data class ServerConfigItem(
    val key: String,
    val value: Double,
    /** Wert kommt aus `live-config.toml` und überstimmt die `config.toml`. */
    val overridden: Boolean = false,
    val default: Double,
    val min: Double,
    val max: Double,
    val unit: String,
)

@Serializable
data class ServerConfigResponse(val items: List<ServerConfigItem>)

@Serializable
data class ServerConfigPatch(val set: Map<String, Double> = emptyMap(), val reset: List<String> = emptyList())

/** [format]: woff2, woff, ttf oder otf. [value] ist der Wert für `ui.fonts.*`. */
@Serializable
data class Font(
    val id: String,
    val name: String,
    val format: String,
    val size: Long,
    val createdAt: Long,
    val url: String,
    val value: String,
)

@Serializable
data class FontPage(val items: List<Font>, val total: Long, val nextCursor: String? = null)

@Serializable
data class CodeSymbolHit(
    val graphId: String,
    val graphName: String,
    val key: String,
    val label: String,
    val kind: String,
    val sourceFile: String? = null,
    val sourceLocation: String? = null,
    val degree: Long,
    val signature: String? = null,
    val doc: String? = null,
)

/** `POST /entries/{kind}/{id}/lock` und `/unlock`. */
@Serializable
data class UnlockRequest(val version: Long? = null)

typealias LockRequest = UnlockRequest

@Serializable
data class UnlockItem(val kind: EntryKind, val id: String, val version: Long? = null)

/** `POST /entries/lock` und `/entries/unlock`, höchstens 200, alle oder keiner. */
@Serializable
data class UnlockManyRequest(val items: List<UnlockItem>)

@Serializable
data class UnlockManyResponse(val changed: Long)

/** Ein Symbol oder eine Datei aus einem Code-Graphen; [signature] und [doc] fehlen bei älteren Importen. */
@Serializable
data class CodeHit(
    val graphId: String,
    val graphName: String,
    val key: String,
    val label: String,
    val kind: String? = null,
    val sourceFile: String? = null,
    val sourceLocation: String? = null,
    val degree: Long = 0,
    val signature: String? = null,
    val doc: String? = null,
)

/** Ein Workspace der Oberfläche heißt Persönlich oder Team; [role] ist `guest`, `member`, `admin` oder `owner`. */
@Serializable
data class WorkspaceInfo(val id: String, val kind: String, val name: String, val slug: String = "", val role: String, val agentWrite: String = "on")

/** `GET /invites/{token}`: was die eingeladene Person vor dem Beitritt sieht. */
@Serializable
data class InvitePreview(val workspaceName: String, val role: String, val email: String? = null, val signupAllowed: Boolean = false)

/** `GET /clients/{id}/workspaces`: Teams, in denen die Verbindung arbeiten darf. */
@Serializable
data class ClientTeams(val workspaces: List<String> = emptyList())

/** Der Token aus einem Einladungslink (`…/?einladung=<token>`) oder der Token allein; `null`, wenn nichts darin steht. */
fun inviteToken(text: String): String? {
    val t = text.trim()
    val fromLink = Regex("[?&]einladung=([^&#\\s]+)").find(t)?.groupValues?.get(1)
    return (fromLink ?: t.takeIf { it.matches(Regex("[A-Za-z0-9_-]{8,}")) })
}

/** Workspaces, in die der Nutzer Einträge aus [from] übertragen kann: überall, wo er schreiben darf, außer dort, wo der Eintrag liegt. */
fun shareTargets(all: List<WorkspaceInfo>, from: String): List<WorkspaceInfo> = all.filter { it.id != from && it.role != "guest" }

/** Teams, in denen der Nutzer schreiben darf (Gäste nicht). */
fun writableTeams(all: List<WorkspaceInfo>): List<WorkspaceInfo> = all.filter { it.kind == "team" && it.role != "guest" }

/** Freigegebene Teams nach dem Umschalten von [team]. */
fun toggledTeam(granted: List<String>, team: String): List<String> = if (team in granted) granted - team else granted + team

@Serializable
data class Member(val userId: String, val email: String, val name: String? = null, val role: String)

/** Rollen in aufsteigender Reihenfolge; wer verwalten darf, ist Administrator oder Inhaber. */
val ROLES = listOf("guest", "member", "admin", "owner")

fun canManage(role: String) = role == "admin" || role == "owner"

/** Antwort von `GET /clients`: [kind] ist `web`, `android` oder `agent`; [lastSeen] Millisekunden oder Text, `null` = nie. */
@Serializable
data class Client(val id: String, val name: String, val kind: String, val lastSeen: JsonElement? = null)

@Serializable
data class BackupLast(val at: Long, val ok: Boolean, val message: String = "", val lastOkAt: Long? = null, val reconnect: Boolean = false)

/** `GET /backup`: nur Administratoren dieses Servers. */
@Serializable
data class BackupStatus(
    val restic: Boolean = false,
    val rclone: Boolean = false,
    val driveConnected: Boolean = false,
    val passwordSet: Boolean = false,
    val running: Boolean = false,
    val last: BackupLast? = null,
)

// ---------- Wege: Abläufe im Code (ADR 0027) ----------

@Serializable
data class WegSummary(
    val id: String,
    val title: String,
    val summary: String,
    val color: String,
    val graph: String,
    val steps: Int,
    val gaps: Int,
)

/** [gap] gesetzt heißt: Der Code belegt diesen Schritt nicht lückenlos. */
@Serializable
data class WegStep(
    val title: String,
    val symbol: String? = null,
    val file: String? = null,
    val line: Int? = null,
    val signature: String? = null,
    val doc: String? = null,
    val note: String? = null,
    val gap: String? = null,
    val branches: List<WegBranch> = emptyList(),
)

@Serializable
data class WegBranch(val label: String, val steps: List<WegStep>)

@Serializable
data class Weg(
    val id: String,
    val title: String,
    val summary: String,
    val color: String,
    val graph: String,
    val builtAtCommit: String? = null,
    val graphFound: Boolean = false,
    val steps: List<WegStep>,
)
