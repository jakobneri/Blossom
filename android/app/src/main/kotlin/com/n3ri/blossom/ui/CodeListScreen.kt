package com.n3ri.blossom.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Rose

/** Liste der Code-Graphen; Antippen öffnet die Code-Ansicht der Webapp (ADR 0010/0011). */
@Composable
fun CodeListScreen(nav: Nav) {
    val c = LocalContext.current.container
    val graphs = rememberLoader("code-graphs") { c.api.codeGraphs() }
    Column(Modifier.fillMaxSize()) {
        BlossomTopBar("Code", nav)
        LoadBox(graphs) { list ->
            if (list.isEmpty()) {
                Text(
                    "Noch keine Code-Graphen. Hochladen mit deploy/code/push-graph.sh.",
                    color = Muted,
                    modifier = Modifier.padding(24.dp),
                )
            }
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                items(list, key = { it.id }) { g ->
                    ListItem(
                        headlineContent = { Text(g.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        supportingContent = {
                            Text(
                                listOfNotNull(
                                    "${g.nodeCount} Symbole, ${g.edgeCount} Kanten",
                                    g.builtAtCommit?.take(7),
                                    relativeTime(g.updatedAt).ifEmpty { null },
                                ).joinToString("  ·  "),
                                color = Muted,
                            )
                        },
                        leadingContent = { Icon(BlossomIcons.Code, null, tint = Rose) },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                        modifier = Modifier.clickableRow { nav.push(Screen.Code(g.id)) },
                    )
                }
            }
        }
    }
}
