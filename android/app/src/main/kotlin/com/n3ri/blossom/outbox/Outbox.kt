package com.n3ri.blossom.outbox

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import com.n3ri.blossom.neu.NewEntry
import com.n3ri.blossom.neu.Warteschlange

/** Notiz der alten App, die noch zum Server musste. Die ID ist schon die endgültige. */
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
    @Query("SELECT * FROM outbox ORDER BY createdAt")
    suspend fun all(): List<OutboxNote>

    @Query("DELETE FROM outbox WHERE id = :id")
    suspend fun delete(id: String)
}

@Database(entities = [OutboxNote::class], version = 1, exportSchema = true)
abstract class OutboxDb : RoomDatabase() {
    abstract fun dao(): OutboxDao
}

/**
 * Nur noch zum Übernehmen: Notizen, die die alte App vor dem Update noch nicht gesendet hatte, wandern mit ihrer
 * ID in die Warteschlange der neuen Oberfläche. Neue Einträge landen dort, nicht mehr hier. Kann entfallen, sobald
 * keine Installation mehr eine Version vor 0.8.0 hat.
 */
class Outbox(private val context: Context) {
    private val db by lazy { Room.databaseBuilder(context, OutboxDb::class.java, "outbox.db").build() }
    val dao: OutboxDao get() = db.dao()

    /** Anzahl der übernommenen Notizen. Ohne alte Datenbank kostet der Aufruf nichts. */
    suspend fun migrate(queue: Warteschlange): Int {
        if (!context.getDatabasePath("outbox.db").exists()) return 0
        val old = dao.all()
        for (note in old) {
            queue.add(entryOf(note))
            dao.delete(note.id)
        }
        return old.size
    }
}

/** Die Notiz der alten App als neuer Eintrag. Tags gehen als Zeile `#tag` am Ende des Textes mit. */
fun entryOf(note: OutboxNote): NewEntry {
    val tags = note.tags.split('\n').filter { it.isNotBlank() }
    val text = if (tags.isEmpty()) note.body else note.body.trimEnd() + "\n\n" + tags.joinToString(" ") { "#$it" }
    return NewEntry(id = note.id, text = text, title = note.title.ifBlank { null })
}
