// Feld-Engine, Gegenstück zu web/src/neu/felder/engine.ts: gleiche Namen, gleiche Ergebnisse,
// beide ändern sich zusammen. Alle Längen in dp, erst beim Zeichnen mit der Dichte malnehmen.
package com.n3ri.blossom.neu

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

data class Point(val x: Double, val y: Double)

/** Konvexes Vieleck, Ecken im Uhrzeigersinn auf dem Bildschirm. */
typealias Polygon = List<Point>

data class Size(val width: Double, val height: Double)

/** Lage aller Felder: Feld i liegt zwischen `bounds[i]` und `bounds[i + 1]` (Bogenmaß, y nach unten). */
class Frame(val dot: Point, val radius: Double, val bounds: DoubleArray)

data class Weighted(val weightDay: Double, val weightEvening: Double, val usage: Double)

const val TAU = PI * 2
private const val RAYS = 1440

/** Bis zu dieser Breite gilt die Anordnung fürs Handy. */
const val COMPACT_WIDTH = 900.0

/** Ab diesem Anteil an der Fläche öffnet Loslassen des Punkts das Feld. */
const val OPEN_SHARE = 0.42

private fun lerp(a: Double, b: Double, t: Double) = a + (b - a) * t

fun isCompact(size: Size) = size.width <= COMPACT_WIDTH

/** Maßstab für alle Längen; 1 bei einem üblichen Fenster. */
fun scaleOf(size: Size): Double =
    if (isCompact(size)) min(size.width / 390, size.height / 760).coerceIn(0.94, 1.5)
    else min(size.width / 1440, size.height / 900).coerceIn(0.86, 1.7)

// ---------- Gewichte ----------

/**
 * Anteil jedes Felds an der Fläche, zusammen 1. Kein Feld unter 5 %, am Handy 8,5 %. Reicht der
 * Platz dafür nicht, sinkt das Minimum auf drei Viertel des Durchschnitts.
 */
fun shares(fields: List<Weighted>, evening: Boolean, compact: Boolean): List<Double> {
    val weights = fields.map {
        val raw = max(0.0, (if (evening) it.weightEvening else it.weightDay) * it.usage)
        if (compact) raw.pow(0.72) else raw
    }
    val wanted = if (compact) 0.085 else 0.05
    return atLeast(weights, if (wanted * fields.size > 1) 0.75 / fields.size else wanted)
}

private fun atLeast(weights: List<Double>, min: Double): List<Double> {
    if (weights.sum() <= 0) return weights.map { 1.0 / weights.size }
    val fixed = mutableSetOf<Int>()
    while (true) {
        val rest = 1 - fixed.size * min
        val free = weights.filterIndexed { i, _ -> i !in fixed }.sum()
        val out = weights.mapIndexed { i, w -> if (i in fixed) min else w / free * rest }
        val small = out.indices.firstOrNull { it !in fixed && out[it] < min } ?: return out
        fixed += small
    }
}

/** Das Feld unter dem Zeiger wächst um [amount] %. */
fun grown(list: List<Double>, index: Int, amount: Double): List<Double> {
    val out = list.mapIndexed { i, v -> if (i == index) v * (1 + amount / 100) else v }
    val total = out.sum()
    return out.map { it / total }
}

// ---------- Geometrie ----------

/** Halbe Differenz der Abstandsquadrate, an denen ein Strahl das Fenster betritt und verlässt. */
private fun rayArea(dot: Point, angle: Double, size: Size): Double {
    var near = 0.0
    var far = Double.POSITIVE_INFINITY
    fun axis(p: Double, d: Double, end: Double): Boolean {
        if (abs(d) < 1e-9) return p in 0.0..end
        val u = -p / d
        val v = (end - p) / d
        near = max(near, min(u, v))
        far = min(far, max(u, v))
        return true
    }
    if (!axis(dot.x, cos(angle), size.width) || !axis(dot.y, sin(angle), size.height)) return 0.0
    return if (far > near) (far * far - near * near) / 2 else 0.0
}

/** Grenzwinkel ab [seam], sodass die Flächen den Anteilen entsprechen. */
fun splitByArea(dot: Point, size: Size, seam: Double, parts: List<Double>, span: Double = TAU): DoubleArray {
    val step = span / RAYS
    val covered = DoubleArray(RAYS + 1)
    for (i in 0 until RAYS) covered[i + 1] = covered[i] + rayArea(dot, seam + step * (i + 0.5), size) * step
    val perPart = covered[RAYS] / parts.sum()
    val bounds = DoubleArray(parts.size + 1)
    bounds[0] = seam
    var target = 0.0
    var i = 0
    for (k in 0 until parts.size - 1) {
        target += parts[k] * perPart
        while (i < RAYS - 1 && covered[i + 1] < target) i++
        bounds[k + 1] = seam + step * (i + (target - covered[i]) / max(1e-9, covered[i + 1] - covered[i]))
    }
    bounds[parts.size] = seam + span
    return bounds
}

private fun cut(polygon: Polygon, dot: Point, nx: Double, ny: Double): Polygon {
    val out = mutableListOf<Point>()
    polygon.forEachIndexed { i, a ->
        val b = polygon[(i + 1) % polygon.size]
        val da = (a.x - dot.x) * nx + (a.y - dot.y) * ny
        val db = (b.x - dot.x) * nx + (b.y - dot.y) * ny
        if (da >= 0) out += a
        if ((da >= 0) != (db >= 0)) {
            val t = da / (da - db)
            out += Point(lerp(a.x, b.x, t), lerp(a.y, b.y, t))
        }
    }
    return out
}

/** Keil zwischen zwei Winkeln, im Fenster beschnitten. Über 180° sind es zwei konvexe Teile. */
fun wedge(dot: Point, size: Size, from: Double, to: Double): List<Polygon> {
    if (to - from < 1e-4) return emptyList()
    val window = listOf(
        Point(0.0, 0.0),
        Point(size.width, 0.0),
        Point(size.width, size.height),
        Point(0.0, size.height),
    )
    fun between(a: Double, b: Double) = cut(cut(window, dot, -sin(a), cos(a)), dot, sin(b), -cos(b))
    val middle = (from + to) / 2
    val parts = if (to - from <= PI) listOf(between(from, to)) else listOf(between(from, middle), between(middle, to))
    return parts.filter { it.size > 2 }
}

/** Alle brauchbaren konvexen Ausschnitte eines Keils: Über 180° passt Text je nach Richtung in mehrere. */
fun cutouts(dot: Point, size: Size, from: Double, to: Double): List<Polygon> {
    if (to - from <= PI) return wedge(dot, size, from, to)
    val quarter = PI / 2
    val starts = mutableListOf(from, to - PI)
    var q = ceil(from / quarter)
    while (q * quarter <= to - PI + 1e-6) starts += q++ * quarter
    return starts.flatMap { wedge(dot, size, it, it + PI) }
}

/** Vielecke je Feld. */
fun wedges(frame: Frame, size: Size): List<List<Polygon>> =
    (0 until frame.bounds.size - 1).map { wedge(frame.dot, size, frame.bounds[it], frame.bounds[it + 1]) }

fun area(polygon: Polygon): Double {
    var twice = 0.0
    polygon.forEachIndexed { i, a ->
        val b = polygon[(i + 1) % polygon.size]
        twice += a.x * b.y - b.x * a.y
    }
    return abs(twice) / 2
}

/** Tatsächlicher Anteil jedes Felds am Fenster. */
fun areaShares(frame: Frame, size: Size): List<Double> =
    wedges(frame, size).map { parts -> parts.sumOf(::area) / (size.width * size.height) }

/** Feld an einer Stelle des Fensters. */
fun fieldAt(frame: Frame, at: Point): Int {
    val start = frame.bounds[0]
    val angle = start + (atan2(at.y - frame.dot.y, at.x - frame.dot.x) - start).mod(TAU)
    val next = frame.bounds.indexOfFirst { it > angle }
    return if (next < 1) frame.bounds.size - 2 else next - 1
}

// ---------- Anordnungen ----------

/** Dreht Grenzen, die mit Feld [first] beginnen, zurück auf die Reihenfolge der Felder. */
fun rotate(bounds: DoubleArray, first: Int): DoubleArray {
    val n = bounds.size - 1
    val out = DoubleArray(n + 1)
    for (j in 0 until n) {
        val i = (first + j) % n
        out[i] = if (i < first) bounds[j] - TAU else bounds[j]
    }
    out[n] = out[0] + TAU
    return out
}

/** Startseite: in breiten Fenstern Punkt in der Mitte, am Handy unter dem Daumen. */
fun startFrame(parts: List<Double>, size: Size, right: Boolean): Frame {
    val scale = scaleOf(size)
    if (!isCompact(size)) {
        val dot = Point(size.width * 0.515, size.height * 0.54)
        return Frame(dot, 46 * scale, splitByArea(dot, size, -1.62, parts))
    }
    val radius = 38 * scale
    if (right) {
        val dot = Point(size.width - 50 * scale, size.height * 0.535)
        return Frame(dot, radius, splitByArea(dot, size, 0.0, parts))
    }
    // Links beginnt das größte Feld oben, sonst stünden seine Zeilen unter der Hand.
    val dot = Point(50 * scale, size.height * 0.535)
    val first = parts.indexOf(parts.maxOrNull() ?: 0.0).coerceAtLeast(0)
    val ordered = parts.indices.map { parts[(first + it) % parts.size] }
    return Frame(dot, radius, rotate(splitByArea(dot, size, PI, ordered), first))
}

private val FAN_WIDE = doubleArrayOf(0.0, 96.0, 132.0, 168.0, 200.0, 228.0, 250.0)
private val FAN_COMPACT = doubleArrayOf(0.0, 90.0, 126.0, 156.0, 184.0, 212.0, 230.0)

/** Ein Feld offen, die anderen als Fächer am unteren Rand, gleichmäßig nach rechts und links verteilt. */
fun openFrame(open: Int, count: Int, size: Size): Frame {
    val (width, height) = size
    val compact = isCompact(size)
    val scale = scaleOf(size)
    val right = ceil((count - 1) / 2.0).toInt()
    val left = count - 1 - right
    val fan = min((if (compact) FAN_COMPACT else FAN_WIDE)[right] * scale, height * 0.45)
    val dot = Point(width / 2, height - (if (compact) 58 else 54) * scale)
    fun angle(x: Double, y: Double) = atan2(y - dot.y, x - dot.x)
    fun positive(a: Double) = if (a < 0) a + TAU else a
    val bounds = DoubleArray(count + 1)
    bounds[0] = if (count > 1) positive(angle(0.0, height - fan)) else PI
    for (j in 1 until count) {
        bounds[j] = when {
            j <= right -> angle(width, height - fan * (right - j + 1) / right) + TAU
            j == right + 1 -> TAU * 1.25
            else -> positive(angle(0.0, height - fan * (j - right - 1) / left)) + TAU
        }
    }
    bounds[count] = bounds[0] + TAU
    return Frame(dot, (if (compact) 31 else 34) * scale, rotate(bounds, open))
}

// ---------- Bewegung ----------

private fun keepInside(dot: Point, radius: Double, size: Size): Point {
    fun inside(v: Double, end: Double) = if (end < 2 * radius) end / 2 else v.coerceIn(radius, end - radius)
    return Point(inside(dot.x, size.width), inside(dot.y, size.height))
}

/** Punkt wird gezogen: Die Winkel bleiben, der Punkt bleibt im Fenster. */
fun dragFrame(frame: Frame, dot: Point, size: Size) =
    Frame(keepInside(dot, frame.radius, size), frame.radius, frame.bounds)

/** Dieselbe Lage, aber höchstens eine halbe Umdrehung von [from] entfernt, damit sich nichts im Kreis dreht. */
fun nearest(from: Frame, to: Frame): Frame {
    val offset = to.bounds.indices.sumOf { to.bounds[it] - from.bounds[it] } / to.bounds.size
    // Nicht round(): das rundet eine halbe Umdrehung anders als das Web.
    val turns = floor(offset / TAU + 0.5) * TAU
    return if (turns == 0.0) to else Frame(to.dot, to.radius, DoubleArray(to.bounds.size) { to.bounds[it] - turns })
}

/**
 * Zwischenbild bei Fortschritt [t]. Schwingt die Kurve über ([t] unter 0 oder über 1), wird kein Feld
 * schmaler als null, die übrigen teilen sich den Rest, und der Punkt bleibt im Fenster.
 */
fun interpolate(from: Frame, to: Frame, t: Double, size: Size): Frame {
    if (t == 0.0) return from
    if (t == 1.0) return to
    fun width(f: Frame, i: Int) = f.bounds[i + 1] - f.bounds[i]
    val n = from.bounds.size - 1
    val widths = DoubleArray(n) { max(0.0, lerp(width(from, it), width(to, it), t)) }
    val stretch = TAU / widths.sum()
    val bounds = DoubleArray(n + 1)
    bounds[0] = lerp(from.bounds[0], to.bounds[0], t)
    for (i in 0 until n) bounds[i + 1] = bounds[i] + widths[i] * stretch
    val radius = max(0.0, lerp(from.radius, to.radius, t))
    val dot = Point(lerp(from.dot.x, to.dot.x, t), lerp(from.dot.y, to.dot.y, t))
    return Frame(keepInside(dot, radius, size), radius, bounds)
}

/** Wert einer Kurve `[x1, y1, x2, y2]` wie bei `cubic-bezier` in CSS; [time] von 0 bis 1. */
fun ease(curve: List<Double>, time: Double): Double {
    if (time <= 0) return 0.0
    if (time >= 1) return 1.0
    val (x1, y1, x2, y2) = curve
    fun bezier(a: Double, b: Double, s: Double) =
        3 * a * s * (1 - s) * (1 - s) + 3 * b * s * s * (1 - s) + s * s * s
    // x wächst über s nie rückwärts, Halbieren trifft also immer.
    var low = 0.0
    var high = 1.0
    repeat(40) {
        val middle = (low + high) / 2
        if (bezier(x1, x2, middle) < time) low = middle else high = middle
    }
    return bezier(y1, y2, (low + high) / 2)
}

/** Anteil der Dauer, ab dem die Felder zu 93 % am Ziel sind und es bleiben. Erst dann erscheint Text. */
fun settledAt(curve: List<Double>): Double {
    val steps = 200
    for (i in steps downTo 1) if (abs(1 - ease(curve, (i - 1.0) / steps)) > 0.07) return i / steps.toDouble()
    return 0.0
}
