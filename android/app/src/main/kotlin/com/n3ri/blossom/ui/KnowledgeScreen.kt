package com.n3ri.blossom.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.container
import com.n3ri.blossom.data.Knowledge
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Rose
import com.n3ri.blossom.ui.theme.Slate
import kotlinx.coroutines.launch

private val kinds = listOf(null, "fact", "preference", "reference", "summary")

@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun KnowledgeScreen(toast: (String) -> Unit) {
    val c = LocalContext.current.container
    val scope = rememberCoroutineScope()
    val loader = rememberLoader(Unit) { c.api.knowledge(limit = 500) }
    var kind by rememberSaveable { mutableStateOf<String?>(null) }
    var expanded by rememberSaveable { mutableStateOf<String?>(null) }
    var forget by remember { mutableStateOf<Knowledge?>(null) }

    Column(Modifier.fillMaxSize()) {
        BlossomTopBar("Agent-Wissen", null)
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            kinds.forEach { k ->
                FilterChip(selected = kind == k, onClick = { kind = k }, label = { Text(k?.let(::kindLabel) ?: "Alle") })
            }
        }
        LoadBox(loader) { all ->
            val list = all.filter { kind == null || it.kind == kind }
            PullToRefreshBox(isRefreshing = loader.loading, onRefresh = loader::reload) {
                LazyColumn(
                    Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    if (list.isEmpty()) item { Text("Noch nichts gemerkt.", color = Muted) }
                    items(list, key = { it.id }) { k ->
                        val open = expanded == k.id
                        Card(
                            colors = CardDefaults.cardColors(containerColor = Slate),
                            modifier = Modifier.fillMaxWidth().combinedClickable(
                                onClick = { expanded = if (open) null else k.id },
                                onLongClick = { forget = k },
                            ),
                        ) {
                            Column(Modifier.padding(14.dp)) {
                                Text(
                                    listOfNotNull(kindLabel(k.kind), k.scope, relativeTime(k.updatedAt)).joinToString("  ·  "),
                                    color = Rose,
                                    style = MaterialTheme.typography.labelMedium,
                                )
                                Text(
                                    k.content,
                                    maxLines = if (open) Int.MAX_VALUE else 4,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.padding(top = 4.dp),
                                )
                                if (open) {
                                    k.sourceRef?.let { Text("Quelle: $it", color = Muted, style = MaterialTheme.typography.labelSmall) }
                                    TextButton(onClick = { forget = k }) { Text("Vergessen") }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    forget?.let { k ->
        AlertDialog(
            onDismissRequest = { forget = null },
            title = { Text("Vergessen?") },
            text = { Text(k.content, maxLines = 6, overflow = TextOverflow.Ellipsis) },
            confirmButton = {
                TextButton(onClick = {
                    forget = null
                    scope.launch {
                        runCatching { c.api.forgetKnowledge(k.id, k.version) }
                            .onSuccess { loader.data = loader.data?.filter { it.id != k.id }; toast("Vergessen") }
                            .onFailure { toast(it.userMessage()) }
                    }
                }) { Text("Vergessen") }
            },
            dismissButton = { TextButton(onClick = { forget = null }) { Text("Abbrechen") } },
        )
    }
}
