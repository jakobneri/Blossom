package com.n3ri.blossom.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.container
import com.n3ri.blossom.data.CodeSymbolHit
import com.n3ri.blossom.data.Knowledge
import com.n3ri.blossom.data.SearchHit
import com.n3ri.blossom.ui.theme.Blush
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Rose
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

private val scopes = listOf("all" to "Alles", "notes" to "Notizen", "knowledge" to "Wissen", "code" to "Code")
private val tagQuery = Regex("^#(\\S+)$")

@Composable
fun SearchScreen(initial: String, nav: Nav) {
    val c = LocalContext.current.container
    var query by rememberSaveable { mutableStateOf(initial) }
    var scope by rememberSaveable { mutableStateOf("all") }
    var hits by remember { mutableStateOf<List<SearchHit>?>(null) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var knowledge by remember { mutableStateOf<Knowledge?>(null) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current

    LaunchedEffect(Unit) { if (initial.isEmpty()) focus.requestFocus() }
    LaunchedEffect(query, scope) {
        val q = query.trim()
        if (q.isEmpty()) { hits = null; error = null; return@LaunchedEffect }
        delay(300)
        loading = true
        try {
            val tag = tagQuery.find(q)?.groupValues?.get(1)
            hits = if (tag != null) {
                c.api.notesByTag(tag).map { SearchHit("note", it.id, it.title, it.path, "", 0.0, it.source) }
            } else if (scope == "code") {
                codeHits(c.api.codeSymbols(q, 30))
            } else {
                val main = c.api.search(q, scope)
                // Code-Symbole nur ergänzen; ein Fehler dort soll die normale Suche nicht stören.
                val code = if (scope == "all" && q.length >= 2) {
                    runCatching { codeHits(c.api.codeSymbols(q, 10)) }.getOrDefault(emptyList())
                } else emptyList()
                main + code
            }
            error = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            error = e.userMessage()
        } finally {
            loading = false
        }
    }

    Column(Modifier.fillMaxSize()) {
        BlossomTopBar("Suche", nav)
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text("Notizen, Wissen und Code durchsuchen") },
            leadingIcon = { Icon(Icons.Default.Search, null) },
            trailingIcon = {
                if (query.isNotEmpty()) IconButton(onClick = { query = "" }) { Icon(Icons.Default.Clear, "Leeren") }
            },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { keyboard?.hide() }),
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).focusRequester(focus),
        )
        Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            scopes.forEach { (key, label) ->
                FilterChip(selected = scope == key, onClick = { scope = key }, label = { Text(label) })
            }
        }
        if (loading) LinearProgressIndicator(Modifier.fillMaxWidth().padding(horizontal = 16.dp), color = Rose)
        error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        val list = hits
        if (list != null && list.isEmpty() && !loading) {
            Text("Nichts gefunden.", color = Muted, modifier = Modifier.padding(24.dp))
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            items(list.orEmpty(), key = { it.kind + it.id }) { h ->
                ListItem(
                    overlineContent = {
                        Text(
                            listOfNotNull(kindLabel(h.kind), h.path, h.source?.takeIf { it == "import" }?.let { "importiert" }).joinToString("  ·  "),
                            color = Muted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    },
                    headlineContent = { Text(h.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                    supportingContent = if (h.snippet.isBlank()) null else {
                        { Text(inlineMarkdown(h.snippet.replace('\n', ' ')), maxLines = 3, overflow = TextOverflow.Ellipsis, color = Muted) }
                    },
                    leadingContent = {
                        Icon(
                            when (h.kind) {
                                "knowledge" -> BlossomIcons.Bulb
                                "code" -> BlossomIcons.Code
                                else -> BlossomIcons.Note
                            },
                            null,
                            tint = if (h.kind == "note") Blush else Rose,
                        )
                    },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.clickableRow {
                        when (h.kind) {
                            "note" -> nav.push(Screen.Note(h.id))
                            "knowledge" -> knowledge = Knowledge(h.id, h.title)
                            "code" -> h.id.split(CODE_SEP, limit = 2).let { nav.push(Screen.Code(it[0], it.getOrNull(1))) }
                            else -> query = h.title
                        }
                    },
                )
            }
        }
    }

    knowledge?.let { k ->
        val full = rememberLoader(k.id) { c.api.knowledgeItem(k.id) }
        AlertDialog(
            onDismissRequest = { knowledge = null },
            title = { Text(kindLabel(full.data?.kind ?: "knowledge")) },
            text = { Text(full.data?.content ?: full.error ?: k.content) },
            confirmButton = { TextButton(onClick = { knowledge = null }) { Text("Schließen") } },
        )
    }
}

private const val CODE_SEP = "\u0000"

/** Code-Symbole als Suchtreffer; die ID trägt Graph und Symbol-Key für den Deep-Link. */
internal fun codeHits(hits: List<CodeSymbolHit>): List<SearchHit> = hits.map { s ->
    SearchHit(
        kind = "code",
        id = s.graphId + CODE_SEP + s.key,
        title = s.label,
        path = listOfNotNull(s.graphName, listOfNotNull(s.sourceFile, s.sourceLocation).joinToString(":").ifEmpty { null })
            .joinToString("  ·  "),
        snippet = symbolKindLabel(s.kind),
    )
}

fun symbolKindLabel(kind: String): String = when (kind) {
    "file" -> "Datei"
    "class" -> "Klasse"
    "struct" -> "Struct"
    "function" -> "Funktion"
    "method" -> "Methode"
    "docs" -> "Doku"
    else -> "Symbol"
}

fun kindLabel(kind: String): String = when (kind) {
    "note" -> "Notiz"
    "code" -> "Code"
    "knowledge" -> "Wissen"
    "entity" -> "Entität"
    "tag" -> "Tag"
    "fact" -> "Fakt"
    "preference" -> "Vorliebe"
    "reference" -> "Referenz"
    "summary" -> "Zusammenfassung"
    else -> kind
}
