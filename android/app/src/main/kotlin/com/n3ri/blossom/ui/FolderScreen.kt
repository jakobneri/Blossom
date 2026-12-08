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
import androidx.compose.material.icons.filled.Add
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
fun FolderScreen(path: String, nav: Nav) {
    val c = LocalContext.current.container
    val loader = rememberLoader(path) { c.api.folder(path) }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            BlossomTopBar(if (path.isEmpty()) "Blossom" else path.substringAfterLast('/'), nav)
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
        FloatingActionButton(
            onClick = { nav.push(Screen.NewNote(path)) },
            containerColor = Rose,
            modifier = Modifier.align(Alignment.BottomEnd).padding(20.dp),
        ) { Icon(Icons.Default.Add, "Neue Notiz") }
    }
}

fun Modifier.clickableRow(onClick: () -> Unit): Modifier = clickable(onClick = onClick)
