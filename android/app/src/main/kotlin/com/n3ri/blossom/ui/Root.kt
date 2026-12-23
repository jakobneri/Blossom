package com.n3ri.blossom.ui

import java.net.URLEncoder
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.TextButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.toMutableStateList
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import com.n3ri.blossom.container
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.data.ServerVersion
import com.n3ri.blossom.neu.NeuRoot
import com.n3ri.blossom.neu.UpdateHinweis
import com.n3ri.blossom.update.UpdateState
import com.n3ri.blossom.ui.theme.BackgroundBrush
import com.n3ri.blossom.ui.theme.Rose
import kotlinx.coroutines.launch

/** Bildschirme; als String speicherbar, damit der Verlauf Drehen und Prozess-Tod übersteht. */
sealed interface Screen {
    val key: String

    data class Folder(val path: String) : Screen { override val key get() = "f:$path" }
    data class Note(val id: String) : Screen { override val key get() = "n:$id" }
    data class NewNote(val folder: String, val body: String = "") : Screen { override val key get() = "new:$folder" }
    data class Search(val query: String = "") : Screen { override val key get() = "s:$query" }
    data object Knowledge : Screen { override val key get() = "k" }
    data object Settings : Screen { override val key get() = "settings" }
    data object Graph : Screen { override val key get() = "graph" }
    data object Stats : Screen { override val key get() = "stats" }
    data object CodeList : Screen { override val key get() = "code" }
    data class Code(val id: String, val symbol: String? = null) : Screen {
        override val key get() = "c:$id" + (symbol?.let { "|$it" } ?: "")
        /** Pfad der Webapp-Ansicht, ggf. mit Deep-Link auf ein Symbol (ADR 0011). */
        val page get() = "code/$id" + (symbol?.let { "?symbol=" + URLEncoder.encode(it, "UTF-8") } ?: "")
    }

    companion object {
        fun parse(k: String): Screen = when {
            k.startsWith("f:") -> Folder(k.removePrefix("f:"))
            k.startsWith("n:") -> Note(k.removePrefix("n:"))
            k.startsWith("new:") -> NewNote(k.removePrefix("new:"))
            k.startsWith("s:") -> Search(k.removePrefix("s:"))
            k == "k" -> Knowledge
            k == "settings" -> Settings
            k == "graph" -> Graph
            k == "stats" -> Stats
            k == "code" -> CodeList
            k.startsWith("c:") -> k.removePrefix("c:").split("|", limit = 2).let { Code(it[0], it.getOrNull(1)) }
            else -> Folder("")
        }
    }
}

private enum class Tab(val label: String, val icon: ImageVector, val root: Screen) {
    Notes("Notizen", BlossomIcons.Folder, Screen.Folder("")),
    Search("Suche", Icons.Default.Search, Screen.Search()),
    Graph("Graph", BlossomIcons.Graph, Screen.Graph),
    Knowledge("Wissen", BlossomIcons.Bulb, Screen.Knowledge),
    Settings("Mehr", Icons.Default.Settings, Screen.Settings),
}

private fun tabOf(s: Screen): Tab = when (s) {
    is Screen.Search -> Tab.Search
    Screen.Knowledge -> Tab.Knowledge
    Screen.Settings, Screen.Stats, Screen.CodeList, is Screen.Code -> Tab.Settings
    Screen.Graph -> Tab.Graph
    else -> Tab.Notes
}

/** Navigation ohne Bibliothek: ein Stapel von Bildschirmen. */
class Nav(val stack: MutableList<Screen>) {
    val current get() = stack.last()
    fun push(s: Screen) { stack.add(s) }
    fun pop() { if (stack.size > 1) stack.removeAt(stack.lastIndex) }
    fun replace(s: Screen) { stack[stack.lastIndex] = s }
    fun reset(s: Screen) { stack.clear(); stack.add(s) }
}

@Composable
fun BlossomRoot(loginError: MutableState<String?>, loginBusy: MutableState<Boolean>) {
    val c = LocalContext.current.container
    val neu by c.neuOpen.collectAsState()
    val tokens by c.auth.tokens.collectAsState()
    // Der Debug-Build hat Beispieldaten und braucht keine Anmeldung; im Release kommt zuerst die Anmeldung.
    if (neu && (BuildConfig.DEBUG || tokens != null)) {
        val activity = LocalActivity.current
        NeuRoot(
            c.neuApi,
            // Im Release liegt die neue Oberfläche am Start; „Zurück“ verlässt dort die App.
            onClose = { if (BuildConfig.DEBUG) c.openNeu(false) else activity?.finish() },
            onOld = { c.openNeu(false) },
        )
        UpdateHinweis()
        return
    }
    Box(Modifier.fillMaxSize().background(BackgroundBrush)) {
        if (tokens == null) LoginScreen(loginError, loginBusy) else MainScreen()
    }
}

@Composable
private fun MainScreen() {
    val ctx = LocalContext.current
    val c = ctx.container
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    val stack = rememberSaveable(
        saver = listSaver(save = { s -> s.map { it.key } }, restore = { keys -> keys.map(Screen::parse).toMutableStateList() }),
    ) { mutableListOf<Screen>(Screen.Folder("")).toMutableStateList() }
    val nav = remember(stack) { Nav(stack) }
    val current = nav.current

    BackHandler(enabled = stack.size > 1) { nav.pop() }

    // Einmal pro Start: warnt, wenn der Server älter ist als die App braucht.
    var oldServer by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        c.api.serverVersion()?.let { if (ServerVersion.isTooOld(it)) oldServer = it }
    }
    // Nach der gewählten Häufigkeit (Mehr → App-Update), beim Start, kein Hintergrund-Job.
    val updateState by c.updater.state.collectAsState()
    var updateHint by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        // Releases gehören zur normalen App, ein Test-Build mit eigener App-ID kann sie nicht installieren.
        if (BuildConfig.DEBUG || !c.updatePrefs.due()) return@LaunchedEffect
        c.updater.check()
        c.updatePrefs.markChecked()
        val found = c.updater.state.value as? UpdateState.Available ?: return@LaunchedEffect
        if (c.updatePrefs.autoInstall) c.updater.install(found.release) else updateHint = true
    }
    if (updateHint) (updateState as? UpdateState.Available)?.let { u ->
        AlertDialog(
            onDismissRequest = { updateHint = false },
            title = { Text("Neue App-Version") },
            text = { Text("Blossom ${u.release.version} ist verfügbar (installiert: ${BuildConfig.VERSION_NAME}).") },
            confirmButton = {
                TextButton(onClick = { updateHint = false; nav.reset(Screen.Settings) }) { Text("Zum Update") }
            },
            dismissButton = { TextButton(onClick = { updateHint = false }) { Text("Später") } },
        )
    }
    oldServer?.let { v ->
        AlertDialog(
            onDismissRequest = { oldServer = null },
            title = { Text("Server zu alt") },
            text = { Text("Dein Blossom-Server hat Version $v, die App braucht mindestens ${ServerVersion.MIN}. Bitte den Server aktualisieren, sonst fehlen Funktionen.") },
            confirmButton = { TextButton(onClick = { oldServer = null }) { Text("OK") } },
        )
    }

    val openWiki: (String) -> Unit = { target ->
        scope.launch {
            val hit = runCatching { c.api.search(target, "notes") }.getOrNull()
                ?.firstOrNull { it.kind == "note" && it.title.equals(target, ignoreCase = true) }
            nav.push(if (hit != null) Screen.Note(hit.id) else Screen.Search(target))
        }
    }
    val toast: (String) -> Unit = { msg -> scope.launch { snackbar.showSnackbar(msg) } }

    Scaffold(
        containerColor = Color.Transparent,
        snackbarHost = { SnackbarHost(snackbar) },
        bottomBar = {
            if (current !is Screen.NewNote) {
                NavigationBar(containerColor = Color(0xF0181B25)) {
                    val active = tabOf(current)
                    Tab.entries.forEach { tab ->
                        NavigationBarItem(
                            selected = tab == active,
                            onClick = {
                                when {
                                    tab == active && stack.size == 1 -> Unit
                                    else -> nav.reset(tab.root)
                                }
                            },
                            icon = { Icon(tab.icon, contentDescription = null) },
                            label = { Text(tab.label) },
                            colors = NavigationBarItemDefaults.colors(selectedIconColor = Rose, selectedTextColor = Rose),
                        )
                    }
                }
            }
        },
    ) { pad ->
        Box(Modifier.padding(bottom = pad.calculateBottomPadding())) {
            when (current) {
                is Screen.Folder -> FolderScreen(current.path, nav, toast)
                is Screen.Note -> NoteScreen(current.id, nav, openWiki, toast)
                is Screen.NewNote -> NoteEditorNew(current.folder, current.body, nav, toast)
                is Screen.Search -> SearchScreen(current.query, nav)
                Screen.Knowledge -> KnowledgeScreen(toast)
                Screen.Settings -> SettingsScreen(nav)
                Screen.Graph -> WebScreen("Graph", "graph", nav)
                Screen.Stats -> WebScreen("Statistik", "stats", nav)
                Screen.CodeList -> CodeListScreen(nav)
                is Screen.Code -> WebScreen("Code", current.page, nav)
            }
        }
    }
}

/**
 * Öffnet eine Seite der Webapp (Graph, Statistik) im Custom Tab. Dort gilt die Anmeldung
 * des Browsers; beim ersten Mal fragt die Webapp nach dem Google-Login.
 */
fun openWebPage(context: android.content.Context, page: String) {
    val url = android.net.Uri.parse(context.container.settings.server + "/" + page)
    val colors = androidx.browser.customtabs.CustomTabColorSchemeParams.Builder()
        .setToolbarColor(0xFF232634.toInt())
        .setNavigationBarColor(0xFF0D0F15.toInt())
        .build()
    runCatching {
        androidx.browser.customtabs.CustomTabsIntent.Builder()
            .setDefaultColorSchemeParams(colors)
            .setColorScheme(androidx.browser.customtabs.CustomTabsIntent.COLOR_SCHEME_DARK)
            .setShowTitle(true)
            .build()
            .launchUrl(context, url)
    }.onFailure { context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, url)) }
}
