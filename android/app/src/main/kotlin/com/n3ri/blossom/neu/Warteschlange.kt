package com.n3ri.blossom.neu

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.n3ri.blossom.container
import com.n3ri.blossom.data.BlossomJson
import java.io.File
import java.util.concurrent.TimeUnit
import kotlinx.serialization.builtins.ListSerializer

/**
 * Einträge, die ohne Netz gespeichert wurden. Eine Datei mit der Liste, die ID steht von Anfang an fest:
 * Sendet [save] zweimal, antwortet der Server beim zweiten Mal mit 409 und der Eintrag zählt als angekommen.
 */
class Warteschlange(private val file: File) {
    private val lock = Any()

    fun all(): List<NewEntry> = synchronized(lock) { read() }

    fun add(entry: NewEntry) = synchronized(lock) {
        require(entry.id != null) { "Ein Eintrag in der Warteschlange braucht seine ID." }
        write(read().filter { it.id != entry.id } + entry)
    }

    fun size() = all().size

    fun remove(id: String) = synchronized(lock) { write(read().filter { it.id != id }) }

    private fun read(): List<NewEntry> =
        if (!file.exists()) emptyList()
        else runCatching { BlossomJson.decodeFromString(ListSerializer(NewEntry.serializer()), file.readText()) }.getOrDefault(emptyList())

    private fun write(list: List<NewEntry>) {
        if (list.isEmpty()) { file.delete(); return }
        val tmp = File(file.parentFile, file.name + ".tmp")
        tmp.writeText(BlossomJson.encodeToString(ListSerializer(NewEntry.serializer()), list))
        check(tmp.renameTo(file)) { "Warteschlange nicht geschrieben" }
    }

    companion object {
        fun of(context: Context) = Warteschlange(File(context.applicationContext.filesDir, "neu-warteschlange.json"))

        private const val WORK = "neu-warteschlange"

        fun schedule(context: Context) {
            val request = OneTimeWorkRequestBuilder<WarteschlangeWorker>()
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
                .build()
            WorkManager.getInstance(context.applicationContext).enqueueUniqueWork(WORK, ExistingWorkPolicy.REPLACE, request)
        }
    }
}

/** Eine Zuordnung, die ohne Netz gewählt wurde. [id] ist nur der Name in der Liste. */
@kotlinx.serialization.Serializable
data class QueuedMove(val id: String, val request: AssignRequest, val workspace: String? = null)

/**
 * Zuordnungen und Verschiebungen ohne Netz, in der Reihenfolge der Wahl. Die Einträge behalten ihr Feld, bis die
 * Zuordnung ankommt; nichts geht verloren. Bearbeitet wurde ein Eintrag inzwischen anderswo, lehnt der Server mit
 * 409 ab (Version), dann gilt die neuere Änderung.
 */
class Verschiebungen(private val file: File) {
    private val lock = Any()
    private val droppedFile = File(file.parentFile, file.name + ".verworfen")

    /** Zählt eine Zuordnung, die der Server abgelehnt hat und die darum nicht galt. */
    fun noteDropped() = synchronized(lock) { droppedFile.writeText((dropped() + 1).toString()) }

    private fun dropped() = if (droppedFile.exists()) droppedFile.readText().trim().toIntOrNull() ?: 0 else 0

    /** Wie viele Zuordnungen seit dem letzten Aufruf nicht mehr galten; setzt den Zähler zurück. */
    fun takeDropped(): Int = synchronized(lock) { dropped().also { droppedFile.delete() } }

    fun all(): List<QueuedMove> = synchronized(lock) { read() }

    fun add(move: QueuedMove) = synchronized(lock) { write(read().filter { it.id != move.id } + move) }

    fun size() = all().size

    fun remove(id: String) = synchronized(lock) { write(read().filter { it.id != id }) }

    private fun read(): List<QueuedMove> =
        if (!file.exists()) emptyList()
        else runCatching { BlossomJson.decodeFromString(ListSerializer(QueuedMove.serializer()), file.readText()) }.getOrDefault(emptyList())

    private fun write(list: List<QueuedMove>) {
        if (list.isEmpty()) { file.delete(); return }
        val tmp = File(file.parentFile, file.name + ".tmp")
        tmp.writeText(BlossomJson.encodeToString(ListSerializer(QueuedMove.serializer()), list))
        check(tmp.renameTo(file)) { "Verschiebungen nicht geschrieben" }
    }

    companion object {
        fun of(context: Context) = Verschiebungen(File(context.applicationContext.filesDir, "neu-verschiebungen.json"))
    }
}

/** Was noch auf das Netz wartet: neue Einträge und Zuordnungen. */
fun waitingCount(context: Context): Int = Warteschlange.of(context).size() + Verschiebungen.of(context).size()

/** Was [flush] erreicht hat. */
enum class Flush {
    /** Alles gesendet, oder was bleibt, wartet auf den Nutzer. */
    Done,
    /** Später noch einmal versuchen: kein Netz oder Fehler im Server. */
    Retry,
    /** Nicht angemeldet; nach der Anmeldung wird erneut angestoßen. */
    SignedOut,
}

/**
 * Sendet die Einträge der Reihe nach. Ein Eintrag geht nie verloren: Lehnt der Server ihn ab, weil das Ziel
 * fehlt, kommt er ohne Ziel an, sonst bleibt er liegen und wird gemeldet ([Warteschlange.size]).
 */
suspend fun flush(queue: Warteschlange, save: suspend (NewEntry) -> Unit): Flush {
    for (entry in queue.all()) {
        val id = entry.id ?: continue
        try {
            try {
                save(entry)
            } catch (e: ApiError) {
                // Das Ziel gibt es nicht mehr, etwa ein inzwischen gelöschtes Thema: ohne Ziel ablegen.
                if (entry.target == null || !isRejected(e)) throw e
                save(entry.copy(target = null))
            }
            queue.remove(id)
        } catch (e: ApiError) {
            when {
                e.status == 409 -> queue.remove(id) // schon angekommen
                e.status == 401 -> return Flush.SignedOut
                e.status == ApiError.OFFLINE || e.status == ApiError.UNREADABLE || e.status >= 500 || e.status == 408 || e.status == 429 -> return Flush.Retry
                // Abgelehnt, und es hilft kein zweiter Versuch: liegen lassen, die Leiste meldet es.
                else -> Unit
            }
        }
    }
    return Flush.Done
}

/**
 * Sendet die Zuordnungen der Reihe nach. Eine, die der Server ablehnt (Ziel gelöscht, Eintrag inzwischen geändert
 * oder verschoben), fällt weg: Der Eintrag liegt dann weiter, wo er ist, und es geht nichts verloren.
 */
suspend fun flushMoves(queue: Verschiebungen, assign: suspend (QueuedMove) -> Unit): Flush {
    for (move in queue.all()) {
        try {
            assign(move)
            queue.remove(move.id)
        } catch (e: ApiError) {
            when {
                e.status == 401 -> return Flush.SignedOut
                e.status == ApiError.OFFLINE || e.status == ApiError.UNREADABLE || e.status >= 500 || e.status == 408 || e.status == 429 -> return Flush.Retry
                else -> { queue.remove(move.id); queue.noteDropped() }
            }
        }
    }
    return Flush.Done
}

private fun isRejected(e: ApiError) = e.status in 400..499 && e.status !in setOf(401, 408, 409, 429)

/** Sendet die Warteschlange, sobald Netz da ist. */
class WarteschlangeWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val api = applicationContext.container.neuApi
        val entries = flush(Warteschlange.of(applicationContext)) { api.save(it) }
        val moves = if (entries == Flush.SignedOut) entries else flushMoves(Verschiebungen.of(applicationContext)) { api.assignIn(it.workspace, it.request) }
        return when {
            entries == Flush.SignedOut || moves == Flush.SignedOut -> Result.failure()
            entries == Flush.Retry || moves == Flush.Retry -> Result.retry()
            else -> Result.success()
        }
    }
}
