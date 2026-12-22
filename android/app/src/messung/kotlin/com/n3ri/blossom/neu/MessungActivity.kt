package com.n3ri.blossom.neu

import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Log
import android.view.FrameMetrics
import android.view.MotionEvent
import android.view.Window
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.R
import java.util.Locale
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlinx.coroutines.delay

/**
 * Misst die echte Bühne auf einem Gerät: 5, 8 und 12 Felder, je einmal beim Öffnen und Schließen und beim
 * Ziehen des Punkts. Gleiche Abschnitte und Werte wie die Mess-App 1.2 (einfaches View-Zeichnen), damit
 * sich beide Berichte vergleichen lassen. Der Bericht steht auch unter `BlossomMessung` im Log.
 */
class MessungActivity : ComponentActivity() {
    /** Ein Bild in ms. [gap]: Abstand zum Bild davor, 0 beim ersten. */
    private class Shot(val gap: Double, val draw: Double, val issue: Double, val gpu: Double, val total: Double, val late: Boolean)

    private class Part(val label: String, val hzStart: Float, val hzEnd: Float, val shots: List<Shot>, val dropped: Int)

    private val lock = Any()
    private var shots = mutableListOf<Shot>()
    private var lastVsync = 0L
    private var dropped = 0
    private val thread = HandlerThread("frame-metrics")

    private val listener = Window.OnFrameMetricsAvailableListener { _, m, missed ->
        fun ms(metric: Int) = m.getMetric(metric) / 1e6
        val modern = Build.VERSION.SDK_INT >= 31
        val total = ms(FrameMetrics.TOTAL_DURATION)
        val vsync = m.getMetric(FrameMetrics.INTENDED_VSYNC_TIMESTAMP)
        synchronized(lock) {
            shots += Shot(
                gap = if (lastVsync == 0L) 0.0 else (vsync - lastVsync) / 1e6,
                draw = ms(FrameMetrics.DRAW_DURATION),
                issue = ms(FrameMetrics.COMMAND_ISSUE_DURATION),
                gpu = if (modern) ms(FrameMetrics.GPU_DURATION) else 0.0,
                total = total,
                late = total > if (modern) ms(FrameMetrics.DEADLINE) else 1000.0 / hz(),
            )
            lastVsync = vsync
            dropped += missed
        }
    }

    private fun reset() = synchronized(lock) {
        shots = mutableListOf()
        lastVsync = 0L
        dropped = 0
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        thread.start()
        window.addOnFrameMetricsAvailableListener(listener, Handler(thread.looper))
        setContent { Screen() }
    }

    override fun onDestroy() {
        window.removeOnFrameMetricsAvailableListener(listener)
        thread.quitSafely()
        super.onDestroy()
    }

    private enum class Mode { PANEL, MEASURE, TRY }

    @Composable
    private fun Screen() {
        var mode by remember { mutableStateOf(Mode.PANEL) }
        var parts by remember { mutableStateOf(emptyList<Part>()) }
        when (mode) {
            Mode.PANEL -> Panel(parts, start = { mode = Mode.MEASURE }, attempt = { mode = Mode.TRY })
            Mode.TRY -> {
                var open by remember { mutableIntStateOf(-1) }
                BackHandler { if (open >= 0) open = -1 else mode = Mode.PANEL }
                Stage(8, open, remember { StageState() }) { open = it }
            }
            Mode.MEASURE -> Measuring {
                parts = it
                mode = Mode.PANEL
            }
        }
    }

    @Composable
    private fun Panel(parts: List<Part>, start: () -> Unit, attempt: () -> Unit) {
        val text = remember(parts) { if (parts.isEmpty()) "" else report(parts) }
        Column(
            Modifier.fillMaxSize().background(Color.White).safeDrawingPadding().padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SelectionContainer(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                if (text.isEmpty()) Text(stringResource(R.string.messung_intro), color = Color.Black, fontSize = 17.sp)
                else Text(text, color = Color.Black, fontSize = 12.sp, lineHeight = 16.sp, fontFamily = FontFamily.Monospace)
            }
            if (parts.isNotEmpty()) {
                Big(stringResource(R.string.messung_share)) { share(text) }
                Big(stringResource(R.string.messung_frames)) { share(csv(parts)) }
            }
            Big(stringResource(R.string.messung_try), attempt)
            Big(stringResource(if (parts.isEmpty()) R.string.messung_start else R.string.messung_again), start)
        }
    }

    @Composable
    private fun Big(label: String, onClick: () -> Unit) =
        Button(onClick, Modifier.fillMaxWidth().heightIn(min = 56.dp)) { Text(label, fontSize = 17.sp) }

    @Composable
    private fun Measuring(done: (List<Part>) -> Unit) {
        var count by remember { mutableIntStateOf(COUNTS.first()) }
        var open by remember { mutableIntStateOf(-1) }
        val state = remember(count) { StageState() }
        key(count) { Stage(count, open, state) { open = it } }
        LaunchedEffect(Unit) {
            val parts = mutableListOf<Part>()
            for (n in COUNTS) {
                open = -1
                count = n
                // Erster Aufbau, Laden der Schriften und Satz zählen nicht mit.
                delay(1500)
                for (dragging in listOf(false, true)) {
                    reset()
                    val before = hz()
                    if (dragging) circle() else repeat((SECONDS * 1000 / STEP_MS).toInt()) { step ->
                        open = if (step % 2 == 0) step / 2 % n else -1
                        delay(STEP_MS)
                    }
                    val after = hz()
                    // FrameMetrics kommen verzögert.
                    delay(150)
                    val (list, missed) = synchronized(lock) { shots.toList() to dropped }
                    parts += Part("$n Felder, ${if (dragging) "Ziehen" else "Wechsel"}", before, after, list, missed)
                    open = -1
                    delay(900)
                }
            }
            report(parts).lines().forEach { Log.i("BlossomMessung", it) }
            done(parts)
        }
    }

    /** Zieht den Punkt mit nachgestellten Berührungen im Kreis, durch denselben Code wie ein Finger. */
    private suspend fun circle() {
        val view = window.decorView
        val density = resources.displayMetrics.density
        val size = Size(view.width / density.toDouble(), view.height / density.toDouble())
        val dot = startFrame(List(5) { 0.2 }, size, right = true).dot
        val down = SystemClock.uptimeMillis()
        fun send(action: Int, x: Double, y: Double) {
            val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, (x * density).toFloat(), (y * density).toFloat(), 0)
            view.dispatchTouchEvent(event)
            event.recycle()
        }
        send(MotionEvent.ACTION_DOWN, dot.x, dot.y)
        val begin = withFrameNanos { it }
        var x = dot.x
        var y = dot.y
        while (true) {
            val seconds = withFrameNanos { it - begin } / 1e9
            if (seconds > SECONDS) break
            val angle = seconds * 2 * PI / 3
            // Gleitet vom Ruheplatz in die Kreisbahn der Mess-App.
            val into = (seconds / 0.4).coerceAtMost(1.0)
            x = dot.x + (size.width / 2 + cos(angle) * size.width * 0.3 - dot.x) * into
            y = dot.y + (size.height / 2 + sin(angle * 1.3) * size.height * 0.3 - dot.y) * into
            send(MotionEvent.ACTION_MOVE, x, y)
        }
        send(MotionEvent.ACTION_CANCEL, x, y)
    }

    @Composable
    private fun Stage(count: Int, open: Int, state: StageState, onOpen: (Int) -> Unit) = FieldStage(
        fields = remember(count) { sample(count) },
        ui = DEFAULT_UI.copy(motion = MotionConfig(reduce = "off")),
        evening = false,
        colors = StageColors(Color(0xFF0A0A0A), Color.White, Color.White, Color(0xFF0A0A0A)),
        open = open,
        onOpen = onOpen,
        onDot = { onOpen(-1) },
        onEntry = {},
        onHint = {},
        labels = StageLabels({ it.text.name }, "Zurück zum Start", "", "", ""),
        state = state,
    )

    @Suppress("DEPRECATION")
    private fun hz(): Float = windowManager.defaultDisplay.refreshRate

    @Suppress("DEPRECATION")
    private fun report(parts: List<Part>) = buildString {
        fun line(format: String, vararg values: Any) = appendLine(format.format(Locale.GERMANY, *values))
        fun pct(list: List<Double>, p: Double) = if (list.isEmpty()) 0.0 else list.sorted().let { it[((it.size - 1) * p).toInt()] }
        val screen = resources.displayMetrics
        val modes = windowManager.defaultDisplay.supportedModes.map { it.refreshRate }.distinct().sorted()
        line("Blossom Felder-Messung, echte Bühne (Compose)")
        line("Gerät: %s %s (Android %s, API %d)", Build.MANUFACTURER, Build.MODEL, Build.VERSION.RELEASE, Build.VERSION.SDK_INT)
        line("Bildwiederholrate: %.1f Hz aktuell, Modi: %s Hz", hz(), modes.joinToString { "%.0f".format(Locale.GERMANY, it) })
        line("Bildschirm: %dx%d px, Dichte %.2f", window.decorView.width, window.decorView.height, screen.density)
        line("Aussetzer: Bildabstand > 1,5x Median des Abschnitts; verspätet: Bild fertig nach seiner Frist (FrameMetrics)")
        for (part in parts) {
            val shots = part.shots
            // Zwischen zwei Wechseln ruht die Bühne absichtlich, diese Pausen sind keine Aussetzer.
            val gaps = shots.map { it.gap }.filter { it > 0 && it < 100 }
            if (gaps.isEmpty()) continue
            val median = pct(gaps, 0.5)
            val jank = gaps.count { it > median * 1.5 }
            appendLine()
            line("%s", part.label)
            line("  Rate: Median %.1f ms = %.0f Hz (Anzeige %.0f -> %.0f Hz), Bilder <10,5 ms: %.0f %%", median, 1000 / median, part.hzStart, part.hzEnd, gaps.count { it < 10.5 } * 100.0 / gaps.size)
            line("  Bilder %d, p95 %.1f, p99 %.1f, max %.1f ms; Aussetzer: %d (%.1f %%), >3x: %d", shots.size, pct(gaps, 0.95), pct(gaps, 0.99), gaps.max(), jank, jank * 100.0 / gaps.size, gaps.count { it > median * 3 })
            fun of(pick: (Shot) -> Double) = shots.map(pick)
            line("  Zeichnen (UI) Median %.2f / p95 %.2f / max %.2f ms", pct(of { it.draw }, 0.5), pct(of { it.draw }, 0.95), of { it.draw }.max())
            line("  Befehle %.2f / p95 %.2f; GPU %.2f / p95 %.2f ms", pct(of { it.issue }, 0.5), pct(of { it.issue }, 0.95), pct(of { it.gpu }, 0.5), pct(of { it.gpu }, 0.95))
            line("  gesamt %.2f / p95 %.2f / p99 %.2f ms; verspätet %d von %d (%.1f %%)", pct(of { it.total }, 0.5), pct(of { it.total }, 0.95), pct(of { it.total }, 0.99), shots.count { it.late }, shots.size, shots.count { it.late } * 100.0 / shots.size)
            if (part.dropped > 0) line("  %d Messwerte gingen verloren", part.dropped)
        }
    }

    private fun csv(parts: List<Part>) = buildString {
        appendLine("abschnitt;bild;abstand_ms;zeichnen_ms;befehle_ms;gpu_ms;gesamt_ms;verspaetet")
        for (part in parts) part.shots.forEachIndexed { i, s ->
            appendLine("%s;%d;%.2f;%.2f;%.2f;%.2f;%.2f;%d".format(Locale.GERMANY, part.label, i + 1, s.gap, s.draw, s.issue, s.gpu, s.total, if (s.late) 1 else 0))
        }
    }

    private fun share(text: String) {
        startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null))
    }

    /** Mit Neuem und Themen, damit auch Zeilen gesetzt und gezeichnet werden. */
    private fun sample(count: Int): List<StageField> = SAMPLE.take(count).mapIndexed { i, (name, day) ->
        val color = Color(day)
        StageField(
            id = "$i",
            text = FieldText(
                name = name,
                freshText = if (i % 3 > 0) "${i % 3} neu" else "",
                newest = listOf("Packliste für das Zelt", "Neue Fahrpläne ab Mai").take(i % 3).mapIndexed { k, title -> EntryTitle(EntryKind.entries.first(), "$i-$k", title) },
                topics = listOf("Italien", "Bahnfahren", "Alte Karten", "Fähren").take(1 + i % 4),
            ),
            weight = Weighted(1.0 + i % 3 * 0.4, 1.0, 1.0),
            color = color,
            large = androidx.compose.ui.graphics.lerp(color, Color.White, 0.45f),
            ink = Color.Black,
        )
    }

    private companion object {
        val COUNTS = listOf(5, 8, 12)
        const val SECONDS = 8.0
        const val STEP_MS = 1000L
        val SAMPLE = listOf(
            "Reisen" to 0xFFFFC629, "Garten" to 0xFF62B4FF, "Server" to 0xFFBFD941, "Küche" to 0xFFD9C39B,
            "Musik" to 0xFF53CBC8, "Lesen" to 0xFFCF8550, "Sport" to 0xFFFF6FB0, "Fotos" to 0xFFB4C3D0,
            "Werkstatt" to 0xFFFF5A36, "Familie" to 0xFFF7BCCB, "Sprachen" to 0xFFB79FFF, "Finanzen" to 0xFF1FA97C,
        )
    }
}
