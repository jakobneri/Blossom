package com.n3ri.blossom.ui

import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.CaptureActivity
import com.n3ri.blossom.container
import com.n3ri.blossom.data.ApiException
import com.n3ri.blossom.data.NewNote
import com.n3ri.blossom.data.Note
import com.n3ri.blossom.data.NotePatch
import com.n3ri.blossom.ui.theme.Muted
import kotlinx.coroutines.launch
import java.io.IOException

fun parseTags(raw: String): List<String> =
    raw.split(',', ' ', '\n').map { it.trim().removePrefix("#") }.filter { it.isNotEmpty() }.distinct()

@Composable
fun NoteScreen(id: String, nav: Nav, openWiki: (String) -> Unit, toast: (String) -> Unit) {
    val ctx = LocalContext.current
    val c = ctx.container
    val scope = rememberCoroutineScope()
    val loader = rememberLoader(id) { c.api.note(id) }
    var editing by rememberSaveable(id) { mutableStateOf(false) }
    var menu by rememberSaveable { mutableStateOf(false) }
    var confirmDelete by rememberSaveable { mutableStateOf(false) }
    var renaming by rememberSaveable { mutableStateOf(false) }
    var moving by rememberSaveable { mutableStateOf(false) }

    val note = loader.data
    if (editing && note != null) {
        NoteEditor(
            initial = note,
            onCancel = { editing = false },
            onSaved = { saved -> loader.data = saved; editing = false; toast("Gespeichert") },
            onReload = { editing = false; loader.reload() },
        )
        return
    }

    Column(Modifier.fillMaxSize()) {
        BlossomTopBar(note?.title ?: "", nav) {
            if (note != null) {
                IconButton(onClick = { editing = true }) { Icon(Icons.Default.Edit, "Bearbeiten") }
                IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, "Mehr") }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(
                        text = { Text("Teilen") },
                        leadingIcon = { Icon(Icons.Default.Share, null) },
                        onClick = {
                            menu = false
                            val send = Intent(Intent.ACTION_SEND).setType("text/plain")
                                .putExtra(Intent.EXTRA_SUBJECT, note.title)
                                .putExtra(Intent.EXTRA_TEXT, "# ${note.title}\n\n${note.bodyMd}")
                            ctx.startActivity(Intent.createChooser(send, null))
                        },
                    )
                    DropdownMenuItem(
                        text = { Text("Umbenennen") },
                        leadingIcon = { Icon(Icons.Default.Edit, null) },
                        onClick = { menu = false; renaming = true },
                    )
                    DropdownMenuItem(
                        text = { Text("Verschieben nach …") },
                        leadingIcon = { Icon(Icons.AutoMirrored.Filled.ArrowForward, null) },
                        onClick = { menu = false; moving = true },
                    )
                    DropdownMenuItem(
                        text = { Text("Löschen") },
                        leadingIcon = { Icon(Icons.Default.Delete, null) },
                        onClick = { menu = false; confirmDelete = true },
                    )
                }
            }
        }
        LoadBox(loader) { n ->
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
                Text(n.path, color = Muted, style = MaterialTheme.typography.labelMedium)
                Text(
                    listOfNotNull(relativeTime(n.updatedAt), n.source?.let { "von $it" }).joinToString("  ·  "),
                    color = Muted,
                    style = MaterialTheme.typography.labelSmall,
                )
                if (n.tags.isNotEmpty()) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        n.tags.forEach { t -> AssistChip(onClick = { nav.push(Screen.Search("#$t")) }, label = { Text("#$t") }) }
                    }
                }
                Spacer(Modifier.height(12.dp))
                if (n.bodyMd.isBlank()) Text("Leer. Tippe auf den Stift zum Schreiben.", color = Muted)
                Markdown(n.bodyMd, onWiki = openWiki)
                Spacer(Modifier.height(48.dp))
            }
        }
    }

    if (renaming && note != null) {
        NameDialog("Notiz umbenennen", note.title, "Umbenennen", onDismiss = { renaming = false }, onConfirm = { name ->
            renaming = false
            scope.launch {
                runCatching { c.api.renameNote(note.id, name, note.version) }
                    .onSuccess { loader.data = it; toast("Umbenannt") }
                    .onFailure { toast(it.userMessage()) }
            }
        })
    }
    if (moving && note != null) {
        FolderPickerDialog("Verschieben nach …", null, note.path.substringBeforeLast('/', ""), onDismiss = { moving = false }, onPick = { target ->
            moving = false
            scope.launch {
                runCatching { c.api.moveNotes(listOf(note.id), target) }
                    .onSuccess { toast("Verschoben"); loader.reload() }
                    .onFailure { toast(it.userMessage()) }
            }
        })
    }

    if (confirmDelete && note != null) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Notiz löschen?") },
            text = { Text("„${note.title}“ kommt in den Papierkorb und lässt sich in der Webapp wiederherstellen.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmDelete = false
                    scope.launch {
                        runCatching { c.api.deleteNote(note.id, note.version) }
                            .onSuccess { toast("Gelöscht"); nav.pop() }
                            .onFailure { toast(it.userMessage()) }
                    }
                }) { Text("Löschen") }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Abbrechen") } },
        )
    }
}

/** Bearbeiten einer vorhandenen Notiz mit Versionsprüfung (409 → Nachfrage). */
@Composable
private fun NoteEditor(initial: Note, onCancel: () -> Unit, onSaved: (Note) -> Unit, onReload: () -> Unit) {
    val c = LocalContext.current.container
    val scope = rememberCoroutineScope()
    var title by rememberSaveable { mutableStateOf(initial.title) }
    var path by rememberSaveable { mutableStateOf(initial.path) }
    var tags by rememberSaveable { mutableStateOf(initial.tags.joinToString(", ")) }
    var body by rememberSaveable { mutableStateOf(initial.bodyMd) }
    var saving by rememberSaveable { mutableStateOf(false) }
    var error by rememberSaveable { mutableStateOf<String?>(null) }
    var conflictVersion by rememberSaveable { mutableStateOf<Long?>(null) }

    fun save(version: Long) {
        saving = true
        error = null
        val newTags = parseTags(tags)
        val patch = NotePatch(
            title = title.trim().takeIf { it != initial.title },
            bodyMd = body.takeIf { it != initial.bodyMd },
            path = path.trim().takeIf { it != initial.path && it.isNotEmpty() },
            tags = newTags.takeIf { it != initial.tags },
            version = version,
        )
        scope.launch {
            try {
                onSaved(c.api.updateNote(initial.id, patch))
            } catch (e: ApiException) {
                if (e.isConflict) conflictVersion = e.currentVersion else error = e.userMessage()
            } catch (e: Exception) {
                error = e.userMessage()
            } finally {
                saving = false
            }
        }
    }

    EditorLayout(
        heading = "Bearbeiten",
        title = title, onTitle = { title = it },
        pathLabel = "Pfad", path = path, onPath = { path = it },
        tags = tags, onTags = { tags = it },
        body = body, onBody = { body = it },
        saving = saving, error = error,
        onCancel = onCancel,
        onSave = { save(initial.version) },
    )

    conflictVersion?.let { v ->
        AlertDialog(
            onDismissRequest = { conflictVersion = null },
            title = { Text("Inzwischen geändert") },
            text = { Text("Die Notiz wurde woanders bearbeitet. Deine Fassung trotzdem speichern oder verwerfen und neu laden?") },
            confirmButton = { TextButton(onClick = { conflictVersion = null; save(v) }) { Text("Meine speichern") } },
            dismissButton = { TextButton(onClick = { conflictVersion = null; onReload() }) { Text("Neu laden") } },
        )
    }
}

@Composable
fun NoteEditorNew(folder: String, initialBody: String, nav: Nav, toast: (String) -> Unit) {
    val c = LocalContext.current.container
    val scope = rememberCoroutineScope()
    var title by rememberSaveable { mutableStateOf("") }
    var path by rememberSaveable { mutableStateOf(folder) }
    var tags by rememberSaveable { mutableStateOf("") }
    var body by rememberSaveable { mutableStateOf(initialBody) }
    var saving by rememberSaveable { mutableStateOf(false) }
    var error by rememberSaveable { mutableStateOf<String?>(null) }

    EditorLayout(
        heading = "Neue Notiz",
        title = title, onTitle = { title = it },
        pathLabel = "Ordner (leer = Inbox)", path = path, onPath = { path = it },
        tags = tags, onTags = { tags = it },
        body = body, onBody = { body = it },
        saving = saving, error = error,
        onCancel = nav::pop,
        onSave = {
            saving = true
            error = null
            scope.launch {
                val p = path.trim().trim('/')
                val t = title.trim().ifEmpty { CaptureActivity.titleFrom(body) }
                try {
                    val note = c.api.createNote(
                        NewNote(title = t, bodyMd = body, path = if (p.isEmpty()) null else "$p/", tags = parseTags(tags)),
                    )
                    toast("Angelegt")
                    nav.replace(Screen.Note(note.id))
                } catch (e: IOException) {
                    // Offline: in die Warteschlange, WorkManager sendet später.
                    c.outbox.add(t, body, p, parseTags(tags))
                    toast("Offline gespeichert, wird gesendet")
                    nav.pop()
                } catch (e: Exception) {
                    error = e.userMessage()
                } finally {
                    saving = false
                }
            }
        },
    )
}

@Composable
private fun EditorLayout(
    heading: String,
    title: String, onTitle: (String) -> Unit,
    pathLabel: String, path: String, onPath: (String) -> Unit,
    tags: String, onTags: (String) -> Unit,
    body: String, onBody: (String) -> Unit,
    saving: Boolean, error: String?,
    onCancel: () -> Unit, onSave: () -> Unit,
) {
    Column(Modifier.fillMaxSize().imePadding()) {
        BlossomTopBar(heading, null) {
            IconButton(onClick = onCancel) { Icon(Icons.Default.Close, "Abbrechen") }
            IconButton(onClick = onSave, enabled = !saving && (title.isNotBlank() || body.isNotBlank())) {
                if (saving) CircularProgressIndicator(Modifier.height(20.dp), strokeWidth = 2.dp)
                else Icon(Icons.Default.Check, "Speichern")
            }
        }
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            OutlinedTextField(title, onTitle, label = { Text("Titel") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(path, onPath, label = { Text(pathLabel) }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(tags, onTags, label = { Text("Tags (mit Komma getrennt)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(
                body,
                onBody,
                label = { Text("Markdown") },
                modifier = Modifier.fillMaxWidth().heightIn(min = 320.dp),
            )
            Spacer(Modifier.height(24.dp))
        }
    }
}
