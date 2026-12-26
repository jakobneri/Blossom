package com.n3ri.blossom.neu

import androidx.activity.ComponentActivity
import kotlinx.serialization.json.JsonElement
import kotlinx.coroutines.launch
import kotlinx.coroutines.CoroutineScope
import com.n3ri.blossom.data.UuidV7
import com.n3ri.blossom.data.BlossomJson
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.foundation.text.BasicTextField
import android.content.res.Resources
import android.content.Context
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.Icons
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.height
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.layout.Layout
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.mutableLongStateOf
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
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.border
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.R
import java.time.LocalTime
import kotlinx.coroutines.delay

/** Untergrund und Schrift eines Bildschirms. */
internal data class Paint(val ground: Color, val ink: Color)

internal fun colorOf(hex: String, fallback: Color) =
    runCatching { Color(android.graphics.Color.parseColor(hex)) }.getOrDefault(fallback)

/** Zuletzt Geladenes je Schlüssel, damit beim Zurückgehen nichts flackert. */
internal class Vorrat {
    val values = mutableStateMapOf<String, Any>()
    /** Zählt hoch, wenn sich Einträge geändert haben: Gezeigtes bleibt stehen und lädt im Hintergrund nach. */
    var stamp by mutableIntStateOf(0)
}

/**
 * Neue Oberfläche. Start und offenes Feld liegen auf einer gemeinsamen Bühne, damit sich die Felder
 * dazwischen bewegen. Die übrigen Bildschirme sind noch schlichte Listen.
 */
@Composable
fun NeuRoot(api: NeuApi, bereich: Bereich, onClose: () -> Unit) {
    // Jeder Workspace hat seinen eigenen Zustand: Wer wechselt, sieht nichts vom vorigen.
    val workspace = bereich.current
    key(workspace) { NeuRoot(api, bereich, workspace, onClose) }
}

@Composable
private fun NeuRoot(api: NeuApi, bereich: Bereich, workspace: String?, onClose: () -> Unit) = CompositionLocalProvider(
    LocalTextStyle provides LocalTextStyle.current.copy(fontFamily = BodyFamily, fontWeight = FontWeight.Medium),
    LocalReadOnly provides bereich.readOnly,
) {
    var stack by rememberSaveable(
        stateSaver = listSaver<List<Ziel>, String>(save = { list -> list.map { it.key } }, restore = { Ziel.restore(it) }),
    ) { mutableStateOf(listOf<Ziel>(Ziel.Start)) }
    val store = remember(api) { Vorrat() }
    val stage = remember { StageState() }
    val query = rememberSaveable { mutableStateOf("") }
    // Der Scope gehört der ganzen Oberfläche: Zuordnen und Speichern laufen weiter, auch wenn der Bildschirm, der sie auslöste, schon zu ist.
    val scope = rememberCoroutineScope()
    val finder = remember(api) { Finder(query, bereich, scope) }
    // Name und Rolle der Workspaces: beim Start und nach Änderungen neu, sonst gilt der letzte bekannte Stand.
    LaunchedEffect(api, store.stamp) {
        try { bereich.learn(api.workspaces()) } catch (_: ApiError) { }
    }
    // „Zurück“ vom Start ruft [onClose] auf.
    BackHandler { back(stack)?.let { stack = it } ?: onClose() }
    val activity = LocalActivity.current as? ComponentActivity
    // Die alte Oberfläche ist immer dunkel.
    DisposableEffect(activity) { onDispose { activity?.barsFor(lightInk = true) } }

    val now by minuteOfDay()
    val systemDark = isSystemInDarkTheme()
    val go: (Ziel) -> Unit = { stack = open(stack, it) }
    val pop = { stack = back(stack) ?: stack }
    val plain = isDark(DEFAULT_UI.time, now, systemDark).let { if (it) Paint(Color.Black, Color.White) else Paint(Color.White, Color.Black) }
    val personal = stringResource(R.string.neu_area_personal)
    val area = BereichZeile(workspace, bereich.name(personal) ?: "…", workspace != null, bereich.readOnly) { go(Ziel.Bereiche) }

    CompositionLocalProvider(LocalBereich provides area) { Load(store, "ui", plain, { api.ui() }) { ui ->
        val dark = isDark(ui.time, now, systemDark)
        val dot = colorOf(if (dark) ui.colors.dotDark else ui.colors.dot, Color.Black)
        val ground = Paint(dot, if (dark) Color.Black else Color.White)
        val target = stack.last()
        // Eigener Zustand je Ziel, sonst behielte ein Eintrag die Stelle des vorigen. Start, Feld und Leiste teilen die Bühne.
        if (target == Ziel.Bereiche) Bereiche(bereich, ground, pop) else key(if (target is Ziel.Feld || target == Ziel.Leiste) Ziel.Start.key else target.key) {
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
                    Ziel.Einstellungen -> Einstellungen(api, store, ui, ground, go)
                    Ziel.Team -> Team(api, store, ground, ::paint)
                    Ziel.Threads -> Threads(api, store, ground, go)
                    is Ziel.Thread -> ThreadSeite(api, store, target.id, ground)
                    Ziel.Felder -> Felder(api, store, ui, ground)
                    Ziel.Sichern -> Sichern(api, store, ground)
                    Ziel.Agenten -> Agenten(api, store, ui, ground)
                    Ziel.Papierkorb -> Papierkorb(api, store, ground, ::paint)
                    is Ziel.Code -> Code(api, store, target.query, ground)
                    is Ziel.Wege -> Wege(api, store, target.id, ground, go)
                    is Ziel.Eintrag -> Entry(api, store, target, ground, ::paint, finder, go, pop)
                    Ziel.Wohin -> {
                        val choice = finder.choice
                        // Nach einem Neustart oder wenn nichts zu wählen ist, bleibt bei „Wohin“ nichts zu tun.
                        if (choice == null) LaunchedEffect(Unit) { pop() }
                        else {
                            finder.attach(api, store, all, ui, go)
                            Wohin(all, choice, finder, ground, ::paint, pop)
                        }
                    }
                    is Ziel.Feld, Ziel.Start, Ziel.Leiste ->
                        Stage(api, store, all, ui, isEvening(ui.time, now), dark, target, stage, finder, ::paint, go, pop)
                }
            }
        }
    } }
}

/** Die Wahl zwischen „Persönlich“ und den Teams. Danach beginnt die Oberfläche im gewählten Workspace am Start. */
@Composable
private fun Bereiche(bereich: Bereich, ground: Paint, pop: () -> Unit) {
    val all = bereich.known
    BackHandler { pop() }
    Page(ground) {
        Title(stringResource(R.string.neu_area_title), ground)
        Text(stringResource(R.string.neu_area_hint), Modifier.padding(bottom = 12.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        Option(stringResource(R.string.neu_area_personal), bereich.current == null, ground) { if (bereich.current != null) bereich.choose(null) else pop() }
        for (team in all.filter { it.kind == "team" }) {
            val label = stringResource(R.string.neu_team_member, team.name, stringResource(roleLabel(team.role)))
            Option(label, bereich.current == team.id, ground) { if (bereich.current != team.id) bereich.choose(team.id) else pop() }
        }
        if (all.none { it.kind == "team" }) Text(stringResource(R.string.neu_area_none), Modifier.padding(top = 12.dp), color = ground.ink, fontSize = 17.sp)
        Box(Modifier.padding(top = 16.dp)) { Knopf(stringResource(R.string.neu_cancel_button), ground, onClick = pop) }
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
internal fun <T : Any> Load(
    store: Vorrat,
    name: String,
    paint: Paint,
    load: suspend () -> T,
    page: @Composable (@Composable () -> Unit) -> Unit = { Page(paint, content = it) },
    content: @Composable (T) -> Unit,
) {
    var attempt by remember(name) { mutableIntStateOf(0) }
    var error by remember(name) { mutableStateOf<ApiError?>(null) }
    LaunchedEffect(store, name, attempt, store.stamp) {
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
            Knopf(stringResource(R.string.neu_retry), paint, primary = true) { attempt++ }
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
    pop: () -> Unit,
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
        search = when {
            target == Ziel.Leiste -> finder.shown(api, store, all, ui, go)
            else -> null
        },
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

/** Was nach Speichern, Zuordnen oder Rückgängig unter der Leiste steht. */
private sealed interface Notice {
    data class Saved(val entry: EntryDetail, val place: String?, val others: List<Suggestion>) : Notice
    data class Moved(val count: Int, val place: String?, val undo: JsonElement, val offer: NewRule?) : Notice
    data class Rule(val word: String, val place: String?) : Notice
    data object Undone : Notice
    data object Queued : Notice
    data object MoveQueued : Notice
    data class MoveDropped(val count: Int) : Notice
    data object Arrived : Notice
    data class Failed(val action: Int, val error: Throwable) : Notice
}

/** Was in „Wohin mit …?“ zugeordnet wird: ein [draft], der noch nicht gespeichert ist, oder vorhandene [items]. */
private class Choice(val title: String, val draft: String?, val items: List<AssignItem>, val suggestion: Suggestion?, val placement: Placement? = null)

/**
 * Eingabe und letzte Antwort der Suche, dazu Speichern und Zuordnen. Bleibt beim Öffnen eines Treffers und beim
 * Schließen der Leiste stehen.
 */
private class Finder(query: MutableState<String>, private val bereich: Bereich, private val scope: CoroutineScope) {
    var query by query
    /** Letzte Antwort und die Eingabe, zu der sie gehört. */
    var answer by mutableStateOf<Pair<String, FieldSearch>?>(null)
    var error by mutableStateOf<ApiError?>(null)
    var codeHits by mutableStateOf<Pair<String, List<CodeHit>>?>(null)
    var focus by mutableStateOf(false)
    /** Der Filter in „Wohin mit …?“. */
    var pick by mutableStateOf("")
    var notice by mutableStateOf<Notice?>(null)
    var busy by mutableStateOf(false)
    var choice by mutableStateOf<Choice?>(null)
        private set
    /** Vorschlag und der Text, zu dem er gehört. */
    var suggested by mutableStateOf<Pair<String, SuggestResponse?>?>(null)

    // Wird bei jedem Zusammensetzen aktualisiert, damit die Aktionen den aktuellen Stand sehen.
    private var api: NeuApi? = null
    private var store: Vorrat? = null
    private var fields: List<Field> = emptyList()
    private var filing = "auto"
    private var context: Context? = null
    private var go: (Ziel) -> Unit = {}
    /** Bleibt gleich, bis der Eintrag angekommen ist: ein zweiter Versuch darf nichts doppelt anlegen. */
    private var pendingId: String? = null

    private fun placeOf(placement: Placement?) =
        placement?.let { it.topic?.name ?: fields.find { f -> f.id == it.field }?.name }

    private fun launch(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try { work() } finally { busy = false }
        }
    }

    private fun changed() { store?.let { it.stamp++ } }

    private fun saved(draft: String, target: Target?) = launch {
        val api = api ?: return@launch
        if (bereich.readOnly) return@launch
        val workspace = bereich.current
        val id = pendingId ?: UuidV7.generate().also { pendingId = it }
        val split = splitNote(draft)
        // Der Workspace gilt von hier an für diesen Eintrag, auch wenn er in der Warteschlange liegt und inzwischen gewechselt wird.
        val entry = NewEntry(id = id, text = split.text, title = split.title, target = target, workspace = workspace)
        try {
            val result = api.save(entry)
            pendingId = null; query = ""; choice = null
            notice = Notice.Saved(result.entry, placeOf(result.entry.placement), result.alternatives)
            changed()
        } catch (e: ApiError) {
            when (e.status) {
                ApiError.OFFLINE -> context?.let { c ->
                    Warteschlange.of(c).add(entry)
                    Warteschlange.schedule(c)
                    pendingId = null; query = ""; choice = null
                    notice = Notice.Queued
                } ?: run { notice = Notice.Failed(R.string.neu_save, e) }
                // Schon angekommen, etwa weil die Antwort beim ersten Versuch verloren ging.
                409 -> { pendingId = null; query = ""; choice = null; notice = Notice.Arrived; changed() }
                else -> notice = Notice.Failed(R.string.neu_save, e)
            }
        }
    }

    private fun assigned(request: AssignRequest) = launch {
        val api = api ?: return@launch
        if (bereich.readOnly) return@launch
        val workspace = bereich.current
        try {
            val res = api.assignIn(workspace, request)
            val places = res.items.map { placeOf(it.placement) }.toSet()
            notice = Notice.Moved(res.items.size, places.singleOrNull(), res.undo, res.ruleOffer)
            choice = null
            changed()
        } catch (e: ApiError) {
            val c = context
            if (e.status == ApiError.OFFLINE && c != null) {
                Verschiebungen.of(c).add(QueuedMove(UuidV7.generate(), request, workspace))
                Warteschlange.schedule(c)
                choice = null
                notice = Notice.MoveQueued
            } else notice = Notice.Failed(R.string.neu_assign, e)
        }
    }

    private fun targetOf(target: Target) = BlossomJson.encodeToJsonElement(Target.serializer(), target)

    /** „Wohin mit …?“ für [wanted] öffnen. */
    fun choose(wanted: Choice) { choice = wanted; pick = ""; focus = true }

    fun clearNotice() { notice = null }

    /** Meldung für die Eintragsseite: nur, was dort geschehen ist, samt Rückgängig und Regel. */
    fun entryNotice(r: Resources, go: (Ziel) -> Unit): Pair<String, List<BarLink>>? {
        val n = notice ?: return null
        if (n is Notice.Saved || n is Notice.Queued || n is Notice.MoveQueued || n is Notice.MoveDropped || n is Notice.Arrived) return null
        val group = noticeGroup(n, r, go)
        return noticeLine(n, r) to (group?.items.orEmpty() + listOfNotNull(group?.more))
    }

    /** Ein Ziel in „Wohin mit …?“ ist gewählt. */
    fun choose(target: Target, leave: () -> Unit) {
        val c = choice ?: return
        if (c.draft != null) saved(c.draft, target) else assigned(AssignRequest(c.items, targetOf(target)))
        leave()
    }

    /** „Später zuordnen“: der Server legt den Eintrag ab, wo er will, oder lässt ihn offen. */
    fun later(leave: () -> Unit) {
        choice?.draft?.let { saved(it, null) }
        leave()
    }

    private fun ask(draft: String) {
        val title = splitNote(draft).title ?: draft.trim().lines().first()
        scope.launch {
            val known = suggested?.takeIf { it.first == draft.trim() }
            val suggestion = if (filing == "auto") null else if (known != null) known.second?.suggestion else try {
                val split = splitNote(draft)
                api?.suggest(split.text, split.title)?.suggestion
            } catch (_: ApiError) {
                null
            }
            if (filing == "auto" || !mustAsk(filing, suggestion)) saved(draft, null)
            else {
                choice = Choice(title, draft, emptyList(), suggestion)
                go(Ziel.Wohin)
            }
        }
    }

    @Composable
    fun shown(api: NeuApi, store: Vorrat, all: FieldsResponse, ui: UiConfig, go: (Ziel) -> Unit): Search {
        this.api = api; this.store = store; this.fields = all.fields; this.filing = ui.filing.mode; this.go = go
        context = LocalContext.current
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
        // Eine wartende Zuordnung, die der Server später abgelehnt hat, wird einmal gemeldet.
        LaunchedEffect(Unit) {
            val dropped = context?.let { Verschiebungen.of(it).takeDropped() } ?: 0
            if (dropped > 0 && notice == null) notice = Notice.MoveDropped(dropped)
        }
        // Code-Treffer: fehlt der Graph oder das Recht, fehlen nur diese Treffer.
        LaunchedEffect(api, wanted) {
            val q = codeQuery(wanted)
            if (q == null) {
                codeHits = null
                return@LaunchedEffect
            }
            if (codeHits?.first != wanted) delay(300)
            codeHits = wanted to try { api.symbols(q) } catch (_: ApiError) { emptyList() }
        }
        val resources = LocalResources.current
        val results = answer?.second
        val current = results.takeIf { answer?.first == wanted }
        val code = codeHits?.takeIf { it.first == wanted }?.second.orEmpty().takeIf { showsCode(wanted, it, current) }.orEmpty()
        val drafting = !LocalReadOnly.current && isDrafting(wanted, current)
        // Der Vorschlag kommt 300 ms nach der letzten Taste; bis dahin bleibt der letzte stehen.
        LaunchedEffect(api, wanted, drafting) {
            // Entscheidet Blossom allein, braucht es keinen Vorschlag vom Server.
            if (!drafting || wanted.length < 2 || ui.filing.mode == "auto") {
                suggested = null
                return@LaunchedEffect
            }
            delay(300)
            val split = splitNote(wanted)
            suggested = wanted to try { api.suggest(split.text, split.title) } catch (_: ApiError) { null }
        }
        val suggest = suggested?.takeIf { drafting && it.first == wanted }?.second
        val loose = results?.groups?.find { it.field == null }?.takeIf { it.hits.isNotEmpty() }
        val notice = notice.takeIf { wanted.isEmpty() }
        // Was noch nicht gesendet ist, steht in der leeren Leiste, bis es angekommen ist.
        val context = LocalContext.current
        val waiting = remember(this.notice, busy) { waitingCount(context) }
        val note = notice?.let { noticeLine(it, resources) }
        return Search(
            value = query,
            results = results,
            message = error?.let { resources.failure(R.string.neu_search, it) }
                ?: note
                ?: if (busy) stringResource(R.string.neu_saving)
                else if (drafting && ui.filing.mode != "auto" && suggested?.first == wanted) draftLine(suggest, ui.filing.mode, resources)
                else if (wanted.isEmpty() && waiting > 0) pluralStringResource(R.plurals.neu_waiting, waiting, waiting)
                else if (current != null && current.groups.all { it.hits.isEmpty() }) stringResource(R.string.neu_nothing_found) else "",
            groups = listOfNotNull(
                noticeGroup(notice, resources, go),
                // Mit leerer Leiste stehen die Befehle da.
                if (wanted.isEmpty() && notice == null) BarGroup(
                    "",
                    listOf(
                        BarLink(resources.getString(R.string.neu_code_title), CodeSymbol) { go(Ziel.Wege()) },
                        BarLink(resources.getString(R.string.neu_trash_title), TrashSymbol) { go(Ziel.Papierkorb) },
                        BarLink(resources.getString(R.string.neu_settings_title), SettingsSymbol) { go(Ziel.Einstellungen) },
                    ),
                    null,
                ) else null,
                if (code.isNotEmpty()) BarGroup(
                    stringResource(R.string.neu_code_title),
                    code.take(3).map { hit -> BarLink(hit.label) { go(Ziel.Code(wanted)) } },
                    if (code.size > 3) BarLink(stringResource(R.string.neu_more, code.size - 3)) { go(Ziel.Code(wanted)) } else null,
                ) else null,
                loose?.let { group ->
                    val hit = group.hits.first()
                    BarGroup(
                        stringResource(R.string.neu_unassigned_title),
                        listOf(BarLink(hit.title) { go(Ziel.Eintrag(hit.kind, hit.id)) }),
                        if (group.total > 1) BarLink(stringResource(R.string.neu_more, group.total - 1)) { go(Ziel.NichtZugeordnet) } else null,
                    )
                },
            ),
            drafting = drafting,
            suggest = suggest,
            aims = if (drafting) {
                val here = resources.getString(R.string.neu_here)
                val first = suggest?.suggestion?.topic?.id
                // Das vorgeschlagene Thema steht zuerst.
                all.fields.map { f -> aimsOf(f, here).sortedBy { it.target.topic != first } }
            } else null,
            onAim = { aim -> saved(query, aim.target) },
            focus = focus,
            onFocused = { focus = false },
            onChange = { query = it; pendingId = null; this.notice = null },
            onSubmit = {
                // Eine Antwort auf eine ältere Eingabe öffnet nichts.
                val best = current?.best
                if (wanted.isEmpty()) Unit
                else if (!isNote(wanted) && best != null) go(Ziel.Eintrag(best.kind, best.id))
                else ask(query)
            },
        )
    }

    /** Verbindet die Liste „Wohin mit …?“ mit Server, Feldern und Navigation, damit ein Tipp zuordnen kann. */
    @Composable
    fun attach(api: NeuApi, store: Vorrat, all: FieldsResponse, ui: UiConfig, go: (Ziel) -> Unit) {
        this.api = api; this.store = store; this.fields = all.fields; this.filing = ui.filing.mode; this.go = go
        context = LocalContext.current
    }

    /** Was Enter mit dem Getippten tut: dort speichern, wo der Vorschlag es hinlegt, oder fragen. */
    private fun draftLine(suggest: SuggestResponse?, mode: String, r: Resources): String {
        val first = suggest?.suggestion
        if (mustAsk(mode, first) || first == null) return r.getString(R.string.neu_save_ask)
        val place = first.topic?.name ?: fields.find { it.id == first.field }?.name ?: return r.getString(R.string.neu_save_ask)
        return r.getString(R.string.neu_save_in, place)
    }

    private fun noticeLine(n: Notice, r: Resources): String = when (n) {
        is Notice.Saved -> n.place?.let { r.getString(R.string.neu_saved_in, it) } ?: r.getString(R.string.neu_saved)
        is Notice.Moved -> if (n.count == 1) n.place?.let { r.getString(R.string.neu_placed_one, it) } ?: r.getString(R.string.neu_moved_one)
        else r.getString(R.string.neu_placed_many, n.count)
        is Notice.Rule -> n.place?.let { r.getString(R.string.neu_rule_done_place, n.word, it) } ?: r.getString(R.string.neu_rule_done, n.word)
        Notice.Undone -> r.getString(R.string.neu_undone)
        Notice.Queued -> r.getString(R.string.neu_queued)
        Notice.MoveQueued -> r.getString(R.string.neu_move_queued)
        is Notice.MoveDropped -> r.getQuantityString(R.plurals.neu_move_dropped, n.count, n.count)
        Notice.Arrived -> r.getString(R.string.neu_saved)
        is Notice.Failed -> r.failure(n.action, n.error)
    }

    private fun noticeGroup(n: Notice?, r: Resources, go: (Ziel) -> Unit): BarGroup? = when (n) {
        is Notice.Saved -> {
            val rather = n.others.take(2).map { s ->
                val name = s.topic?.name ?: fields.find { it.id == s.field }?.name ?: s.field
                val target = if (s.topic != null) Target(topic = s.topic.id) else Target(field = s.field)
                BarLink(name) { assigned(AssignRequest(listOf(AssignItem(n.entry.kind, n.entry.id, n.entry.version)), targetOf(target))) }
            }
            val elsewhere = BarLink(r.getString(R.string.neu_elsewhere)) {
                choose(Choice(n.entry.title, null, listOf(AssignItem(n.entry.kind, n.entry.id, n.entry.version)), null))
                go(Ziel.Wohin)
            }
            BarGroup(r.getString(R.string.neu_rather).takeIf { rather.isNotEmpty() } ?: "", rather, elsewhere)
        }
        is Notice.Moved -> {
            val undo = BarLink(r.getString(R.string.neu_undo)) {
                launch {
                    try {
                        api?.undo(n.undo)
                        notice = Notice.Undone
                        changed()
                    } catch (e: ApiError) {
                        notice = Notice.Failed(R.string.neu_undo_action, e)
                    }
                }
            }
            val offer = n.offer
            val always = offer?.let { rule ->
                BarLink(r.getString(R.string.neu_rule, rule.words.first())) {
                    launch {
                        try {
                            api?.createRule(rule)
                            notice = Notice.Rule(rule.words.first(), n.place)
                            changed()
                        } catch (e: ApiError) {
                            notice = Notice.Failed(R.string.neu_save, e)
                        }
                    }
                }
            }
            BarGroup("", listOf(undo), always)
        }
        else -> null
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
private fun ShareToTeam(api: NeuApi, entry: EntryDetail, ground: Paint, store: Vorrat, pop: () -> Unit) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val workspaces by produceState<List<WorkspaceInfo>?>(null, entry.id) { value = try { api.workspaces() } catch (_: ApiError) { emptyList() } }
    var open by rememberSaveable(entry.id) { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var message by remember(entry.id) { mutableStateOf<String?>(null) }
    val all = workspaces ?: return
    val from = LocalBereich.current?.id ?: all.find { it.kind == "personal" }?.id ?: return
    val teams = shareTargets(all, from)
    if (teams.isEmpty()) return
    val personalName = stringResource(R.string.neu_area_personal)
    fun share(team: WorkspaceInfo, move: Boolean) {
        if (busy) return
        busy = true
        message = null
        scope.launch {
            try {
                api.share(from, team.id, entry.kind, entry.id, move)
                if (move) { store.stamp++; pop() } else { message = resources.getString(R.string.neu_share_copied, if (team.kind == "personal") personalName else team.name); open = false }
            } catch (e: ApiError) {
                message = resources.failure(R.string.neu_share_action, e)
            } finally {
                busy = false
            }
        }
    }
    Column(Modifier.padding(vertical = 6.dp)) {
        message?.let { Text(it, Modifier.padding(bottom = 6.dp), color = ground.ink, fontSize = 17.sp) }
        if (!open) Knopf(stringResource(R.string.neu_share_open), ground) { open = true }
        else {
            Text(stringResource(R.string.neu_share_hint), Modifier.padding(bottom = 6.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
            for (team in teams) {
                Text(if (team.kind == "personal") personalName else team.name, Modifier.padding(top = 6.dp), color = ground.ink, fontSize = 17.sp, fontWeight = FontWeight.Bold)
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Knopf(stringResource(R.string.neu_share_copy), ground, primary = true) { share(team, false) }
                    Knopf(stringResource(R.string.neu_share_move), ground) { share(team, true) }
                }
            }
            Box(Modifier.padding(top = 8.dp)) { Knopf(stringResource(R.string.neu_cancel_button), ground) { open = false } }
        }
    }
}

@Composable
private fun Entry(
    api: NeuApi,
    store: Vorrat,
    target: Ziel.Eintrag,
    ground: Paint,
    paint: (String?) -> Paint,
    finder: Finder,
    go: (Ziel) -> Unit,
    pop: () -> Unit,
) = Load(store, target.key, ground, { api.entry(target.kind, target.id) }) { entry ->
    val own = paint(entry.placement?.field)
    val readOnly = LocalReadOnly.current
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    var error by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    // Gelesen, sobald der Text zu sehen ist. Klappt es nicht, bleibt der Eintrag neu.
    LaunchedEffect(entry.id, entry.version) {
        if (entry.isNew) runCatchingApi { api.markRead(listOf(ReadItem(entry.kind, entry.id, entry.version))) }
    }
    // Die Meldung gehört zu diesem Eintrag und bleibt nicht für den nächsten stehen.
    DisposableEffect(entry.id) { onDispose { finder.clearNotice() } }

    /** Ruft den Server; ein 409 lädt den Eintrag neu, damit der nächste Versuch mit dem neuen Stand läuft. */
    fun act(action: Int, work: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try {
                work()
            } catch (e: ApiError) {
                error = resources.failure(action, e)
                if (e.status == 409) store.stamp++
            } finally {
                busy = false
            }
        }
    }

    var showVersions by rememberSaveable(entry.id) { mutableStateOf(false) }
    var openVersion by rememberSaveable(entry.id) { mutableStateOf<Long?>(null) }
    var editing by rememberSaveable(entry.id) { mutableStateOf(false) }
    var draftTitle by rememberSaveable(entry.id) { mutableStateOf(entry.title) }
    var draftText by rememberSaveable(entry.id) { mutableStateOf(entry.text) }
    // Gegen diese Fassung wird gespeichert; nach einem Konflikt ist es die inzwischen gültige.
    var base by rememberSaveable(entry.id) { mutableLongStateOf(entry.version) }
    var conflict by remember { mutableStateOf<EntryDetail?>(null) }
    BackHandler(enabled = editing) { editing = false; conflict = null }

    fun saveEdit() = act(R.string.neu_edit_action) {
        try {
            api.update(entry.kind, entry.id, base, if (entry.kind == EntryKind.Note) draftTitle.trim() else null, draftText)
            store.stamp++
            editing = false
        } catch (e: ApiError) {
            if (e.status != 409) throw e
            conflict = api.entry(entry.kind, entry.id)
        }
    }

    if (editing) {
        val format = rememberFormat(draftText) { draftText = it }
        val other = conflict
        val empty = draftText.isBlank() || (entry.kind == EntryKind.Note && draftTitle.isBlank())
        Page(own, top = {
            Knoepfe(cols = 2) {
                if (other == null) {
                    Rund(Icons.Filled.Close, stringResource(R.string.neu_cancel_button), own) { editing = false; conflict = null }
                    if (!empty) Rund(Icons.Filled.Check, stringResource(if (busy) R.string.neu_saving else R.string.neu_save), own, primary = true) { saveEdit() }
                    else Box()
                } else {
                    Knopf(stringResource(R.string.neu_edit_reload), own, primary = true) {
                        draftTitle = other.title; draftText = other.text; base = other.version; conflict = null
                    }
                    Knopf(stringResource(R.string.neu_edit_keep), own) { base = other.version; conflict = null; saveEdit() }
                }
            }
        }, bar = {
            if (other == null) FormatBar(format, own)
        }) {
            if (entry.kind == EntryKind.Note) {
                TextInput(draftTitle, { draftTitle = it }, stringResource(R.string.neu_edit_title), own, bold = true, singleLine = true)
            }
            FormatInput(format, stringResource(R.string.neu_edit_text), own)
            error?.let { Text(it, Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 17.sp) }
            if (other != null) Text(stringResource(R.string.neu_edit_conflict), Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 17.sp)
        }
        return@Load
    }

    Page(own, top = {
        Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp), horizontalArrangement = Arrangement.End) {
            val lockName = stringResource(if (entry.locked) R.string.neu_unlock else R.string.neu_lock)
            val versionsName = stringResource(R.string.neu_versions)
            Box(
                Modifier.size(48.dp).clip(CircleShape)
                    .clickable(role = Role.Button) { showVersions = !showVersions }
                    .semantics { contentDescription = versionsName },
                contentAlignment = Alignment.Center,
            ) {
                Icon(HistorySymbol, null, Modifier.size(26.dp), tint = own.ink)
            }
            if (!readOnly) Box(
                Modifier.size(48.dp).clip(CircleShape)
                    .clickable(role = Role.Button) {
                        act(R.string.neu_lock_action) {
                            if (entry.locked) api.unlock(entry.kind, entry.id, entry.version) else api.lock(entry.kind, entry.id, entry.version)
                            store.stamp++
                        }
                    }
                    .semantics { contentDescription = lockName },
                contentAlignment = Alignment.Center,
            ) {
                Icon(if (entry.locked) Icons.Filled.Lock else LockOpenSymbol, null, Modifier.size(26.dp), tint = own.ink)
            }
        }
    }, bar = if (readOnly) null else ({
        Knoepfe(cols = 3) {
            if (asking) {
                Box()
                Knopf(stringResource(R.string.neu_cancel_button), own) { asking = false }
                Knopf(stringResource(R.string.neu_delete), own, primary = true) {
                    asking = false
                    act(R.string.neu_delete) {
                        api.remove(entry.kind, entry.id, entry.version)
                        store.stamp++
                        pop()
                    }
                }
            } else {
                Rund(Icons.Filled.Edit, stringResource(R.string.neu_edit), own, primary = true) {
                    draftTitle = entry.title; draftText = entry.text; base = entry.version; conflict = null; error = null
                    editing = true
                }
                Rund(Icons.AutoMirrored.Filled.ArrowForward, stringResource(R.string.neu_move), own) {
                    finder.choose(Choice(entry.title, null, listOf(AssignItem(entry.kind, entry.id, entry.version)), null, entry.placement))
                    go(Ziel.Wohin)
                }
                Rund(Icons.Filled.Delete, stringResource(R.string.neu_delete), own) { asking = true }
            }
        }
    })) {
        Title(entry.title, own)
        Marked(entry.text, own)
        Column(Modifier.padding(top = 24.dp)) {
            val notice = finder.entryNotice(resources, go)
            if (notice != null) {
                Text(notice.first, Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 17.sp)
                for (link in notice.second) Box(Modifier.padding(vertical = 4.dp)) { Knopf(link.label, own, onClick = link.onTap) }
            }
            error?.let { Text(it, Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 17.sp) }
            ShareToTeam(api, entry, own, store, pop)
            if (entry.locked) Text(stringResource(R.string.neu_locked), Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 15.sp)
            if (asking) Text(stringResource(R.string.neu_delete_ask), Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 17.sp)
            if (showVersions) {
                val list by produceState<List<Fassung>?>(null, entry.id, entry.version) {
                    value = try { api.versions(entry.kind, entry.id) } catch (e: ApiError) { error = resources.failure(R.string.neu_versions, e); emptyList() }
                }
                val stamp = remember { java.text.DateFormat.getDateTimeInstance(java.text.DateFormat.MEDIUM, java.text.DateFormat.SHORT) }
                val shown = list
                when {
                    shown == null -> Text(stringResource(R.string.neu_loading), Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 17.sp)
                    shown.isEmpty() -> Text(stringResource(R.string.neu_versions_none), Modifier.padding(vertical = 6.dp), color = own.ink, fontSize = 17.sp)
                    else -> for (f in shown) {
                        Line(stringResource(R.string.neu_version_line, stamp.format(java.util.Date(f.ts)), f.version), own) {
                            openVersion = if (openVersion == f.version) null else f.version
                        }
                        if (openVersion == f.version) {
                            Text(f.title, Modifier.padding(bottom = 4.dp), color = own.ink, fontSize = 17.sp, fontWeight = FontWeight.Bold)
                            Text(f.text, Modifier.padding(bottom = 8.dp), color = own.ink, fontSize = 17.sp, lineHeight = 25.sp)
                            if (!readOnly) Box(Modifier.padding(bottom = 8.dp)) {
                                Knopf(stringResource(R.string.neu_trash_restore), own) {
                                    act(R.string.neu_trash_restore) {
                                        api.restoreVersion(entry.kind, entry.id, f.version, entry.version)
                                        store.stamp++
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** Treffer aus den Code-Graphen: Name, Ort, Signatur und erste Zeile der Doku. */
@Composable
private fun Code(api: NeuApi, store: Vorrat, query: String, ground: Paint) =
    Load(store, "code:$query", ground, { api.symbols(codeQuery(query) ?: query, 50) }) { hits ->
        Page(ground) {
            Title(stringResource(R.string.neu_code_title), ground)
            if (hits.isEmpty()) Text(stringResource(R.string.neu_nothing_found), color = ground.ink, fontSize = 17.sp)
            for (hit in hits) {
                Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                    Text(hit.label, color = ground.ink, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                    val place = listOfNotNull(hit.kind, hit.sourceFile?.let { f -> hit.sourceLocation?.let { "$f:$it" } ?: f }, hit.graphName).joinToString(" · ")
                    Text(place, color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp)
                    hit.signature?.let { Text(it, color = ground.ink, fontSize = 15.sp, fontFamily = FontFamily.Monospace) }
                    hit.doc?.let { Text(it, color = ground.ink, fontSize = 15.sp) }
                }
            }
        }
    }

/**
 * „Wohin mit …?“ als Liste: wo der Eintrag liegt, der beste Vorschlag, dann alle Felder zum Aufklappen mit ihren
 * Themen. Ein Tipp ordnet zu; mit Suchtext zeigen die Felder nur passende Themen oder bieten ein neues an.
 */
@Composable
private fun Wohin(all: FieldsResponse, choice: Choice, finder: Finder, ground: Paint, paint: (String?) -> Paint, pop: () -> Unit) {
    val resources = LocalResources.current
    val first = choice.suggestion?.topic?.id
    val aims = pickAims(
        all.fields, finder.pick, first,
        { resources.getString(R.string.neu_topic_none) },
        { name, field -> resources.getString(R.string.neu_topic_create, name, field) },
    )
    val searching = finder.pick.isNotBlank()
    var opened by remember { mutableStateOf(setOfNotNull(choice.suggestion?.field)) }
    val suggestion = choice.suggestion
    val suggested = suggestion?.let { s ->
        val label = s.topic?.name ?: all.fields.find { it.id == s.field }?.name
        label?.let { Aim(if (s.topic != null) Target(topic = s.topic.id) else Target(field = s.field), it) }
    }
    val current = choice.placement?.let { p -> p.topic?.name ?: all.fields.find { it.id == p.field }?.name }

    Page(ground, bar = {
        Knoepfe(cols = 2) {
            if (choice.draft != null) Knopf(stringResource(R.string.neu_later_button), ground) { finder.later(pop) }
            else Box()
            Knopf(stringResource(R.string.neu_cancel_button), ground) { pop() }
        }
    }) {
        Title(if (choice.items.size > 1) pluralStringResource(R.plurals.neu_where_many, choice.items.size, choice.items.size) else stringResource(R.string.neu_where, choice.title), ground)
        current?.let { Text(stringResource(R.string.neu_now_in, it), Modifier.padding(bottom = 12.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 17.sp) }
        Eingabe(
            finder.pick, { finder.pick = it }, stringResource(R.string.neu_topic_search), ground,
            keyboard = KeyboardOptions(imeAction = ImeAction.Done),
            actions = KeyboardActions(onDone = { aims.flatten().singleOrNull()?.let { finder.choose(it.target, pop) } }),
        )
        if (suggested != null && !searching) {
            SettingName(stringResource(R.string.neu_suggestion), ground)
            Line(suggested.label, ground) { finder.choose(suggested.target, pop) }
        }
        all.fields.forEachIndexed { i, field ->
            val list = aims[i]
            if (searching && list.isEmpty()) return@forEachIndexed
            val own = paint(field.id)
            val expanded = searching || field.id in opened
            Column(Modifier.fillMaxWidth().padding(vertical = 4.dp).background(own.ground).padding(horizontal = 14.dp, vertical = 4.dp)) {
                Row(
                    Modifier.fillMaxWidth().clickable(role = Role.Button) { opened = toggled(opened, field.id) }
                        .semantics { this.selected = expanded }.heightIn(min = 52.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(field.name, Modifier.weight(1f), color = own.ink, fontSize = 24.sp, fontWeight = FontWeight.Bold, lineHeight = 28.sp)
                    Text(if (expanded) "–" else "+", color = own.ink, fontSize = 24.sp, fontWeight = FontWeight.Bold)
                }
                if (expanded) for (aim in list) {
                    // Wo der Eintrag schon liegt, bleibt die Zeile sichtbar, ist aber grau und tut nichts.
                    if (isCurrent(aim.target, choice.placement)) Box(Modifier.alpha(0.4f).semantics { disabled() }) { Line(aim.label, own) {} }
                    else Line(aim.label, own) { finder.choose(aim.target, pop) }
                }
            }
        }
        if (searching && aims.all { it.isEmpty() }) Text(stringResource(R.string.neu_nothing_found), color = ground.ink, fontSize = 17.sp)
    }
}

/** Der Papierkorb: wiederherstellen oder endgültig löschen. */
@Composable
private fun Papierkorb(api: NeuApi, store: Vorrat, ground: Paint, paint: (String?) -> Paint) =
    Load(store, "entries:trash", ground, { api.entries(EntryQuery(deleted = true, limit = 100)) }) { page ->
        val readOnly = LocalReadOnly.current
        val resources = LocalResources.current
        val scope = rememberCoroutineScope()
        var busy by remember { mutableStateOf(false) }
        var error by remember { mutableStateOf<String?>(null) }
        var asking by remember { mutableStateOf<EntrySummary?>(null) }
        val day = remember { java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM) }

        fun act(action: Int, work: suspend () -> Unit) {
            if (busy) return
            busy = true
            error = null
            scope.launch {
                try {
                    work()
                    store.stamp++
                } catch (e: ApiError) {
                    error = resources.failure(action, e)
                    if (e.status == 409) store.stamp++
                } finally {
                    busy = false
                }
            }
        }

        Page(ground) {
            Title(stringResource(R.string.neu_trash_title), ground)
            error?.let { Text(it, Modifier.padding(vertical = 6.dp), color = ground.ink, fontSize = 17.sp) }
            if (page.items.isEmpty()) Text(stringResource(R.string.neu_trash_empty), color = ground.ink, fontSize = 17.sp)
            for (entry in page.items) {
                val own = paint(entry.placement?.field)
                Column(Modifier.fillMaxWidth().padding(vertical = 4.dp).background(own.ground).padding(horizontal = 14.dp, vertical = 8.dp)) {
                    Text(entry.title, color = own.ink, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                    Text(stringResource(R.string.neu_trash_deleted, day.format(java.util.Date(entry.updatedAt))), color = own.ink.copy(alpha = 0.75f), fontSize = 15.sp)
                    if (readOnly) Unit
                    else if (asking?.id == entry.id) {
                        Text(stringResource(R.string.neu_trash_purge_ask, entry.title), Modifier.padding(top = 6.dp), color = own.ink, fontSize = 17.sp)
                        Knopf(stringResource(R.string.neu_trash_purge), own, primary = true) {
                            asking = null
                            act(R.string.neu_trash_purge) { api.purge(entry.kind, entry.id, entry.version) }
                        }
                        Knopf(stringResource(R.string.neu_cancel_button), own) { asking = null }
                    } else {
                        Knopf(stringResource(R.string.neu_trash_restore), own, primary = true) {
                            act(R.string.neu_trash_restore) {
                                // Zurück auf die letzte Fassung vor dem Löschen.
                                val newest = api.versions(entry.kind, entry.id).firstOrNull { !it.deleted }
                                if (newest != null) api.restoreVersion(entry.kind, entry.id, newest.version, entry.version)
                            }
                        }
                        Knopf(stringResource(R.string.neu_trash_purge), own, primary = true) { asking = entry }
                    }
                }
            }
        }
    }

/** Eingabefeld für Titel und Text beim Ändern. */
@Composable
internal fun TextInput(value: String, onChange: (String) -> Unit, label: String, paint: Paint, bold: Boolean, singleLine: Boolean) =
    BasicTextField(
        value = value,
        onValueChange = onChange,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(bottom = 12.dp).semantics { contentDescription = label },
        textStyle = LocalTextStyle.current.copy(
            color = paint.ink,
            fontSize = if (bold) 24.sp else 17.sp,
            lineHeight = if (bold) 28.sp else 25.sp,
            fontWeight = if (bold) FontWeight.Bold else FontWeight.Medium,
        ),
        cursorBrush = SolidColor(paint.ink),
        singleLine = singleLine,
        decorationBox = { inner ->
            Box(Modifier.fillMaxWidth()) {
                if (value.isEmpty()) Text(label, color = paint.ink.copy(alpha = 0.6f), fontSize = if (bold) 24.sp else 17.sp)
                inner()
            }
        },
    )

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
internal fun Bars(ink: Color) {
    val activity = LocalActivity.current as? ComponentActivity
    val lightInk = ink == Color.White
    LaunchedEffect(activity, lightInk) { activity?.barsFor(lightInk) }
}

/**
 * Eine Seite. [bar] steht fest am unteren Rand, über Systemleiste und Tastatur, und enthält die Knöpfe der Seite
 * (siehe [Knoepfe]); der Inhalt scrollt darüber und reicht nie darunter.
 */
@Composable
internal fun Page(paint: Paint, bar: (@Composable () -> Unit)? = null, top: (@Composable () -> Unit)? = null, content: @Composable () -> Unit) {
    Bars(paint.ink)
    val area = LocalBereich.current
    Box(Modifier.fillMaxSize().background(paint.ground)) {
        Column(Modifier.fillMaxSize().safeDrawingPadding()) {
            area?.let { BereichBanner(it, paint.ink, paint.ground, Modifier.padding(start = 14.dp, top = 6.dp)) }
            if (top != null) Column(Modifier.fillMaxWidth().padding(top = 8.dp)) { top() }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(18.dp)) { content() }
            if (bar != null) Column(Modifier.fillMaxWidth().background(paint.ground)) {
                Box(Modifier.fillMaxWidth().height(1.dp).background(paint.ink.copy(alpha = 0.25f)))
                Column(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { bar() }
            }
        }
    }
}

/** Ein leerer Platz im Raster: hält die übrigen Knöpfe an ihrer Stelle. */
@Composable
internal fun Box() = androidx.compose.foundation.layout.Box(Modifier)

/** Innerhalb der Leiste unten sind die Knöpfe gleich breit und etwas kompakter. */
private val InBar = compositionLocalOf { false }

/** Ein Knopf mit eigener Fläche: der wichtigste gefüllt, die übrigen mit Rand. So lesen sie sich nie als Text. */
@Composable
internal fun Knopf(text: String, paint: Paint, primary: Boolean = false, description: String? = null, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(50)
    val inBar = InBar.current
    Box(
        modifier.heightIn(min = 48.dp)
            .clip(shape)
            .background(if (primary) paint.ink else paint.ink.copy(alpha = 0.08f), shape)
            .border(2.dp, paint.ink, shape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { if (description != null) contentDescription = description }
            .padding(horizontal = if (inBar) 4.dp else 20.dp, vertical = if (inBar) 6.dp else 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        val color = if (primary) paint.ground else paint.ink
        Text(
            text,
            color = color,
            fontSize = if (inBar) 15.sp else 17.sp,
            lineHeight = if (inBar) 18.sp else 22.sp,
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
            maxLines = if (inBar) 2 else 1,
        )
    }
}

/** Runder Symbolknopf ohne Text; [name] liest der Screenreader vor. */
@Composable
internal fun Rund(icon: ImageVector, name: String, paint: Paint, primary: Boolean = false, onClick: () -> Unit) {
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Box(
            Modifier.size(56.dp)
                .clip(CircleShape)
                .background(if (primary) paint.ink else paint.ink.copy(alpha = 0.08f), CircleShape)
                .border(2.dp, paint.ink, CircleShape)
                .clickable(role = Role.Button, onClick = onClick)
                .semantics { contentDescription = name },
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, null, Modifier.size(26.dp), tint = if (primary) paint.ground else paint.ink)
        }
    }
}

/**
 * Knöpfe in festem Raster: [cols] gleich breite Spalten, mindestens [rows] Zeilen. Jeder Knopf hat seinen Platz,
 * die Leiste ist immer gleich hoch und wischt nicht zur Seite.
 */
@Composable
internal fun Knoepfe(cols: Int = 3, rows: Int = 1, content: @Composable () -> Unit) {
    val gap = 8.dp
    val cell = 56.dp
    CompositionLocalProvider(InBar provides true) {
        Layout(content, Modifier.fillMaxWidth().padding(horizontal = if (cols > 4) 12.dp else 18.dp)) { items, constraints ->
            val g = gap.roundToPx()
            val width = (constraints.maxWidth - g * (cols - 1)) / cols
            val height = cell.roundToPx()
            val placed = items.map { it.measure(Constraints(minWidth = width, maxWidth = width, minHeight = height)) }
            val lines = maxOf(rows, (placed.size + cols - 1) / cols)
            val lineHeight = maxOf(height, placed.maxOfOrNull { it.height } ?: 0)
            layout(constraints.maxWidth, lines * lineHeight + (lines - 1) * g) {
                placed.forEachIndexed { i, p -> p.placeRelative((i % cols) * (width + g), (i / cols) * (lineHeight + g)) }
            }
        }
    }
}

@Composable
internal fun Title(text: String, paint: Paint) = Text(
    text,
    Modifier.padding(bottom = 16.dp).semantics { heading() },
    color = paint.ink,
    fontFamily = HeadingFamily,
    fontSize = 32.sp,
    lineHeight = 34.sp,
    fontWeight = FontWeight.Bold,
)

/**
 * Ein Wert unter dem Namen einer Einstellung: eingerückt, normal stark, mit einem Punkt davor. Der gewählte ist
 * fett und der Punkt gefüllt. Der Name der Einstellung ist größer und fett, so bleibt beides auseinander.
 */
@Composable
internal fun Option(text: String, chosen: Boolean, paint: Paint, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick)
        .semantics { selected = chosen }
        .heightIn(min = 48.dp).padding(start = 14.dp, top = 6.dp, bottom = 6.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Box(
        Modifier.size(14.dp).clip(CircleShape).background(if (chosen) paint.ink else Color.Transparent)
            .border(2.dp, paint.ink, CircleShape),
    )
    Text(text, Modifier.padding(start = 14.dp), color = paint.ink, fontSize = 17.sp, lineHeight = 22.sp, fontWeight = if (chosen) FontWeight.Bold else FontWeight.Normal)
}

/** Name einer Einstellung über ihren Werten. */
@Composable
internal fun SettingName(text: String, paint: Paint) =
    Text(text, Modifier.padding(top = 4.dp), color = paint.ink, fontSize = 19.sp, lineHeight = 24.sp, fontWeight = FontWeight.Bold)

/** Antippbare Zeile, mindestens 48 dp hoch. [mark] steht weiß dahinter. */
@Composable
internal fun Line(text: String, paint: Paint, mark: String? = null, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick)
        .heightIn(min = 48.dp).padding(vertical = 10.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(text, Modifier.weight(1f, fill = false), color = paint.ink, fontSize = 20.sp, lineHeight = 23.sp, fontWeight = FontWeight.Bold)
    if (mark != null) {
        Text(mark, Modifier.padding(start = 12.dp).background(Color.White).padding(horizontal = 6.dp), color = Color.Black, fontSize = 15.sp)
    }
}
