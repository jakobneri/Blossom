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
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.CaptureActivity
import com.n3ri.blossom.R
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Rose
import com.n3ri.blossom.update.UpdateState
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
        val update by c.updater.state.collectAsState()
        ListItem(
            headlineContent = { Text("App-Update") },
            supportingContent = { Text(updateText(update), color = Muted) },
            trailingContent = {
                when (val u = update) {
                    is UpdateState.Available -> TextButton(onClick = { scope.launch { c.updater.install(u.release) } }) { Text("Installieren") }
                    is UpdateState.NeedsPermission -> TextButton(onClick = { ctx.startActivity(c.updater.permissionIntent()) }) { Text("Freigeben") }
                    is UpdateState.Error -> TextButton(onClick = {
                        scope.launch { u.release?.let { c.updater.install(it) } ?: c.updater.check() }
                    }) { Text("Erneut") }
                    UpdateState.Checking, is UpdateState.Downloading, is UpdateState.Installing -> Unit
                    else -> TextButton(onClick = { scope.launch { c.updater.check() } }) { Text("Prüfen") }
                }
            },
            colors = colors,
        )
        var every by remember { mutableStateOf(c.updatePrefs.every) }
        var autoInstall by remember { mutableStateOf(c.updatePrefs.autoInstall) }
        ListItem(
            headlineContent = { Text("Auf Updates prüfen") },
            supportingContent = { Text("Beim Start der App, nie im Hintergrund", color = Muted) },
            trailingContent = {
                TextButton(onClick = { c.updatePrefs.every = c.updatePrefs.next(); every = c.updatePrefs.every }) { Text(every.label) }
            },
            colors = colors,
        )
        ListItem(
            headlineContent = { Text("Updates selbst installieren") },
            supportingContent = {
                Text("Lädt neue Versionen von selbst und startet die Installation. Android fragt trotzdem noch einmal nach.", color = Muted)
            },
            trailingContent = {
                Switch(checked = autoInstall, onCheckedChange = { c.updatePrefs.autoInstall = it; autoInstall = it })
            },
            colors = colors,
        )
        ListItem(
            headlineContent = { Text(stringResource(if (BuildConfig.DEBUG) R.string.neu_debug_open else R.string.neu_new_open)) },
            supportingContent = { Text(stringResource(if (BuildConfig.DEBUG) R.string.neu_debug_hint else R.string.neu_new_hint), color = Muted) },
            colors = colors,
            modifier = Modifier.clickableRow { c.openNeu(true) },
        )
        OutlinedButton(
            onClick = { scope.launch { c.auth.logout() } },
            modifier = Modifier.padding(16.dp),
        ) { Text("Abmelden") }
    }
}

private fun updateText(u: UpdateState): String = when (u) {
    UpdateState.Idle -> "Prüft bei Bedarf auf neue Versionen (GitHub-Releases)"
    UpdateState.Checking -> "Prüfe …"
    UpdateState.UpToDate -> "Die App ist aktuell"
    is UpdateState.Available -> "Version ${u.release.version} ist verfügbar. Android fragt vor der Installation noch einmal nach."
    is UpdateState.Downloading -> "Lade Version ${u.release.version} … ${u.percent} %"
    is UpdateState.NeedsPermission ->
        "Android braucht einmalig die Freigabe „Installation aus dieser Quelle“ für Blossom. Danach hier erneut auf Installieren tippen."
    is UpdateState.Installing -> "Installiere Version ${u.release.version} …"
    is UpdateState.Error -> u.message
}
