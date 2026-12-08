package com.n3ri.blossom.ui

import android.content.Intent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.CaptureActivity
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Rose
import kotlinx.coroutines.launch

@Composable
fun SettingsScreen(nav: Nav) {
    val ctx = LocalContext.current
    val c = ctx.container
    val scope = rememberCoroutineScope()
    val tokens by c.auth.tokens.collectAsState()
    val colors = ListItemDefaults.colors(containerColor = Color.Transparent)
    // Zurück aus „Darstellung“: geänderte UI-Farben sofort übernehmen (ADR 0012).
    LaunchedEffect(Unit) { c.userSettings.refresh() }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        BlossomTopBar("Mehr", nav)
        ListItem(
            headlineContent = { Text("Statistik") },
            supportingContent = { Text("Antwortzeiten, Suchen, Wachstum", color = Muted) },
            leadingContent = { Icon(BlossomIcons.Chart, null, tint = Rose) },
            colors = colors,
            modifier = Modifier.clickableRow { nav.push(Screen.Stats) },
        )
        ListItem(
            headlineContent = { Text("Darstellung") },
            supportingContent = { Text("Graph-Physik, Farben, Schriften, Formen", color = Muted) },
            leadingContent = { Icon(Icons.Default.Settings, null, tint = Rose) },
            colors = colors,
            modifier = Modifier.clickableRow { nav.push(Screen.Appearance) },
        )
        ListItem(
            headlineContent = { Text("Code") },
            supportingContent = { Text("Code-Graphen deiner Repositories", color = Muted) },
            leadingContent = { Icon(BlossomIcons.Code, null, tint = Rose) },
            colors = colors,
            modifier = Modifier.clickableRow { nav.push(Screen.CodeList) },
        )
        ListItem(
            headlineContent = { Text("Schnellnotiz") },
            supportingContent = { Text("Auch über das Teilen-Menü und lange auf das App-Symbol drücken", color = Muted) },
            leadingContent = { Icon(Icons.Default.Add, null, tint = Rose) },
            colors = colors,
            modifier = Modifier.clickableRow {
                ctx.startActivity(Intent(ctx, CaptureActivity::class.java).setAction("com.n3ri.blossom.CAPTURE"))
            },
        )
        val pending by c.outbox.dao.observe().collectAsState(initial = emptyList())
        ListItem(
            headlineContent = { Text("Warteschlange") },
            supportingContent = {
                Text(
                    if (pending.isEmpty()) "Alles gesendet" else pending.joinToString("\n") { n ->
                        n.title + (n.lastError?.let { "  ($it)" } ?: "")
                    },
                    color = Muted,
                )
            },
            trailingContent = {
                if (pending.isNotEmpty()) TextButton(onClick = { c.outbox.schedule() }) { Text("Senden") }
            },
            colors = colors,
        )
        ListItem(
            headlineContent = { Text("Server") },
            supportingContent = { Text(tokens?.server ?: c.settings.server, color = Muted) },
            colors = colors,
        )
        ListItem(
            headlineContent = { Text("Berechtigungen") },
            supportingContent = { Text(tokens?.scope?.replace(" ", ", ") ?: "", color = Muted) },
            colors = colors,
        )
        ListItem(
            headlineContent = { Text("Version") },
            supportingContent = { Text(BuildConfig.VERSION_NAME, color = Muted) },
            colors = colors,
        )
        OutlinedButton(
            onClick = { scope.launch { c.auth.logout() } },
            modifier = Modifier.padding(16.dp),
        ) { Text("Abmelden") }
    }
}
