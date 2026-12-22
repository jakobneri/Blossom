package com.n3ri.blossom.messung

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.os.Build
import android.os.Bundle
import android.view.Choreographer
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.view.WindowInsets
import android.widget.TextView
import com.n3ri.blossom.neu.Frame
import com.n3ri.blossom.neu.Size
import com.n3ri.blossom.neu.Weighted
import com.n3ri.blossom.neu.dragFrame
import com.n3ri.blossom.neu.ease
import com.n3ri.blossom.neu.interpolate
import com.n3ri.blossom.neu.nearest
import com.n3ri.blossom.neu.openFrame
import com.n3ri.blossom.neu.shares
import com.n3ri.blossom.neu.startFrame
import com.n3ri.blossom.neu.Point
import com.n3ri.blossom.neu.isCompact
import com.n3ri.blossom.neu.wedges
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

private val CURVE = listOf(0.22, 1.0, 0.36, 1.0)
private const val MOVE_MS = 700L
private const val HOLD_MS = 500L
private const val SECONDS_PER_RUN = 8L
private val COUNTS = listOf(5, 8, 12)
private const val VERSION = "1.2"
private val SCENES = listOf("Wechsel", "Ziehen")

class Metrics(
    val draw: MutableList<Double> = ArrayList(), val issue: MutableList<Double> = ArrayList(),
    val gpu: MutableList<Double> = ArrayList(), val total: MutableList<Double> = ArrayList(),
    var late: Int = 0, var count: Int = 0,
)

class Result(
    val label: String, val frames: Int, val deltas: List<Double>, val hzStart: Float, val hzEnd: Float,
    val metrics: Metrics,
)

/** Zeichnet die Felder wie die App (Keile, Namen, Punkt) und treibt die Bewegung über Choreographer. */
class FieldView(
    context: Context,
    private val takeMetrics: () -> Metrics,
    private val onDone: (List<Result>) -> Unit,
) : View(context) {
    private var hzStart = 0f
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE; textAlign = Paint.Align.CENTER }
    private val black = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.BLACK }
    private val path = Path()

    private var frame: Frame? = null
    private var count = 8
    private val results = mutableListOf<Result>()
    private var runs = ArrayDeque<Pair<Int, String>>()
    private var current: Pair<Int, String>? = null
    private var last = 0L
    private var started = 0L
    private var deltas = ArrayList<Double>()
    private var running = false
    private var from: Frame? = null
    private var to: Frame? = null
    private var segmentStart = 0L
    private var open = false
    private var openIndex = 0
    private var parts = listOf<Double>()
    private var dragging = false

    fun begin() {
        results.clear()
        runs = ArrayDeque(COUNTS.flatMap { n -> SCENES.map { n to it } })
        keepScreenOn = true
        next()
    }

    private fun size() = Size(width.toDouble(), height.toDouble())

    private fun next() {
        val n = runs.removeFirstOrNull()
        if (n == null) {
            running = false
            keepScreenOn = false
            onDone(results.toList())
            return
        }
        current = n
        count = n.first
        val density = resources.displayMetrics.density.toDouble()
        val dp = Size(width / density, height / density)
        parts = shares(
            List(count) { Weighted(1.0 + (it * 7 % 5), 1.0 + (it * 3 % 4), 1.0) },
            evening = false,
            compact = isCompact(dp),
        )
        frame = scaled(startFrame(parts, dp, right = true), density)
        deltas = ArrayList()
        takeMetrics() // alte Werte verwerfen
        hzStart = display?.refreshRate ?: 0f
        last = 0L
        started = 0L
        open = false
        openIndex = 0
        segmentStart = 0L
        from = null
        to = null
        running = true
        Choreographer.getInstance().postFrameCallback(tick)
    }

    // Engine rechnet in dp, gezeichnet wird in Pixeln.
    private fun scaled(f: Frame, d: Double) = Frame(Point(f.dot.x * d, f.dot.y * d), f.radius * d, f.bounds)

    private val tick = object : Choreographer.FrameCallback {
        override fun doFrame(t: Long) {
            if (!running) return
            val now = t / 1_000_000L
            if (started == 0L) started = now
            if (last != 0L) deltas.add((t - last) / 1e6)
            last = t
            step(now)
            invalidate()
            if (now - started >= SECONDS_PER_RUN * 1000) {
                val c = current!!
                results += Result("${c.first} Felder, ${c.second}", deltas.size, deltas, hzStart, display?.refreshRate ?: 0f, takeMetrics())
                next()
            } else Choreographer.getInstance().postFrameCallback(this)
        }
    }

    private fun step(now: Long) {
        val density = resources.displayMetrics.density.toDouble()
        val dp = Size(width / density, height / density)
        val c = current ?: return
        if (c.second == "Wechsel") {
            if (segmentStart == 0L) segmentStart = now
            val elapsed = now - segmentStart
            if (to == null) {
                from = frame
                val target = if (open) startFrame(parts, dp, right = true) else openFrame(openIndex, count, dp)
                to = nearest(from!!, scaled(target, density))
            }
            val p = (elapsed.toDouble() / MOVE_MS).coerceIn(0.0, 1.0)
            frame = interpolate(from!!, to!!, ease(CURVE, p), size())
            if (elapsed >= MOVE_MS + HOLD_MS) {
                open = !open
                if (!open) openIndex = (openIndex + 1) % count
                segmentStart = now
                from = null
                to = null
            }
        } else {
            // Punkt kreist über den Bildschirm, wie beim Ziehen mit dem Finger.
            val base = frame ?: return
            val a = (now - started) / 1000.0 * 2 * PI / 3.0
            val dot = Point(width / 2.0 + cos(a) * width * 0.3, height / 2.0 + sin(a * 1.3) * height * 0.3)
            frame = dragFrame(base, dot, size())
        }
    }

    override fun onDraw(canvas: Canvas) {
        canvas.drawColor(Color.BLACK)
        val f = frame ?: return
        val density = resources.displayMetrics.density
        val inv = 1.0 / density
        val dpFrame = Frame(Point(f.dot.x * inv, f.dot.y * inv), f.radius * inv, f.bounds)
        val groups = wedges(dpFrame, Size(width * inv.toDouble(), height * inv.toDouble()))
        text.textSize = 15 * density
        groups.forEachIndexed { i, polys ->
            fill.color = Color.HSVToColor(floatArrayOf(i * 360f / groups.size, 0.55f, 0.85f))
            var cx = 0f; var cy = 0f; var n = 0
            for (poly in polys) {
                path.reset()
                poly.forEachIndexed { k, p ->
                    val x = (p.x * density).toFloat(); val y = (p.y * density).toFloat()
                    if (k == 0) path.moveTo(x, y) else path.lineTo(x, y)
                    cx += x; cy += y; n++
                }
                path.close()
                canvas.drawPath(path, fill)
            }
            if (n > 0) canvas.drawText("Feld ${i + 1}", cx / n, cy / n, text)
        }
        canvas.drawCircle(f.dot.x.toFloat(), f.dot.y.toFloat(), f.radius.toFloat(), black)
    }
}

class MessungActivity : Activity() {
    private lateinit var out: TextView
    private lateinit var copy: Button
    private lateinit var start: Button
    private lateinit var field: FieldView
    private lateinit var root: FrameLayout
    private lateinit var panel: LinearLayout
    private var metrics = Metrics()
    private val thread = android.os.HandlerThread("frame-metrics").apply { start() }

    private fun drain(): Metrics = synchronized(this) { metrics.also { metrics = Metrics() } }

    private fun requestHighRate() {
        // 1) Modus mit der höchsten Rate bei gleicher Auflösung wählen.
        val d = windowManager.defaultDisplay
        val cur = d.mode
        val best = d.supportedModes.filter {
            it.physicalWidth == cur.physicalWidth && it.physicalHeight == cur.physicalHeight
        }.maxByOrNull { it.refreshRate }
        val lp = window.attributes
        if (best != null) { lp.preferredDisplayModeId = best.modeId; lp.preferredRefreshRate = best.refreshRate }
        window.attributes = lp
        // 2) Ab Android 15 beurteilt das System die Rate pro View; ohne Wunsch bleibt eine Animation ohne Touch bei 60 Hz.
        if (Build.VERSION.SDK_INT >= 35) field.setRequestedFrameRate(View.REQUESTED_FRAME_RATE_CATEGORY_HIGH)
    }

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        root = FrameLayout(this)
        field = FieldView(this, { drain() }) { showResults(it) }
        field.visibility = View.GONE
        root.addView(field, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)

        val d = resources.displayMetrics.density
        val pad = (20 * d).toInt()
        // Text oben (scrollbar), große Knöpfe unten im Daumenbereich.
        out = TextView(this).apply {
            setTextIsSelectable(true)
            typeface = android.graphics.Typeface.MONOSPACE
            textSize = 13f
            setTextColor(Color.BLACK)
            text = "Halte das Handy ruhig, Energiesparmodus aus. Die Messung zeigt 5, 8 und 12 Felder, " +
                "je einmal beim Öffnen/Schließen und beim Ziehen des Punkts, jeweils 8 s."
        }
        val scroll = ScrollView(this).apply { addView(out) }
        fun big(label: String, click: () -> Unit) = Button(this).apply {
            text = label
            textSize = 18f
            minimumHeight = (64 * d).toInt()
            setOnClickListener { click() }
        }
        start = big("Messung starten (ca. 50 s)") { run() }
        copy = big("Ergebnis kopieren") { copyOut() }.apply { visibility = View.GONE }
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(scroll, LinearLayout.LayoutParams(-1, 0, 1f))
            addView(copy, LinearLayout.LayoutParams(-1, -2).apply { topMargin = pad / 2 })
            addView(start, LinearLayout.LayoutParams(-1, -2).apply { topMargin = pad / 2 })
        }
        panel = box
        panel.setBackgroundColor(Color.WHITE)
        // Ab Android 15 zeichnet die App hinter Statusleiste, Kamera-Ausschnitt und Navigationsleiste.
        panel.setOnApplyWindowInsetsListener { v, insets ->
            val i = if (Build.VERSION.SDK_INT >= 30) {
                insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                    .let { intArrayOf(it.left, it.top, it.right, it.bottom) }
            } else @Suppress("DEPRECATION") intArrayOf(
                insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
                insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
            )
            v.setPadding(i[0] + pad, i[1] + pad, i[2] + pad, i[3] + pad)
            insets
        }
        root.addView(panel, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        setContentView(root)
        window.addOnFrameMetricsAvailableListener({ _, fm, _ ->
            synchronized(this) {
                val m = metrics
                m.count++
                m.draw += fm.getMetric(android.view.FrameMetrics.DRAW_DURATION) / 1e6
                m.issue += fm.getMetric(android.view.FrameMetrics.COMMAND_ISSUE_DURATION) / 1e6
                m.total += fm.getMetric(android.view.FrameMetrics.TOTAL_DURATION) / 1e6
                if (Build.VERSION.SDK_INT >= 31) {
                    m.gpu += fm.getMetric(android.view.FrameMetrics.GPU_DURATION) / 1e6
                    if (fm.getMetric(android.view.FrameMetrics.TOTAL_DURATION) > fm.getMetric(android.view.FrameMetrics.DEADLINE)) m.late++
                }
            }
        }, android.os.Handler(thread.looper))
    }

    private fun run() {
        panel.visibility = View.GONE
        field.visibility = View.VISIBLE
        requestHighRate()
        field.post { field.begin() }
    }

    private fun showResults(list: List<Result>) {
        field.visibility = View.GONE
        panel.visibility = View.VISIBLE
        val d = resources.displayMetrics
        val disp = windowManager.defaultDisplay
        val modes = disp.supportedModes.map { it.refreshRate }.distinct().sorted().joinToString { "%.0f".format(it) }
        val sb = StringBuilder()
        sb.appendLine("Blossom Felder-Messung $VERSION")
        sb.appendLine("Gerät: ${Build.MANUFACTURER} ${Build.MODEL} (Android ${Build.VERSION.RELEASE}, API ${Build.VERSION.SDK_INT})")
        sb.appendLine("Bildwiederholrate: ${"%.1f".format(disp.refreshRate)} Hz aktuell, Modi: $modes Hz, angefordert: ${"%.0f".format(disp.supportedModes.maxOf { it.refreshRate })} Hz")
        sb.appendLine("Bildschirm: ${d.widthPixels}x${d.heightPixels} px, Dichte ${d.density}")
        sb.appendLine("Aussetzer: Bildabstand > 1,5x Median des Abschnitts; verspätet: Bild fertig nach seiner Frist (FrameMetrics)")
        sb.appendLine()
        fun pct(l: List<Double>, p: Double): Double { if (l.isEmpty()) return 0.0; val x = l.sorted(); return x[((x.size - 1) * p).toInt()] }
        for (r in list) {
            val s = r.deltas.sorted()
            if (s.isEmpty()) continue
            val med = pct(s, 0.5)
            val jank = s.count { it > med * 1.5 }
            val fast = s.count { it < 10.5 } * 100.0 / s.size
            val m = r.metrics
            sb.appendLine(r.label)
            sb.appendLine("  Rate: Median %.1f ms = %.0f Hz (Anzeige %.0f -> %.0f Hz), Bilder <10,5 ms: %.0f %%".format(med, 1000 / med, r.hzStart, r.hzEnd, fast))
            sb.appendLine("  Bilder ${r.frames}, p95 %.1f, p99 %.1f, max %.1f ms; Aussetzer: $jank (%.1f %%), >3x: ${s.count { it > med * 3 }}".format(pct(s, 0.95), pct(s, 0.99), s.last(), jank * 100.0 / s.size))
            sb.appendLine("  Zeichnen (UI) Median %.2f / p95 %.2f / max %.2f ms; Befehle %.2f; GPU %.2f / p95 %.2f; gesamt %.2f / p95 %.2f; verspätet ${m.late} von ${m.count}".format(
                pct(m.draw, .5), pct(m.draw, .95), m.draw.maxOrNull() ?: 0.0, pct(m.issue, .5), pct(m.gpu, .5), pct(m.gpu, .95), pct(m.total, .5), pct(m.total, .95)))
        }
        out.text = sb.toString()
        copy.visibility = View.VISIBLE
        start.text = "Noch einmal messen"
    }

    private fun copyOut() {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText("Messung", out.text))
        copy.text = "Kopiert"
    }
}
