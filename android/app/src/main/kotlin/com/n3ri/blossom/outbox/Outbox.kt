package com.n3ri.blossom.outbox

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.n3ri.blossom.container
import com.n3ri.blossom.data.ApiException
import com.n3ri.blossom.data.NewNote
import com.n3ri.blossom.data.NotLoggedInException
import com.n3ri.blossom.data.UuidV7
import kotlinx.coroutines.flow.Flow
import java.io.IOException
import java.util.concurrent.TimeUnit

/** Offline angelegte Notiz, die noch zum Server muss (Spec §15). Die ID ist schon die endgültige. */
@Entity(tableName = "outbox")
data class OutboxNote(
    @PrimaryKey val id: String,
    val title: String,
    val body: String,
    /** Ordner mit `/` am Ende oder `null` für `Inbox/`. */
    val path: String?,
    val tags: String,
    val createdAt: Long,
    val attempts: Int = 0,
    val lastError: String? = null,
)

@Dao
interface OutboxDao {
    @Insert
    suspend fun insert(n: OutboxNote)

    @Query("SELECT * FROM outbox ORDER BY createdAt")
    suspend fun all(): List<OutboxNote>

    @Query("SELECT * FROM outbox ORDER BY createdAt")
    fun observe(): Flow<List<OutboxNote>>

    @Query("DELETE FROM outbox WHERE id = :id")
    suspend fun delete(id: String)

    @Query("UPDATE outbox SET attempts = attempts + 1, lastError = :error WHERE id = :id")
    suspend fun failed(id: String, error: String)
}

@Database(entities = [OutboxNote::class], version = 1, exportSchema = true)
abstract class OutboxDb : RoomDatabase() {
    abstract fun dao(): OutboxDao
}

/** Warteschlange für neue Notizen: lokal speichern, per WorkManager senden, sobald Netz da ist. */
class Outbox(private val context: Context) {
    private val db by lazy { Room.databaseBuilder(context, OutboxDb::class.java, "outbox.db").build() }
    val dao: OutboxDao get() = db.dao()

    suspend fun add(title: String, body: String, folder: String?, tags: List<String>): String {
        val id = UuidV7.generate()
        val path = folder?.trim()?.trim('/')?.takeIf { it.isNotEmpty() }?.let { "$it/" }
        dao.insert(OutboxNote(id, title, body, path, tags.joinToString("\n"), System.currentTimeMillis()))
        schedule()
        return id
    }

    fun schedule() {
        val req = OneTimeWorkRequestBuilder<OutboxWorker>()
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork(WORK, ExistingWorkPolicy.REPLACE, req)
    }

    private companion object {
        const val WORK = "outbox"
    }
}

/** Sendet die Warteschlange. POST mit fester ID ist idempotent, doppeltes Senden schadet nicht. */
class OutboxWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val c = applicationContext.container
        val dao = c.outbox.dao
        var retry = false
        for (n in dao.all()) {
            try {
                c.api.createNote(
                    NewNote(
                        id = n.id,
                        title = n.title,
                        bodyMd = n.body,
                        path = n.path,
                        tags = n.tags.split('\n').filter { it.isNotBlank() },
                    ),
                )
                dao.delete(n.id)
            } catch (e: IOException) {
                dao.failed(n.id, "Keine Verbindung")
                retry = true
                break
            } catch (e: NotLoggedInException) {
                dao.failed(n.id, "Nicht angemeldet")
                return Result.failure() // nach dem Login erneut angestoßen
            } catch (e: ApiException) {
                dao.failed(n.id, e.message ?: "Fehler ${e.status}")
                // 4xx (außer 408/429) wird nicht besser: liegen lassen, Nutzer sieht es in „Mehr“.
                if (e.status >= 500 || e.status == 408 || e.status == 429) { retry = true; break }
            }
        }
        return if (retry) Result.retry() else Result.success()
    }
}
