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
private val SCENES = listOf("Wechsel", "Ziehen")

class Result(val label: String, val frames: Int, val deltas: List<Double>, val period: Double)

/** Zeichnet die Felder wie die App (Keile, Namen, Punkt) und treibt die Bewegung über Choreographer. */
class FieldView(context: Context, private val onDone: (List<Result>) -> Unit) : View(context) {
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
    private var period = 16.6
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
        period = 1000.0 / (display?.refreshRate ?: 60f)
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
                results += Result("${c.first} Felder, ${c.second}", deltas.size, deltas, period)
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
    private lateinit var panel: ScrollView

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        root = FrameLayout(this)
        field = FieldView(this) { showResults(it) }
        field.visibility = View.GONE
        root.addView(field, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)

        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 64, 32, 32)
        }
        start = Button(this).apply { text = "Messung starten (ca. 50 s)"; setOnClickListener { run() } }
        copy = Button(this).apply { text = "Ergebnis kopieren"; visibility = View.GONE; setOnClickListener { copyOut() } }
        out = TextView(this).apply {
            setTextIsSelectable(true)
            typeface = android.graphics.Typeface.MONOSPACE
            textSize = 12f
            text = "Halte das Handy ruhig, Energiesparmodus aus. Die Messung zeigt 5, 8 und 12 Felder, " +
                "je einmal beim Öffnen/Schließen und beim Ziehen des Punkts, jeweils 8 s."
        }
        box.addView(start); box.addView(copy); box.addView(out)
        panel = ScrollView(this).apply { setBackgroundColor(Color.WHITE); addView(box) }
        root.addView(panel, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        setContentView(root)
    }

    private fun run() {
        panel.visibility = View.GONE
        field.visibility = View.VISIBLE
        field.post { field.begin() }
    }

    private fun showResults(list: List<Result>) {
        field.visibility = View.GONE
        panel.visibility = View.VISIBLE
        val d = resources.displayMetrics
        val hz = windowManager.defaultDisplay.refreshRate
        val sb = StringBuilder()
        sb.appendLine("Blossom Felder-Messung 1.0")
        sb.appendLine("Gerät: ${Build.MANUFACTURER} ${Build.MODEL} (Android ${Build.VERSION.RELEASE}, API ${Build.VERSION.SDK_INT})")
        sb.appendLine("Bildwiederholrate: %.1f Hz (Sollzeit %.1f ms)".format(hz, 1000.0 / hz))
        sb.appendLine("Bildschirm: ${d.widthPixels}x${d.heightPixels} px, Dichte ${d.density}")
        sb.appendLine()
        for (r in list) {
            val s = r.deltas.sorted()
            if (s.isEmpty()) continue
            fun q(p: Double) = s[((s.size - 1) * p).toInt()]
            val jank = s.count { it > r.period * 1.5 }
            val big = s.count { it > r.period * 3 }
            sb.appendLine(r.label)
            sb.appendLine("  Bilder ${r.frames}, Median %.1f ms, p95 %.1f, p99 %.1f, max %.1f".format(q(0.5), q(0.95), q(0.99), s.last()))
            sb.appendLine("  Aussetzer (>1,5x Sollzeit): $jank (%.1f %%), schwere (>3x): $big".format(jank * 100.0 / s.size))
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
