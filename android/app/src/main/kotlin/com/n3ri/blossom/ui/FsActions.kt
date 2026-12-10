package com.n3ri.blossom.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Rose
import androidx.compose.ui.platform.LocalContext

/** Eingabedialog für Namen (Umbenennen, neuer Ordner). */
@Composable
fun NameDialog(title: String, initial: String, confirm: String = "OK", onConfirm: (String) -> Unit, onDismiss: () -> Unit) {
    var text by rememberSaveable { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { OutlinedTextField(text, { text = it }, singleLine = true, modifier = Modifier.fillMaxWidth()) },
        confirmButton = { TextButton(onClick = { onConfirm(text.trim()) }, enabled = text.isNotBlank()) { Text(confirm) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Abbrechen") } },
    )
}

@Composable
fun ConfirmDialog(title: String, text: String, confirm: String, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(text) },
        confirmButton = { TextButton(onClick = onConfirm) { Text(confirm) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Abbrechen") } },
    )
}

/**
 * Zielordner wählen („Verschieben nach…“). `exclude` ist ein Ordner, dessen Unterbaum
 * nicht wählbar ist (beim Verschieben eines Ordners). `current` ist der aktuelle Ort.
 */
@Composable
fun FolderPickerDialog(title: String, exclude: String?, current: String, onPick: (String) -> Unit, onDismiss: () -> Unit) {
    val c = LocalContext.current.container
    val loader = rememberLoader("folder-picker") { c.api.folders() }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            val all = loader.data
            when {
                all != null -> {
                    val targets = listOf("") + all.map { it.path }
                    LazyColumn(Modifier.heightIn(max = 360.dp)) {
                        items(targets, key = { it }) { p ->
                            val blocked = p == current || (exclude != null && (p == exclude || p.startsWith("$exclude/")))
                            ListItem(
                                headlineContent = { Text(if (p.isEmpty()) "Hauptordner" else p.substringAfterLast('/')) },
                                supportingContent = if (p.contains('/')) { { Text(p.substringBeforeLast('/'), color = Muted) } } else null,
                                leadingContent = { Icon(BlossomIcons.Folder, null, tint = if (blocked) Muted else Rose) },
                                colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                                modifier = if (blocked) Modifier else Modifier.clickableRow { onPick(p) },
                            )
                        }
                    }
                }
                loader.error != null -> Text(loader.error!!, color = MaterialTheme.colorScheme.error)
                else -> Column(Modifier.padding(8.dp)) { Text("Lädt …", color = Muted) }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text("Abbrechen") } },
    )
}
