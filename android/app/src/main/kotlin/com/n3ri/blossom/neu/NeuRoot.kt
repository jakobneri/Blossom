package com.n3ri.blossom.neu

import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.R
import java.time.LocalTime
import kotlinx.coroutines.delay

/** Untergrund und Schrift eines Bildschirms. */
private data class Paint(val ground: Color, val ink: Color)

private fun colorOf(hex: String, fallback: Color) =
    runCatching { Color(android.graphics.Color.parseColor(hex)) }.getOrDefault(fallback)

/** Zuletzt Geladenes je Schlüssel, damit beim Zurückgehen nichts flackert. */
private class Vorrat { val values = mutableStateMapOf<String, Any>() }

/**
 * Neue Oberfläche. Die Bildschirme sind vorläufig: schlichte Listen, damit Wege, Laden und Fehler
 * stehen. Die Felder um den Punkt kommen nach der Messung auf einem Gerät.
 */
@Composable
fun NeuRoot(api: NeuApi, onClose: () -> Unit) {
    var stack by rememberSaveable(
        stateSaver = listSaver<List<Ziel>, String>(save = { list -> list.map { it.key } }, restore = { Ziel.restore(it) }),
    ) { mutableStateOf(listOf<Ziel>(Ziel.Start)) }
    val store = remember(api) { Vorrat() }
    BackHandler(stack.size > 1) { stack = back(stack) ?: stack }
    val activity = LocalActivity.current as? ComponentActivity
    // Die alte Oberfläche ist immer dunkel.
    DisposableEffect(activity) { onDispose { activity?.barsFor(lightInk = true) } }

    val now by minuteOfDay()
    val systemDark = isSystemInDarkTheme()
    val go: (Ziel) -> Unit = { stack = open(stack, it) }
    val plain = isDark(DEFAULT_UI.time, now, systemDark).let { if (it) Paint(Color.Black, Color.White) else Paint(Color.White, Color.Black) }

    Load(store, "ui", plain, { api.ui() }) { ui ->
        val dark = isDark(ui.time, now, systemDark)
        val dot = colorOf(if (dark) ui.colors.dotDark else ui.colors.dot, Color.Black)
        val ground = Paint(dot, if (dark) Color.Black else Color.White)
        val target = stack.last()
        // Eigener Zustand je Ziel, sonst behielte ein Eintrag die Stelle des vorigen.
        key(target.key) {
            Load(store, "fields", ground, { api.fields() }) { all ->
                fun paint(field: String?): Paint {
                    val tones = all.fields.find { it.id == field }?.tones ?: return ground
                    return if (dark) Paint(colorOf(tones.eveningLarge, ground.ground), colorOf(tones.textEvening, ground.ink))
                    else Paint(colorOf(tones.dayLarge, ground.ground), colorOf(tones.textDay, ground.ink))
                }
                when (target) {
                    is Ziel.Feld -> {
                        val name = all.fields.find { it.id == target.id }?.name.orEmpty()
                        Entries(api, store, name, EntryQuery(field = target.id), paint(target.id), go)
                    }
                    Ziel.NichtZugeordnet ->
                        Entries(api, store, stringResource(R.string.neu_unassigned_title), EntryQuery(unassigned = true), ground, go)
                    is Ziel.Eintrag -> Entry(api, store, target, ground, ::paint)
                    // Leiste und Einstellungen bekommen eigene Bildschirme, bis dahin führt nichts dorthin.
                    Ziel.Start, Ziel.Leiste, Ziel.Einstellungen -> Start(all, dark, ground, go, onClose)
                }
            }
        }
    }
}

@Composable
private fun minuteOfDay() = remember { mutableIntStateOf(LocalTime.now().run { hour * 60 + minute }) }.also { state ->
    LaunchedEffect(Unit) {
        while (true) {
            val time = LocalTime.now()
            state.intValue = time.hour * 60 + time.minute
            delay((60 - time.second) * 1000L)
        }
    }
}

/** Zeigt Bekanntes sofort und lädt im Hintergrund nach. Ein Fehler zählt nur, solange es nichts zu zeigen gibt. */
@Composable
private fun <T : Any> Load(store: Vorrat, name: String, paint: Paint, load: suspend () -> T, content: @Composable (T) -> Unit) {
    var attempt by remember(name) { mutableIntStateOf(0) }
    var error by remember(name) { mutableStateOf<ApiError?>(null) }
    LaunchedEffect(store, name, attempt) {
        error = null
        try {
            store.values[name] = load()
        } catch (e: ApiError) {
            error = e
        }
    }
    @Suppress("UNCHECKED_CAST")
    val value = store.values[name] as T?
    val failed = error
    when {
        value != null -> content(value)
        failed != null -> Page(paint) {
            Text(LocalResources.current.failure(R.string.neu_load, failed), color = paint.ink, fontSize = 17.sp)
            Line(stringResource(R.string.neu_retry), paint) { attempt++ }
        }
        else -> Page(paint) { Text(stringResource(R.string.neu_loading), color = paint.ink, fontSize = 17.sp) }
    }
}

@Composable
private fun Start(all: FieldsResponse, dark: Boolean, ground: Paint, go: (Ziel) -> Unit, onClose: () -> Unit) = Page(ground, edge = 0) {
    for (field in all.fields) {
        val tones = field.tones
        val paint = if (dark) Paint(colorOf(tones.evening, ground.ground), colorOf(tones.textEvening, ground.ink))
        else Paint(colorOf(tones.day, ground.ground), colorOf(tones.textDay, ground.ink))
        val fresh = if (field.newEntries > 0) stringResource(R.string.neu_new_count, field.newEntries) else null
        Line(field.name, paint, fresh, size = 32, edge = 18) { go(Ziel.Feld(field.id)) }
    }
    if (all.unassigned.entries > 0) {
        Line(stringResource(R.string.neu_unassigned, all.unassigned.entries), ground, edge = 18) { go(Ziel.NichtZugeordnet) }
    }
    Line(stringResource(R.string.neu_debug_close), ground, edge = 18, onClick = onClose)
}

@Composable
private fun Entries(api: NeuApi, store: Vorrat, title: String, query: EntryQuery, paint: Paint, go: (Ziel) -> Unit) =
    Load(store, "entries:$query", paint, { api.entries(query) }) { page ->
        Page(paint) {
            Title(title, paint)
            val count = page.total.toInt()
            Text(
                if (count == 0) stringResource(R.string.neu_empty) else pluralStringResource(R.plurals.neu_entries, count, count),
                color = paint.ink,
                fontSize = 17.sp,
            )
            for (entry in page.items) {
                val fresh = if (entry.isNew) stringResource(R.string.neu_new) else null
                Line(entry.title, paint, fresh) { go(Ziel.Eintrag(entry.kind, entry.id)) }
            }
        }
    }

@Composable
private fun Entry(api: NeuApi, store: Vorrat, target: Ziel.Eintrag, ground: Paint, paint: (String?) -> Paint) =
    Load(store, target.key, ground, { api.entry(target.kind, target.id) }) { entry ->
        val own = paint(entry.placement?.field)
        // Gelesen, sobald der Text zu sehen ist. Klappt es nicht, bleibt der Eintrag neu.
        LaunchedEffect(entry.id, entry.version) {
            if (entry.isNew) runCatchingApi { api.markRead(listOf(ReadItem(entry.kind, entry.id, entry.version))) }
        }
        Page(own) {
            Title(entry.title, own)
            Text(entry.text, color = own.ink, fontSize = 17.sp, lineHeight = 25.sp)
        }
    }

private suspend fun runCatchingApi(block: suspend () -> Unit) {
    try {
        block()
    } catch (_: ApiError) {
    }
}

/** Zeichen in Status- und Navigationsleiste passend zum Untergrund. */
private fun ComponentActivity.barsFor(lightInk: Boolean) {
    val clear = Color.Transparent.toArgb()
    val bars = if (lightInk) SystemBarStyle.dark(clear) else SystemBarStyle.light(clear, clear)
    enableEdgeToEdge(bars, bars)
}

@Composable
private fun Page(paint: Paint, edge: Int = 18, content: @Composable () -> Unit) {
    val activity = LocalActivity.current as? ComponentActivity
    val lightInk = paint.ink == Color.White
    LaunchedEffect(activity, lightInk) { activity?.barsFor(lightInk) }
    Box(Modifier.fillMaxSize().background(paint.ground)) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).safeDrawingPadding().padding(horizontal = edge.dp, vertical = edge.dp)) { content() }
    }
}

@Composable
private fun Title(text: String, paint: Paint) = Text(
    text,
    Modifier.padding(bottom = 16.dp).semantics { heading() },
    color = paint.ink,
    fontSize = 32.sp,
    lineHeight = 34.sp,
    fontWeight = FontWeight.Bold,
)

/** Antippbare Zeile, mindestens 48 dp hoch. [mark] steht weiß dahinter. */
@Composable
private fun Line(text: String, paint: Paint, mark: String? = null, size: Int = 20, edge: Int = 0, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().background(paint.ground).clickable(role = Role.Button, onClick = onClick)
        .heightIn(min = 48.dp).padding(horizontal = edge.dp, vertical = 10.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(text, Modifier.weight(1f, fill = false), color = paint.ink, fontSize = size.sp, lineHeight = (size * 1.15).sp, fontWeight = FontWeight.Bold)
    if (mark != null) {
        Text(mark, Modifier.padding(start = 12.dp).background(Color.White).padding(horizontal = 6.dp), color = Color.Black, fontSize = 15.sp)
    }
}
