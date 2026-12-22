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

/** Sendet die Warteschlange, sobald Netz da ist. Was der Server ablehnt, bleibt nicht liegen. */
class WarteschlangeWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val queue = Warteschlange.of(applicationContext)
        val api = applicationContext.container.neuApi
        for (entry in queue.all()) {
            try {
                api.save(entry)
                queue.remove(entry.id!!)
            } catch (e: ApiError) {
                when {
                    e.status == 409 -> queue.remove(entry.id!!)
                    e.status == 401 -> return Result.failure() // nach der Anmeldung erneut angestoßen
                    e.status == ApiError.OFFLINE || e.status >= 500 || e.status == 408 || e.status == 429 -> return Result.retry()
                    else -> queue.remove(entry.id!!) // 4xx wird nicht besser
                }
            }
        }
        return Result.success()
    }
}
