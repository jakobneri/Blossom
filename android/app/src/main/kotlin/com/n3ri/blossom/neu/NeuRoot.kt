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
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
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
import androidx.compose.ui.semantics.contentDescription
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
 * Neue Oberfläche. Start und offenes Feld liegen auf einer gemeinsamen Bühne, damit sich die Felder
 * dazwischen bewegen. Die übrigen Bildschirme sind noch schlichte Listen.
 */
@Composable
fun NeuRoot(api: NeuApi, onClose: () -> Unit) = CompositionLocalProvider(
    LocalTextStyle provides LocalTextStyle.current.copy(fontFamily = BodyFamily, fontWeight = FontWeight.Medium),
) {
    var stack by rememberSaveable(
        stateSaver = listSaver<List<Ziel>, String>(save = { list -> list.map { it.key } }, restore = { Ziel.restore(it) }),
    ) { mutableStateOf(listOf<Ziel>(Ziel.Start)) }
    val store = remember(api) { Vorrat() }
    val stage = remember { StageState() }
    val query = rememberSaveable { mutableStateOf("") }
    val finder = remember(api) { Finder(query) }
    // Solange die neue Oberfläche nur aus der alten heraus zu öffnen ist, führt „Zurück“ vom Start dorthin.
    BackHandler { back(stack)?.let { stack = it } ?: onClose() }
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
        // Eigener Zustand je Ziel, sonst behielte ein Eintrag die Stelle des vorigen. Start, Feld und Leiste teilen die Bühne.
        key(if (target is Ziel.Feld || target == Ziel.Leiste) Ziel.Start.key else target.key) {
            Load(store, "fields", ground, { api.fields() }) { all ->
                fun paint(field: String?): Paint {
                    val tones = all.fields.find { it.id == field }?.tones ?: return ground
                    return if (dark) Paint(colorOf(tones.eveningLarge, ground.ground), colorOf(tones.textEvening, ground.ink))
                    else Paint(colorOf(tones.dayLarge, ground.ground), colorOf(tones.textDay, ground.ink))
                }
                when (target) {
                    Ziel.NichtZugeordnet ->
                        Load(store, "entries:unassigned", ground, { api.entries(EntryQuery(unassigned = true)) }) { page ->
                            Page(ground) {
                                Title(stringResource(R.string.neu_unassigned_title), ground)
                                Entries(page, ground, go)
                            }
                        }
                    is Ziel.Eintrag -> Entry(api, store, target, ground, ::paint)
                    // Die Einstellungen bekommen einen eigenen Bildschirm, bis dahin führt nichts dorthin.
                    is Ziel.Feld, Ziel.Start, Ziel.Leiste, Ziel.Einstellungen ->
                        Stage(api, store, all, ui, isEvening(ui.time, now), dark, target, stage, finder, ::paint, go)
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
private fun <T : Any> Load(
    store: Vorrat,
    name: String,
    paint: Paint,
    load: suspend () -> T,
    page: @Composable (@Composable () -> Unit) -> Unit = { Page(paint, content = it) },
    content: @Composable (T) -> Unit,
) {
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
        failed != null -> page {
            Text(LocalResources.current.failure(R.string.neu_load, failed), color = paint.ink, fontSize = 17.sp)
            Line(stringResource(R.string.neu_retry), paint) { attempt++ }
        }
        else -> page { Text(stringResource(R.string.neu_loading), color = paint.ink, fontSize = 17.sp) }
    }
}

@Composable
private fun Stage(
    api: NeuApi,
    store: Vorrat,
    all: FieldsResponse,
    ui: UiConfig,
    evening: Boolean,
    dark: Boolean,
    target: Ziel,
    state: StageState,
    finder: Finder,
    paint: (String?) -> Paint,
    go: (Ziel) -> Unit,
) {
    val resources = LocalResources.current
    val fields = remember(all, dark, resources) {
        all.fields.map { field ->
            val tones = field.tones
            val text = FieldText(
                name = field.name,
                freshText = if (field.newEntries > 0) resources.getString(R.string.neu_new_count, field.newEntries) else "",
                newest = field.newest,
                topics = field.topics.map { it.name },
            )
            val ink = colorOf(if (dark) tones.textEvening else tones.textDay, if (dark) Color.White else Color.Black)
            val color = colorOf(if (dark) tones.evening else tones.day, Color.Gray)
            StageField(field.id, text, Weighted(field.weightDay, field.weightEvening, field.usage), color, colorOf(if (dark) tones.eveningLarge else tones.dayLarge, color), ink)
        }
    }
    val colors = remember(ui.colors, dark) {
        StageColors(
            dot = colorOf(if (dark) ui.colors.dotDark else ui.colors.dot, if (dark) Color.White else Color.Black),
            dotInk = if (dark) Color.Black else Color.White,
            fresh = colorOf(if (dark) ui.colors.newDark else ui.colors.new, Color.White),
            freshInk = Color(0xFF0A0A0A),
        )
    }
    val open = (target as? Ziel.Feld)?.let { wanted -> all.fields.indexOfFirst { it.id == wanted.id } } ?: -1
    Bars(paint(all.fields.getOrNull(open)?.id ?: all.fields.firstOrNull()?.id).ink)
    FieldStage(
        fields = fields,
        ui = ui,
        evening = evening,
        colors = colors,
        open = open,
        onOpen = { go(if (it < 0) Ziel.Start else Ziel.Feld(all.fields[it].id)) },
        onEntry = { go(Ziel.Eintrag(it.kind, it.id)) },
        onHint = { go(Ziel.NichtZugeordnet) },
        labels = StageLabels(
            field = { field -> listOf(field.text.name, field.text.freshText).filter { it.isNotEmpty() }.joinToString(", ") },
            dot = stringResource(R.string.neu_search),
            hint = if (all.unassigned.entries > 0) stringResource(R.string.neu_unassigned, all.unassigned.entries) else "",
            placeholder = stringResource(R.string.neu_search),
            copied = stringResource(R.string.neu_copied),
        ),
        onDot = {
            finder.focus = true
            go(Ziel.Leiste)
        },
        search = if (target == Ziel.Leiste) finder.shown(api, all, go) else null,
        state = state,
    ) { index, heading, below ->
        val field = all.fields[index]
        val own = paint(field.id)
        val scroll = rememberScrollState()
        val sheet: @Composable (@Composable () -> Unit) -> Unit = { content ->
            Column(Modifier.fillMaxSize().verticalScroll(scroll).padding(bottom = below.dp)) {
                PageHeading(field.name, heading, own.ink, ui.fonts.heading, Modifier.semantics { heading(); contentDescription = field.name })
                Column(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).padding(horizontal = 18.dp)) { content() }
            }
        }
        Load(store, "entries:${field.id}", own, { api.entries(EntryQuery(field = field.id)) }, sheet) { page -> sheet { Entries(page, own, go) } }
    }
}

/** Eingabe und letzte Antwort der Suche. Bleibt beim Öffnen eines Treffers und beim Schließen der Leiste stehen. */
private class Finder(query: MutableState<String>) {
    var query by query
    /** Letzte Antwort und die Eingabe, zu der sie gehört. */
    var answer by mutableStateOf<Pair<String, FieldSearch>?>(null)
    var error by mutableStateOf<ApiError?>(null)
    var focus by mutableStateOf(false)

    @Composable
    fun shown(api: NeuApi, all: FieldsResponse, go: (Ziel) -> Unit): Search {
        val wanted = query.trim()
        // Auch nach der Rückkehr von einem Eintrag oder neuen Zahlen der Felder wird neu gesucht.
        LaunchedEffect(api, wanted, all) {
            error = null
            if (wanted.isEmpty()) {
                answer = null
                return@LaunchedEffect
            }
            if (answer?.first != wanted) delay(200)
            try {
                val found = api.search(wanted)
                // Gleiches nicht noch einmal setzen, sonst blendet der Text aus und wieder ein.
                if (answer != wanted to found) answer = wanted to found
            } catch (e: ApiError) {
                answer = null
                error = e
            }
        }
        val resources = LocalResources.current
        val results = answer?.second
        val current = results.takeIf { answer?.first == wanted }
        val loose = results?.groups?.find { it.field == null }?.takeIf { it.hits.isNotEmpty() }
        return Search(
            value = query,
            results = results,
            message = error?.let { resources.failure(R.string.neu_search, it) }
                ?: if (current != null && current.groups.all { it.hits.isEmpty() }) stringResource(R.string.neu_nothing_found) else "",
            groups = listOfNotNull(
                loose?.let { group ->
                    val hit = group.hits.first()
                    BarGroup(
                        stringResource(R.string.neu_unassigned_title),
                        listOf(BarLink(hit.title) { go(Ziel.Eintrag(hit.kind, hit.id)) }),
                        if (group.total > 1) BarLink(stringResource(R.string.neu_more, group.total - 1)) { go(Ziel.NichtZugeordnet) } else null,
                    )
                },
            ),
            focus = focus,
            onFocused = { focus = false },
            onChange = { query = it },
            // Eine Antwort auf eine ältere Eingabe öffnet nichts.
            onSubmit = { current?.best?.let { go(Ziel.Eintrag(it.kind, it.id)) } },
        )
    }
}

/** Zahl und Zeilen einer Liste von Einträgen. */
@Composable
private fun Entries(page: EntryPage, paint: Paint, go: (Ziel) -> Unit) {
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
private fun Bars(ink: Color) {
    val activity = LocalActivity.current as? ComponentActivity
    val lightInk = ink == Color.White
    LaunchedEffect(activity, lightInk) { activity?.barsFor(lightInk) }
}

@Composable
private fun Page(paint: Paint, content: @Composable () -> Unit) {
    Bars(paint.ink)
    Box(Modifier.fillMaxSize().background(paint.ground)) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).safeDrawingPadding().padding(18.dp)) { content() }
    }
}

@Composable
private fun Title(text: String, paint: Paint) = Text(
    text,
    Modifier.padding(bottom = 16.dp).semantics { heading() },
    color = paint.ink,
    fontFamily = HeadingFamily,
    fontSize = 32.sp,
    lineHeight = 34.sp,
    fontWeight = FontWeight.Bold,
)

/** Antippbare Zeile, mindestens 48 dp hoch. [mark] steht weiß dahinter. */
@Composable
private fun Line(text: String, paint: Paint, mark: String? = null, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick)
        .heightIn(min = 48.dp).padding(vertical = 10.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(text, Modifier.weight(1f, fill = false), color = paint.ink, fontSize = 20.sp, lineHeight = 23.sp, fontWeight = FontWeight.Bold)
    if (mark != null) {
        Text(mark, Modifier.padding(start = 12.dp).background(Color.White).padding(horizontal = 6.dp), color = Color.Black, fontSize = 15.sp)
    }
}
