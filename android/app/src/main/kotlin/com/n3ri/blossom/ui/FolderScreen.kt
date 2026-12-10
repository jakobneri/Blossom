package com.n3ri.blossom.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import com.n3ri.blossom.data.FolderEntry
import com.n3ri.blossom.data.NoteSummary
import kotlinx.coroutines.launch
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Blush
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Rose

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BlossomTopBar(title: String, nav: Nav?, actions: @Composable () -> Unit = {}) {
    TopAppBar(
        title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        navigationIcon = {
            if (nav != null && nav.stack.size > 1) {
                IconButton(onClick = nav::pop) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Zurück") }
            }
        },
        actions = { actions() },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = Color.Transparent),
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FolderScreen(path: String, nav: Nav, toast: (String) -> Unit) {
    val c = LocalContext.current.container
    val scope = rememberCoroutineScope()
    val loader = rememberLoader(path) { c.api.folder(path) }
    // Aktive Aktion: Art + Ziel (Ordnerpfad bzw. Notiz)
    var action by remember { mutableStateOf<FsAction?>(null) }
    var topMenu by remember { mutableStateOf(false) }

    fun run(done: String, block: suspend () -> Unit) {
        scope.launch {
            runCatching { block() }
                .onSuccess { toast(done); loader.reload() }
                .onFailure { toast(it.userMessage()) }
        }
    }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            BlossomTopBar(if (path.isEmpty()) "Blossom" else path.substringAfterLast('/'), nav) {
                IconButton(onClick = { topMenu = true }) { Icon(Icons.Default.MoreVert, "Mehr") }
                DropdownMenu(expanded = topMenu, onDismissRequest = { topMenu = false }) {
                    DropdownMenuItem(
                        text = { Text("Neuer Ordner") },
                        leadingIcon = { Icon(BlossomIcons.Folder, null) },
                        onClick = { topMenu = false; action = FsAction.NewFolder },
                    )
                }
            }
            LoadBox(loader) { listing ->
                PullToRefreshBox(isRefreshing = loader.loading, onRefresh = loader::reload) {
                    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 88.dp)) {
                        if (path.isNotEmpty()) {
                            item { Text(path, color = Muted, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 16.dp)) }
                        }
                        items(listing.folders, key = { "f" + it.path }) { f ->
                            ListItem(
                                headlineContent = { Text(f.path.substringAfterLast('/')) },
                                supportingContent = { Text("${f.notesTotal} Notizen", color = Muted) },
                                leadingContent = { Icon(BlossomIcons.Folder, null, tint = Rose) },
                                colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                                trailingContent = { RowMenu { act -> action = FsAction.of(act, folder = f) } },
                                modifier = Modifier.clickableRow { nav.push(Screen.Folder(f.path)) },
                            )
                        }
                        items(listing.notes, key = { it.id }) { n ->
                            ListItem(
                                headlineContent = { Text(n.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                supportingContent = {
                                    val tags = n.tags.joinToString(" ") { "#$it" }
                                    Text(listOf(relativeTime(n.updatedAt), tags).filter { it.isNotBlank() }.joinToString("  ·  "), color = Muted, maxLines = 1)
                                },
                                leadingContent = { Icon(BlossomIcons.Note, null, tint = Blush) },
                                colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                                trailingContent = { RowMenu { act -> action = FsAction.of(act, note = n) } },
                                modifier = Modifier.clickableRow { nav.push(Screen.Note(n.id)) },
                            )
                        }
                        if (listing.folders.isEmpty() && listing.notes.isEmpty()) {
                            item { Text("Noch leer.", color = Muted, modifier = Modifier.padding(24.dp)) }
                        }
                    }
                }
            }
        }
        when (val a = action) {
            null -> {}
            FsAction.NewFolder -> NameDialog("Neuer Ordner", "", "Anlegen", onDismiss = { action = null }, onConfirm = { name ->
                action = null
                run("Ordner angelegt") { c.api.createFolder(if (path.isEmpty()) name else "$path/$name") }
            })
            is FsAction.RenameFolder -> NameDialog("Ordner umbenennen", a.f.path.substringAfterLast('/'), "Umbenennen", onDismiss = { action = null }, onConfirm = { name ->
                action = null
                val parent = a.f.path.substringBeforeLast('/', "")
                run("Umbenannt") { c.api.moveFolder(a.f.path, if (parent.isEmpty()) name else "$parent/$name") }
            })
            is FsAction.MoveFolder -> FolderPickerDialog("Ordner verschieben nach …", a.f.path, path, onDismiss = { action = null }, onPick = { target ->
                action = null
                run("Verschoben") { c.api.moveFolder(a.f.path, if (target.isEmpty()) a.f.path.substringAfterLast('/') else "$target/${a.f.path.substringAfterLast('/')}") }
            })
            is FsAction.DeleteFolder -> ConfirmDialog(
                "Ordner löschen?",
                "„${a.f.path.substringAfterLast('/')}“ mit ${a.f.notesTotal} Notizen kommt in den Papierkorb und lässt sich in der Webapp wiederherstellen.",
                "Löschen", onDismiss = { action = null },
                onConfirm = { action = null; run("Gelöscht") { c.api.deleteFolder(a.f.path) } },
            )
            is FsAction.RenameNote -> NameDialog("Notiz umbenennen", a.n.title, "Umbenennen", onDismiss = { action = null }, onConfirm = { name ->
                action = null
                run("Umbenannt") { c.api.renameNote(a.n.id, name, a.n.version) }
            })
            is FsAction.MoveNote -> FolderPickerDialog("Notiz verschieben nach …", null, path, onDismiss = { action = null }, onPick = { target ->
                action = null
                run("Verschoben") { c.api.moveNotes(listOf(a.n.id), target) }
            })
            is FsAction.DeleteNote -> ConfirmDialog(
                "Notiz löschen?",
                "„${a.n.title}“ kommt in den Papierkorb und lässt sich in der Webapp wiederherstellen.",
                "Löschen", onDismiss = { action = null },
                onConfirm = { action = null; run("Gelöscht") { c.api.deleteNote(a.n.id, a.n.version) } },
            )
        }
        FloatingActionButton(
            onClick = { nav.push(Screen.NewNote(path)) },
            containerColor = Rose,
            modifier = Modifier.align(Alignment.BottomEnd).padding(20.dp),
        ) { Icon(Icons.Default.Add, "Neue Notiz") }
    }
}

/** Aktion auf einem Ordner oder einer Notiz in der Liste. */
sealed interface FsAction {
    data object NewFolder : FsAction
    data class RenameFolder(val f: FolderEntry) : FsAction
    data class MoveFolder(val f: FolderEntry) : FsAction
    data class DeleteFolder(val f: FolderEntry) : FsAction
    data class RenameNote(val n: NoteSummary) : FsAction
    data class MoveNote(val n: NoteSummary) : FsAction
    data class DeleteNote(val n: NoteSummary) : FsAction

    companion object {
        fun of(act: String, folder: FolderEntry? = null, note: NoteSummary? = null): FsAction? = when {
            folder != null -> when (act) { "rename" -> RenameFolder(folder); "move" -> MoveFolder(folder); else -> DeleteFolder(folder) }
            note != null -> when (act) { "rename" -> RenameNote(note); "move" -> MoveNote(note); else -> DeleteNote(note) }
            else -> null
        }
    }
}

/** „⋯“-Menü an einer Listenzeile: Umbenennen, Verschieben, Löschen. */
@Composable
private fun RowMenu(onAction: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }) { Icon(Icons.Default.MoreVert, "Aktionen") }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text("Umbenennen") }, leadingIcon = { Icon(Icons.Default.Edit, null) },
                onClick = { open = false; onAction("rename") })
            DropdownMenuItem(text = { Text("Verschieben nach …") }, leadingIcon = { Icon(Icons.AutoMirrored.Filled.ArrowForward, null) },
                onClick = { open = false; onAction("move") })
            DropdownMenuItem(text = { Text("Löschen") }, leadingIcon = { Icon(Icons.Default.Delete, null) },
                onClick = { open = false; onAction("delete") })
        }
    }
}

fun Modifier.clickableRow(onClick: () -> Unit): Modifier = clickable(onClick = onClick)
