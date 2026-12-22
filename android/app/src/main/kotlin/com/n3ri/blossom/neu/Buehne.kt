package com.n3ri.blossom.neu

import android.app.Activity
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
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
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
import androidx.compose.ui.geometry.Offset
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.preferredFrameRate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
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
import androidx.compose.ui.geometry.Size as PixelSize

/** Text, Gewicht und Farben eines Felds, fertig für die Bühne. */
data class StageField(val text: FieldText, val weight: Weighted, val color: Color, val large: Color, val ink: Color)

/** Farben, die nicht zu einem Feld gehören. */
data class StageColors(val dot: Color, val dotInk: Color, val fresh: Color, val freshInk: Color)

/** Beschriftungen für TalkBack und der Hinweis am Punkt, aus den Ressourcen des Aufrufers. */
data class StageLabels(val field: (StageField) -> String, val back: String, val hint: String)

private class Picture(val frame: Frame, val names: List<StageName>)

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

    /** Wie weit ein offenes Feld schon zur Startseite gezogen ist, 0 bis 1. */
    internal var near = 0.0
        private set

    /** Nach dem Ziehen geht die nächste Bewegung schneller: Faktor auf ihre Dauer. */
    internal var pace = 1.0

    private val mutex = MutatorMutex()

    val frame: Frame? get() = picture?.frame
    internal val names: List<StageName> get() = picture?.names.orEmpty()

    private fun settle(scene: Scene, frame: Frame = scene.frame) {
        picture = Picture(frame, scene.names)
        lines = scene.lines
        linesAlpha = 1f
        resting = scene
    }

    /**
     * Fährt von der gezeigten Lage zu [scene]; [durationMs] 0 springt. Text erscheint, wenn die Felder zu
     * 93 % am Ziel sind. Der Name [stays] wandert auch über weite Wege.
     */
    internal suspend fun go(scene: Scene, size: Size, curve: List<Double>, durationMs: Double, textMs: Double, stays: Int) = mutex.mutate {
        val from = picture
        val wanted = durationMs * pace
        pace = 1.0
        if (resting === scene) return@mutate
        // Nach der Rückkehr von einem Eintrag steht schon alles am Ziel.
        val there = from != null && from.names == scene.names && from.frame.dot == scene.frame.dot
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
                    )
                } else if (picture?.names !== scene.names) {
                    picture = Picture(to, scene.names)
                }
                if (progress < wait) {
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
                    if (!still) picture = Picture(frame, next)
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
 * zurück zum Start. [page] ist der Inhalt des offenen Felds und bekommt den Platz für die Überschrift und
 * den Abstand nach unten, beides in dp.
 */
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
    state: StageState = remember { StageState() },
    page: (@Composable (open: Int, heading: StageName, below: Double) -> Unit)? = null,
) = BoxWithConstraints(modifier.fillMaxSize()) {
    val density = LocalDensity.current
    val px = density.density.toDouble()
    val size = Size(maxWidth.value.toDouble(), maxHeight.value.toDouble())
    val insets = WindowInsets.safeDrawing
    val direction = LocalLayoutDirection.current
    val safe = Safe(
        insets.getLeft(density, direction) / px,
        insets.getTop(density) / px,
        insets.getRight(density, direction) / px,
        insets.getBottom(density) / px,
    )
    val context = LocalContext.current
    val type = remember(context, ui.fonts.heading) { StageType(context, ui.fonts.heading) }
    val input = remember(fields, size, safe, evening, ui.side, ui.fonts.size, labels.hint, type) {
        SceneInput(fields.map { it.text }, fields.map { it.weight }, size, safe, evening, ui.side != "left", ui.fonts.size / 18.0, labels.hint, type)
    }
    // Den Satz der Startseite rechnet ein anderer Thread; bei vielen Feldern dauert er länger als ein Bild.
    val home by produceState<Pair<SceneInput, Scene>?>(null, input) { value = input to withContext(Dispatchers.Default) { startScene(input) } }
    val scene = remember(input, open, home) {
        if (open in fields.indices) openScene(open, input) else home?.takeIf { it.first === input }?.second
    }

    val still = reducesMotion(ui.motion)
    fun lasts(block: MotionBlock) = if (still) 0.0 else block.durationMs * 100.0 / ui.motion.speed
    val textMs = max(1.0, lasts(ui.motion.text))
    suspend fun move(to: Scene, block: MotionBlock, stays: Int) =
        state.go(to, size, block.curve.map { it.toDouble() }, lasts(block), textMs, stays)

    val previous = remember { intArrayOf(open) }
    LaunchedEffect(scene) {
        val target = scene ?: return@LaunchedEffect
        val before = previous[0]
        previous[0] = open
        val block = if (open == before) ui.motion.release else if (open >= 0) ui.motion.open else ui.motion.close
        move(target, block, if (open >= 0) open else before)
    }
    FastWindow(state.moving)

    val scope = rememberCoroutineScope()
    val openNow by rememberUpdatedState(open)
    val openField by rememberUpdatedState(onOpen)
    val openEntry by rememberUpdatedState(onEntry)
    val inputNow by rememberUpdatedState(input)
    fun point(at: Offset) = Point(at.x / px, at.y / px)

    fun tapped(at: Point) {
        val hit = state.lines.flatten().find { line ->
            line.p.opens != null && at.x in line.x - 8..line.x + line.width + 8 && at.y in line.top - 6..line.top + line.p.lineHeight + 6
        }
        val entry = hit?.p?.opens
        if (entry != null && openNow < 0 && state.linesAlpha > 0.5f) return openEntry(entry)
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
            pen.lines(this, type, state.lines, state.linesAlpha, fields, colors)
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

        if (open < 0 && labels.hint.isNotEmpty() && resting != null && !state.pulled) {
            val box = hintBox(resting.frame, input)
            if (box != null) Hint(box, labels.hint, type, input.textSize, colors, alpha = { state.linesAlpha }, onHint)
        }

        Dot(
            pulseMs = if (still) 0 else ui.motion.dotPulse.durationMs,
            colors = colors,
            diameter = { (state.frame?.radius ?: 0.0) * 2 * px },
            modifier = Modifier
                .offset {
                    val f = state.frame ?: return@offset IntOffset.Zero
                    IntOffset(((f.dot.x - DOT_AREA / 2) * px).roundToInt(), ((f.dot.y - DOT_AREA / 2) * px).roundToInt())
                }
                .size(DOT_AREA.dp)
                // Der Punkt liegt dort, wo die Zurück-Geste beginnt.
                .systemGestureExclusion()
                // Auf der Startseite öffnet er später die Leiste. Bis dahin lässt er sich nur ziehen.
                .then(
                    if (open < 0) Modifier.pointerInput(Unit) { detectTapGestures { } }
                    else Modifier
                        .semantics {
                            role = Role.Button
                            contentDescription = labels.back
                            onClick { openField(-1); true }
                        }
                        .pointerInput(Unit) { detectTapGestures { openField(-1) } },
                ),
        )
    }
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

    fun lines(scope: DrawScope, type: StageType, lines: List<List<Line>>, alpha: Float, fields: List<StageField>, colors: StageColors) {
        if (alpha <= 0f) return
        val density = scope.density
        lines.forEachIndexed { i, own ->
            for (line in own) {
                val p = line.p
                if (p.fresh) {
                    val pad = LABEL_PAD * p.size
                    scope.drawRect(
                        colors.fresh,
                        Offset(((line.x - pad) * density).toFloat(), (line.top * density).toFloat()),
                        PixelSize(((line.width + 2 * pad) * density).toFloat(), (p.lineHeight * density).toFloat()),
                        alpha = alpha,
                    )
                }
                val ink = if (p.fresh) colors.freshInk else fields[i].ink
                scope.text(if (p.bold) type.bold else type.regular, line.text, line.x, line.top + StageType.baseline(p.lineHeight, p.size), p.size, ink.copy(alpha = ink.alpha * alpha))
            }
        }
    }
}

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
        drawRoundRect(colors.dot, cornerRadius = androidx.compose.ui.geometry.CornerRadius(this.size.height / 2))
        val size = HINT_TEXT * textSize
        text(type.bold, text, 18.0, StageType.baseline(box.height, size), size, colors.dotInk)
    }
}

@Composable
private fun Dot(pulseMs: Int, colors: StageColors, diameter: () -> Double, modifier: Modifier) {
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
        val d = diameter().toFloat()
        drawCircle(colors.dot, d / 2)
        if (lit) {
            val bar = PixelSize(3.dp.toPx(), d * 0.36f)
            drawRect(colors.dotInk, Offset(center.x - bar.width / 2, center.y - bar.height / 2), bar)
        }
    }
}
