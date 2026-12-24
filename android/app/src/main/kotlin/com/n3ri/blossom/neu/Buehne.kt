package com.n3ri.blossom.neu

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Paint
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.MutatorMutex
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imeAnimationTarget
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.FrameRateCategory
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size as PixelSize
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.preferredFrameRate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Text, Gewicht und Farben eines Felds, fertig für die Bühne. */
data class StageField(val id: String, val text: FieldText, val weight: Weighted, val color: Color, val large: Color, val ink: Color)

/** Farben, die nicht zu einem Feld gehören. */
data class StageColors(val dot: Color, val dotInk: Color, val fresh: Color, val freshInk: Color)

/** Beschriftungen für TalkBack und der Hinweis am Punkt, aus den Ressourcen des Aufrufers. */
data class StageLabels(val field: (StageField) -> String, val dot: String, val hint: String, val placeholder: String, val copied: String)

private class Picture(val frame: Frame, val names: List<StageName>, val box: Bar)

/**
 * Was gerade zu sehen ist. Alles hier wird erst beim Zeichnen und Platzieren gelesen, während einer
 * Bewegung wird deshalb nichts neu zusammengesetzt.
 */
@Stable
class StageState {
    private var picture: Picture? by mutableStateOf(null)
    internal var lines: List<List<Line>> by mutableStateOf(emptyList())
        private set
    internal var linesAlpha by mutableFloatStateOf(0f)
        private set

    /** Felder oder Text ändern sich gerade. */
    var moving by mutableStateOf(false)
        private set

    /** Der Finger zieht den Punkt. */
    internal var pulled by mutableStateOf(false)
        private set

    /** Szene, die vollständig steht; `null` während einer Bewegung. */
    internal var resting: Scene? by mutableStateOf(null)
        private set

    /** Befehl, der gerade kopiert wurde. */
    internal var copied: Piece? by mutableStateOf(null)

    /** Wie weit ein offenes Feld schon zur Startseite gezogen ist, 0 bis 1. */
    internal var near = 0.0
        private set

    /** Nach dem Ziehen geht die nächste Bewegung schneller: Faktor auf ihre Dauer. */
    internal var pace = 1.0

    private val mutex = MutatorMutex()

    val frame: Frame? get() = picture?.frame
    internal val box: Bar? get() = picture?.box
    internal val names: List<StageName> get() = picture?.names.orEmpty()

    private fun settle(scene: Scene, frame: Frame = scene.frame) {
        picture = Picture(frame, scene.names, scene.box)
        lines = scene.lines
        linesAlpha = 1f
        resting = scene
    }

    /**
     * Fährt von der gezeigten Lage zu [scene]; [durationMs] 0 springt. Text erscheint, wenn die Felder zu
     * 93 % am Ziel sind, mit [calm] bleibt er stehen. Der Name [stays] wandert auch über weite Wege.
     */
    internal suspend fun go(scene: Scene, size: Size, curve: List<Double>, durationMs: Double, textMs: Double, stays: Int, calm: Boolean) = mutex.mutate {
        val from = picture
        val wanted = durationMs * pace
        pace = 1.0
        if (resting === scene) return@mutate
        // Nach der Rückkehr von einem Eintrag steht schon alles am Ziel.
        val there = from != null && from.names == scene.names && from.frame.dot == scene.frame.dot && from.box == scene.box
        if (from == null || there || wanted <= 0 || from.frame.bounds.size != scene.frame.bounds.size) {
            settle(scene)
            return@mutate
        }
        resting = null
        moving = true
        try {
            val to = nearest(from.frame, scene.frame)
            val wait = settledAt(curve)
            val far = hypot(size.width, size.height) * 0.16
            val textFrom = linesAlpha
            if (calm) lines = scene.lines
            val begin = withFrameNanos { it }
            var textSince = 0L
            while (true) {
                val now = withFrameNanos { it }
                val ms = (now - begin) / 1e6
                val progress = (ms / wanted).coerceAtMost(1.0)
                if (progress < 1) {
                    val t = ease(curve, progress)
                    picture = Picture(
                        interpolate(from.frame, to, t, size),
                        scene.names.mapIndexed { i, name -> travel(from.names[i], name, t, progress, far, i == stays) },
                        between(from.box, scene.box, t),
                    )
                } else if (picture?.names !== scene.names) {
                    picture = Picture(to, scene.names, scene.box)
                }
                if (calm && textFrom >= 1f) {
                    // Text und Zeilen bleiben, nur die Leiste wächst.
                } else if (progress < wait) {
                    linesAlpha = (textFrom - ms / textMs).coerceIn(0.0, 1.0).toFloat()
                } else {
                    if (textSince == 0L) {
                        lines = scene.lines
                        textSince = now
                    }
                    linesAlpha = ((now - textSince) / 1e6 / textMs).coerceAtMost(1.0).toFloat()
                }
                if (progress >= 1 && linesAlpha >= 1f) break
            }
            settle(scene, to)
        } finally {
            moving = false
        }
    }

    /**
     * Läuft, solange gezogen wird: Die Felder folgen [dot] sofort, die Namen weich. Ruht der Finger,
     * erscheint der Text. Den Satz rechnet ein anderer Thread, damit kein Bild auf ihn wartet.
     */
    internal suspend fun follow(input: SceneInput, base: Frame, home: Frame?, textMs: Double, dot: () -> Point) = mutex.mutate {
        val wanted = Channel<Pair<Frame, Boolean>>(Channel.CONFLATED)
        var rough: Scene? = null
        var fine: Scene? = null
        moving = true
        pulled = true
        resting = null
        try {
            coroutineScope {
                launch {
                    for ((frame, coarse) in wanted) {
                        val scene = withContext(Dispatchers.Default) { dragScene(frame, input, coarse) }
                        if (coarse) rough = scene else fine = scene
                    }
                }
                var last: Point? = null
                var before = 0L
                var movedAt = 0L
                var asked = false
                var shown = false
                while (true) {
                    val now = withFrameNanos { it }
                    val ms = if (before == 0L) 8.0 else (now - before) / 1e6
                    before = now
                    val (frame, close) = pull(base, home, dot(), input.size).let { it.frame to it.near }
                    near = close
                    val at = last
                    if (at == null || hypot(frame.dot.x - at.x, frame.dot.y - at.y) > 0.5) {
                        last = frame.dot
                        movedAt = now
                        asked = false
                        shown = false
                        fine = null
                        wanted.trySend(frame to true)
                    } else if (!asked && now - movedAt > 130_000_000) {
                        asked = true
                        wanted.trySend(frame to false)
                    } else if (!shown && now - movedAt > 300_000_000) {
                        fine?.let {
                            shown = true
                            lines = it.lines
                        }
                    }
                    val step = (ms / textMs).toFloat()
                    linesAlpha = (if (shown) linesAlpha + step else linesAlpha - step).coerceIn(0f, 1f)
                    val goal = (fine ?: rough)?.names
                    val shownNames = names
                    val t = if (shown) 1.0 else chase(ms)
                    val next = if (goal == null) shownNames else shownNames.mapIndexed { i, a -> between(if (a.alpha > 0) a else goal[i].copy(alpha = 0.0), goal[i], t) }
                    val still = shown && next == shownNames
                    // Ruht alles, wird nichts gezeichnet.
                    if (!still) picture = Picture(frame, next, circle(frame))
                }
            }
        } finally {
            moving = false
            pulled = false
        }
    }
}

/** Bewegung aus: durch die Einstellung oder weil das System Animationen abschaltet. */
@Composable
private fun reducesMotion(motion: MotionConfig): Boolean {
    val resolver = LocalContext.current.contentResolver
    return when (motion.reduce) {
        "on" -> true
        "off" -> false
        else -> remember { Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    }
}

/**
 * Bis Android 14 gibt es keinen Wunsch je Ansicht: Dort wählt das Fenster während der Bewegung den
 * schnellsten Modus. Danach bleibt er kurz stehen, damit er bei der nächsten Geste nicht wieder wechselt.
 */
@Composable
private fun FastWindow(moving: Boolean) {
    if (Build.VERSION.SDK_INT >= 35) return
    val activity = LocalActivity.current ?: return
    LaunchedEffect(moving) {
        if (!moving) delay(1500)
        activity.preferFastMode(moving)
    }
}

@Suppress("DEPRECATION")
private fun Activity.preferFastMode(fast: Boolean) {
    val display = windowManager.defaultDisplay
    val now = display.mode
    val best = display.supportedModes
        .filter { it.physicalWidth == now.physicalWidth && it.physicalHeight == now.physicalHeight }
        .maxByOrNull { it.refreshRate }
    val wanted = if (fast) best?.modeId ?: 0 else 0
    if (window.attributes.preferredDisplayModeId != wanted) {
        window.attributes = window.attributes.apply { preferredDisplayModeId = wanted }
    }
}

/**
 * Felder um den Punkt. [open] ist das offene Feld oder -1; Antippen und Ziehen melden [onOpen], -1 heißt
 * zurück zum Start. Mit [search] ist der Punkt die Leiste. [page] ist der Inhalt des offenen Felds und bekommt den Platz für die Überschrift und
 * den Abstand nach unten, beides in dp.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun FieldStage(
    fields: List<StageField>,
    ui: UiConfig,
    evening: Boolean,
    colors: StageColors,
    open: Int,
    onOpen: (Int) -> Unit,
    onEntry: (EntryTitle) -> Unit,
    onHint: () -> Unit,
    labels: StageLabels,
    modifier: Modifier = Modifier,
    /** Tipp auf den Punkt. */
    onDot: () -> Unit = {},
    /** Offene Leiste; [open] ist dann -1. */
    search: Search? = null,
    state: StageState = remember { StageState() },
    page: (@Composable (open: Int, heading: StageName, below: Double) -> Unit)? = null,
) = BoxWithConstraints(modifier.fillMaxSize()) {
    val density = LocalDensity.current
    val px = density.density.toDouble()
    val size = Size(maxWidth.value.toDouble(), maxHeight.value.toDouble())
    // Ohne die Tastatur: Sie verschiebt nur die Leiste.
    val insets = WindowInsets.systemBars.union(WindowInsets.displayCutout)
    val direction = LocalLayoutDirection.current
    // Wo man gerade arbeitet, steht oben links; die Felder rücken darunter.
    val area = LocalBereich.current
    val safe = Safe(
        insets.getLeft(density, direction) / px,
        insets.getTop(density) / px + if (area != null) BANNER_DP else 0.0,
        insets.getRight(density, direction) / px,
        insets.getBottom(density) / px,
    )
    val context = LocalContext.current
    val type = remember(context, ui.fonts.heading) { StageType(context, ui.fonts.heading) }
    // Schriftgröße des Systems, wie Android sie für normalen Text rechnet.
    val systemText = with(density) { 18.sp.toDp().value / 18.0 }
    val input = remember(fields, size, safe, evening, ui.side, ui.fonts.size, systemText, labels.hint, type) {
        SceneInput(fields.map { it.text }, fields.map { it.weight }, size, safe, evening, ui.side != "left", ui.fonts.size / 18.0 * systemText, labels.hint, type, fields.map { it.id })
    }
    val searching = search != null
    // Das Ziel der Tastatur statt ihrer Bewegung, sonst würde der Satz je Bild neu gerechnet.
    val visible = size.height - max(WindowInsets.imeAnimationTarget.getBottom(density) / px, safe.bottom)
    // Am Handy bleibt alles in der Leiste mindestens so groß wie im Entwurf, sonst wären Zeilen kleiner als 48 dp.
    val barText = if (isCompact(size)) max(systemText, 1 / input.scale) else systemText
    val typing = search?.let {
        val groups = it.groups.size
        val message = it.message.isNotEmpty()
        val bar = remember(it.value, message, groups, size, type, barText) { barSize(it.value, message, groups, size, type, barText) }
        Typing(bar, it.results, visible, it.drafting, it.suggest, it.aims)
    }
    // Den Satz der Startseite rechnet ein anderer Thread; bei vielen Feldern dauert er länger als ein Bild.
    val home by produceState<Pair<SceneInput, Scene>?>(null, input) { value = input to withContext(Dispatchers.Default) { startScene(input) } }
    // Bis der neue Satz fertig ist, gilt der vorige weiter.
    val found by produceState<Pair<Scene, Typing>?>(null, input, typing) {
        value = typing?.let { withContext(Dispatchers.Default) { searchScene(input, it) } to it }
    }
    // Auch den Satz eines geöffneten Felds rechnet ein anderer Thread: Auf dem Hauptthread dauerte er je Öffnen 75 bis 90 ms,
    // das war ein Aussetzer am Anfang der Bewegung. Bis er fertig ist, bleibt das vorige Bild stehen.
    val opened by produceState<Triple<SceneInput, Int, Scene>?>(null, input, open) {
        value = if (open in fields.indices) Triple(input, open, withContext(Dispatchers.Default) { openScene(open, input) }) else null
    }
    val scene = if (searching) found?.first else remember(input, open, home, opened) {
        if (open in fields.indices) opened?.takeIf { it.first === input && it.second == open }?.third
        else home?.takeIf { it.first === input }?.second
    }

    val still = reducesMotion(ui.motion)
    fun lasts(block: MotionBlock) = if (still) 0.0 else block.durationMs * 100.0 / ui.motion.speed
    val textMs = max(1.0, lasts(ui.motion.text))
    suspend fun move(to: Scene, block: MotionBlock, stays: Int, calm: Boolean = false) =
        state.go(to, size, block.curve.map { it.toDouble() }, lasts(block), textMs, stays, calm)

    val mode = if (searching) SEARCH else open
    val previous = remember { intArrayOf(mode) }
    val typed = remember { arrayOfNulls<Typing>(1) }
    LaunchedEffect(scene) {
        val target = scene ?: return@LaunchedEffect
        val before = previous[0]
        previous[0] = mode
        val block = when {
            mode >= 0 && mode != before -> ui.motion.open
            mode == SEARCH || before == SEARCH -> ui.motion.searchMorph
            mode == before -> ui.motion.release
            else -> ui.motion.close
        }
        val now = found?.second
        val last = typed[0]
        typed[0] = now
        val calm = mode == SEARCH && before == SEARCH && now != null && last != null && now.results === last.results && now.visible == last.visible
        move(target, block, if (open >= 0) open else before, calm)
    }
    FastWindow(state.moving)

    val scope = rememberCoroutineScope()
    val openNow by rememberUpdatedState(open)
    val openField by rememberUpdatedState(onOpen)
    val openEntry by rememberUpdatedState(onEntry)
    val pickAim by rememberUpdatedState(search?.onAim)
    val inputNow by rememberUpdatedState(input)
    val searchingNow by rememberUpdatedState(searching)
    fun point(at: Offset) = Point(at.x / px, at.y / px)

    fun copy(command: Piece) {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(null, command.text))
        scope.launch {
            state.copied = command
            delay(900)
            if (state.copied === command) state.copied = null
        }
    }

    fun tapped(at: Point) {
        val hit = state.lines.flatten().find { line ->
            (line.p.opens != null || line.p.aim != null) && at.x in line.x - 8..line.x + line.width + 8 && at.y in line.top - 6..line.top + line.p.lineHeight + 6
        }
        val aim = hit?.p?.aim
        if (aim != null && openNow < 0 && state.linesAlpha > 0.5f) return pickAim?.invoke(aim) ?: Unit
        val entry = hit?.p?.opens
        if (entry != null && openNow < 0 && state.linesAlpha > 0.5f) {
            val command = hit.pieces.find { it.look == Look.CODE && at.x - hit.x in it.x..it.x + it.width }
            return if (command != null) copy(command) else openEntry(entry)
        }
        val field = state.frame?.let { fieldAt(it, at) } ?: return
        if (field != openNow) openField(field)
    }

    /** [finished] ist falsch, wenn das System die Geste abbricht: Dann geht alles zurück. */
    fun release(finished: Boolean) {
        val target = scene
        if (openNow >= 0) {
            if (finished && state.near > 0.28) {
                state.pace = 460.0 / 640
                openField(-1)
            } else {
                state.pace = 380.0 / 640
                scope.launch { if (target != null) move(target, ui.motion.open, openNow) }
            }
            return
        }
        val areas = state.frame?.let { areaShares(it, size) }.orEmpty()
        val best = areas.indices.maxByOrNull { areas[it] } ?: return
        if (finished && areas[best] >= OPEN_SHARE) {
            state.pace = 520.0 / 640
            openField(best)
        } else {
            scope.launch { if (target != null) move(target, ui.motion.release, -1) }
        }
    }
    val released by rememberUpdatedState(::release)

    // Gezogen wird auf der ruhenden Fläche: Am Punkt gemessen, der mitwandert, käme nur der halbe Weg an.
    val pulling = Modifier.pointerInput(Unit) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            if (searchingNow) return@awaitEachGesture
            val touch = point(down.position)
            val dot = state.frame?.dot ?: return@awaitEachGesture
            if (hypot(touch.x - dot.x, touch.y - dot.y) > DOT_AREA / 2) return@awaitEachGesture
            var over = Offset.Zero
            val first = awaitTouchSlopOrCancellation(down.id) { change, past ->
                change.consume()
                over = past
            } ?: return@awaitEachGesture
            val base = state.frame ?: return@awaitEachGesture
            val grip = first.position - over
            var finger = first.position
            val using = inputNow
            val start = if (openNow >= 0) nearest(base, using.home) else null
            scope.launch {
                state.follow(using, base, start, textMs) {
                    val way = point(finger - grip)
                    Point(base.dot.x + way.x, base.dot.y + way.y)
                }
            }
            val finished = drag(first.id) {
                it.consume()
                finger = it.position
            }
            released(finished)
        }
    }

    val pen = remember(fields.size) { Pen(fields.size) }
    Box(Modifier.fillMaxSize().then(pulling)) {
        val shown = state.resting === scene && open in fields.indices && page != null
        Canvas(
            Modifier
                .fillMaxSize()
                // Gilt nur für Bilder, in denen sich die Felder ändern. Ohne den Wunsch bleibt Android bei 60 Hz.
                .preferredFrameRate(FrameRateCategory.High)
                .pointerInput(Unit) { detectTapGestures { tapped(point(it)) } },
        ) {
            val frame = state.frame ?: return@Canvas
            if (frame.bounds.size != fields.size + 1) return@Canvas
            pen.fields(this, frame, size, fields)
            state.names.forEachIndexed { i, name ->
                // Die Überschrift des offenen Felds steht dann auf der Seite und rollt mit ihr.
                if (!(shown && i == open)) pen.name(this, type, fields[i].text.name, name, fields[i].ink)
            }
            pen.lines(this, type, state.lines, state.linesAlpha, fields, colors, state.copied, labels.copied)
        }

        val resting = scene
        if (shown && resting != null) {
            val frame = resting.frame
            Box(Modifier.fillMaxSize().clip(remember(resting) { FieldShape(wedges(frame, size)[open].let(::biggest).orEmpty()) }).fadeAtFan(frame, open, input.scale)) {
                page(open, resting.names[open], size.height - frame.dot.y + frame.radius + 40 * input.scale)
            }
        }

        // Für TalkBack: jedes Feld ein Knopf in der Reihenfolge der Felder. Berührungen fängt die Fläche ab.
        if (resting != null) {
            fields.forEachIndexed { i, field ->
                if (i == open) return@forEachIndexed
                val name = resting.names[i]
                val middle = biggest(wedges(resting.frame, size)[i]).orEmpty()
                val at = if (name.alpha > 0 || middle.isEmpty()) Point(name.x, name.y) else Point(middle.sumOf { it.x } / middle.size - TOUCH / 2, middle.sumOf { it.y } / middle.size - TOUCH / 2)
                Box(
                    Modifier
                        .offset { IntOffset((at.x * px).roundToInt(), (at.y * px).roundToInt()) }
                        .size(max(TOUCH, type.name(field.text.name) / 100 * name.size).dp, max(TOUCH, name.size).dp)
                        .semantics {
                            role = Role.Button
                            contentDescription = labels.field(field)
                            onClick { openField(i); true }
                        },
                )
            }
        }

        // Zeilen, die einen Eintrag öffnen, sind gezeichnet und brauchen für TalkBack eigene Knöpfe.
        if (open < 0 && resting != null && state.resting === resting) {
            for ((aim, box) in resting.lines.flatMap(::aimBoxes)) {
                Box(
                    Modifier
                        .offset { IntOffset((box.x * px).roundToInt(), (box.y * px).roundToInt()) }
                        .size(max(TOUCH, box.width).dp, box.height.dp)
                        .semantics {
                            role = Role.Button
                            contentDescription = aim.label
                            onClick { pickAim?.invoke(aim); true }
                        },
                )
            }
            for ((entry, box) in resting.lines.flatMap(::entryBoxes)) {
                Box(
                    Modifier
                        .offset { IntOffset((box.x * px).roundToInt(), (box.y * px).roundToInt()) }
                        .size(max(TOUCH, box.width).dp, box.height.dp)
                        .semantics {
                            role = Role.Button
                            contentDescription = entry.title
                            onClick { openEntry(entry); true }
                        },
                )
            }
        }

        if (open < 0 && !searching && labels.hint.isNotEmpty() && resting != null && !state.pulled) {
            val box = hintBox(resting.frame, input)
            if (box != null) Hint(box, labels.hint, type, input.textSize, colors, alpha = { state.linesAlpha }, onHint)
        }

        val dotTap by rememberUpdatedState(onDot)
        Dot(
            pulseMs = if (still || searching) 0 else ui.motion.dotPulse.durationMs,
            dash = !searching,
            colors = colors,
            box = { state.box },
            modifier = Modifier
                .follow({ state.box }, px, DOT_AREA)
                // Der Punkt liegt dort, wo die Zurück-Geste beginnt.
                .then(if (searching) Modifier else Modifier.systemGestureExclusion())
                .then(
                    if (searching) Modifier
                    else Modifier
                        .semantics {
                            role = Role.Button
                            contentDescription = labels.dot
                            onClick { dotTap(); true }
                        }
                        .pointerInput(Unit) { detectTapGestures { dotTap() } },
                ),
        )
        if (search != null && typing != null) {
            Leiste(
                search, typing.bar, isCompact(size), input.scale * barText, colors.dotInk, labels.dot, labels.placeholder,
                Modifier.follow({ state.box }, px, 0.0).graphicsLayer {
                    clip = true
                    shape = RoundedCornerShape(((state.box?.radius ?: 0.0) * px).toFloat())
                },
            )
        }
        area?.let {
            BereichBanner(
                it, colors.dotInk, colors.dot,
                Modifier.align(Alignment.TopStart).padding(start = (safe.left + 14).dp, top = (safe.top - BANNER_DP + 6).dp),
            )
        }
    }
}

/** Zustand der Bühne neben den Nummern der offenen Felder und -1 für den Start. */
private const val SEARCH = -2

/** Legt den Inhalt auf den Punkt oder die Leiste, mindestens [least] dp groß. Gelesen wird erst beim Platzieren. */
private fun Modifier.follow(box: () -> Bar?, px: Double, least: Double) = layout { measurable, _ ->
    val at = box() ?: Bar(0.0, 0.0, 0.0, 0.0, 0.0)
    val width = (max(at.width, least) * px).roundToInt()
    val height = (max(at.height, least) * px).roundToInt()
    val placeable = measurable.measure(Constraints.fixed(width, height))
    layout(width, height) { placeable.place((at.x * px).roundToInt() - width / 2, (at.y * px).roundToInt() - height / 2) }
}

/** Fläche zum Greifen, größer als der gezeichnete Punkt. */
private const val DOT_AREA = 96.0

private class FieldShape(private val polygon: Polygon) : androidx.compose.ui.graphics.Shape {
    override fun createOutline(size: PixelSize, layoutDirection: androidx.compose.ui.unit.LayoutDirection, density: androidx.compose.ui.unit.Density) =
        androidx.compose.ui.graphics.Outline.Generic(Path().apply { trace(polygon, density.density) })
}

private fun Path.trace(polygon: Polygon, density: Float) {
    polygon.forEachIndexed { k, p ->
        val x = (p.x * density).toFloat()
        val y = (p.y * density).toFloat()
        if (k == 0) moveTo(x, y) else lineTo(x, y)
    }
    if (polygon.isNotEmpty()) close()
}

/** Text der Seite läuft an beiden Kanten des Fächers aus. */
private fun Modifier.fadeAtFan(frame: Frame, open: Int, scale: Double): Modifier {
    if (frame.bounds.size < 3) return this
    val bounds = doubleArrayOf(frame.bounds[open], frame.bounds[open + 1])
    return graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        for (bound in bounds) {
            val side = if (cos(bound) > 0) 1 else -1
            val nx = side * sin(bound)
            val ny = -side * cos(bound)
            fun at(way: Double) = Offset(((frame.dot.x + nx * way) * density).toFloat(), ((frame.dot.y + ny * way) * density).toFloat())
            drawRect(Brush.linearGradient(listOf(Color.Transparent, Color.Black), at(14 * scale), at(60 * scale)), blendMode = BlendMode.DstIn)
        }
    }
}

/** Zeichnet Flächen, Namen und Zeilen; die Pfade werden wiederverwendet. */
private class Pen(count: Int) {
    private val paths = List(count) { Path() }

    fun fields(scope: DrawScope, frame: Frame, size: Size, fields: List<StageField>) = with(scope) {
        val total = size.width * size.height
        wedges(frame, size).forEachIndexed { i, parts ->
            val path = paths[i]
            path.rewind()
            for (polygon in parts) path.trace(polygon, density)
            val share = parts.sumOf(::area) / total
            val color = lerp(fields[i].color, fields[i].large, ((share - 0.34) / 0.36).coerceIn(0.0, 1.0).toFloat())
            drawPath(path, color)
            // Schließt die Haarlinien zwischen den Feldern.
            drawPath(path, color, style = Stroke(1f))
        }
    }

    fun name(scope: DrawScope, type: StageType, text: String, at: StageName, ink: Color) {
        if (at.alpha <= 0) return
        scope.drawIntoCanvas {
            val canvas = it.nativeCanvas
            val factor = (at.size * scope.density / StageType.BASE).toFloat()
            canvas.save()
            canvas.translate((at.x * scope.density).toFloat(), ((at.y + INK_BOTTOM * at.size) * scope.density).toFloat())
            canvas.scale(factor, factor)
            type.name.color = ink.copy(alpha = ink.alpha * at.alpha.toFloat()).toArgb()
            canvas.drawText(text, 0f, 0f, type.name)
            canvas.restore()
        }
    }

    fun lines(scope: DrawScope, type: StageType, lines: List<List<Line>>, alpha: Float, fields: List<StageField>, colors: StageColors, copied: Piece?, copiedText: String) {
        if (alpha <= 0f) return
        lines.forEachIndexed { i, own ->
            for (line in own) with(scope) {
                val p = line.p
                val baseline = line.top + StageType.baseline(p.lineHeight, p.size)
                if (p.fresh) box(colors.fresh, line.x - LABEL_PAD * p.size, line.top, line.width + 2 * LABEL_PAD * p.size, p.lineHeight, alpha)
                val base = if (p.fresh) colors.freshInk else fields[i].ink
                val ink = base.copy(alpha = base.alpha * alpha)
                val inverse = colors.dotInk.copy(alpha = alpha)
                val body = if (p.bold) type.bold else type.regular
                line.number?.let { text(type.name, it.toString(), line.x - p.indent, baseline, p.size * 1.36, ink) }
                for (piece in line.pieces) {
                    val x = line.x + piece.x
                    when (piece.look) {
                        Look.PLAIN -> text(body, piece.text, x, baseline, p.size, ink)
                        Look.HIT -> {
                            box(colors.dot, x - 0.075 * p.size, baseline - 0.864 * p.size, piece.width + 0.14 * p.size, 1.12 * p.size, alpha)
                            text(body, piece.text, x, baseline, p.size, inverse)
                        }
                        Look.CODE -> {
                            val size = CODE_SIZE * p.size
                            box(colors.dot, x, baseline - 1.094 * size, piece.width, 1.56 * size, alpha)
                            text(type.code, if (piece === copied) copiedText else piece.text, x + size / 2, baseline, size, inverse)
                        }
                    }
                }
            }
        }
    }
}

/** Gefülltes Rechteck, Maße in dp. */
private fun DrawScope.box(color: Color, x: Double, y: Double, width: Double, height: Double, alpha: Float) = drawRect(
    color,
    Offset((x * density).toFloat(), (y * density).toFloat()),
    PixelSize((width * density).toFloat(), (height * density).toFloat()),
    alpha = alpha,
)

/** Text an der Grundlinie [baseline], alles in dp. */
private fun DrawScope.text(paint: Paint, text: String, x: Double, baseline: Double, size: Double, color: Color) = drawIntoCanvas {
    paint.textSize = (size * density).toFloat()
    paint.color = color.toArgb()
    it.nativeCanvas.drawText(text, (x * density).toFloat(), (baseline * density).toFloat(), paint)
}

/** Überschrift der Seite, genau dort, wo die Bühne den Namen zuletzt gezeichnet hat. */
@Composable
fun PageHeading(text: String, at: StageName, ink: Color, heading: String, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val type = remember(context, heading) { StageType(context, heading) }
    val pen = remember { Pen(0) }
    Canvas(modifier.size(1.dp, (at.y + at.size * (INK_BOTTOM + DESCENDER)).dp)) { pen.name(this, type, text, at, ink) }
}

@Composable
private fun Hint(box: Rect, text: String, type: StageType, textSize: Double, colors: StageColors, alpha: () -> Float, onClick: () -> Unit) {
    val px = LocalDensity.current.density
    val tapped by rememberUpdatedState(onClick)
    Canvas(
        Modifier
            .offset { IntOffset((box.x * px).roundToInt(), (box.y * px).roundToInt()) }
            .size(box.width.dp, box.height.dp)
            .graphicsLayer { this.alpha = alpha() }
            .semantics {
                role = Role.Button
                contentDescription = text
                onClick { tapped(); true }
            }
            .pointerInput(Unit) { detectTapGestures { tapped() } },
    ) {
        drawRoundRect(colors.dot, cornerRadius = CornerRadius(this.size.height / 2))
        val size = HINT_TEXT * textSize
        text(type.bold, text, 18.0, StageType.baseline(box.height, size), size, colors.dotInk)
    }
}

@Composable
private fun Dot(pulseMs: Int, dash: Boolean, colors: StageColors, box: () -> Bar?, modifier: Modifier) {
    var lit by remember { mutableStateOf(true) }
    // Zwei Bilder je Blinken statt einer laufenden Animation, das schont den Akku.
    LaunchedEffect(pulseMs) {
        lit = true
        while (pulseMs > 0) {
            delay(pulseMs / 2L)
            lit = !lit
        }
    }
    Canvas(modifier) {
        val at = box() ?: return@Canvas
        val size = PixelSize((at.width * density).toFloat(), (at.height * density).toFloat())
        val corner = CornerRadius((at.radius * density).toFloat())
        drawRoundRect(colors.dot, Offset(center.x - size.width / 2, center.y - size.height / 2), size, corner)
        if (dash && lit) {
            val bar = PixelSize(3.dp.toPx(), size.height * 0.36f)
            drawRect(colors.dotInk, Offset(center.x - bar.width / 2, center.y - bar.height / 2), bar)
        }
    }
}
