// Geometrie der Suche: Der Punkt wird zur Leiste, jedes Feld nimmt Fläche nach seinen Treffern.
// Gegenstück zu suche.ts im Web. Alle Längen in dp.
package com.n3ri.blossom.neu

import kotlin.math.PI
import kotlin.math.max
import kotlin.math.min

/** Mittelpunkt, Größe und Eckenradius des Punkts, der beim Suchen zur Leiste wird. */
data class Bar(val x: Double, val y: Double, val width: Double, val height: Double, val radius: Double)

/** Größe der Leiste und Zeilen im Textfeld. */
data class BarSize(val width: Double, val height: Double, val lines: Int)

/** Höhe einer Zeile mit Treffern in der Leiste. */
const val GROUP_ROW = 48.0

fun circle(frame: Frame) = Bar(frame.dot.x, frame.dot.y, frame.radius * 2, frame.radius * 2, frame.radius)

private fun countLines(value: String, width: Double, size: Double, measure: Measure): Int {
    fun wide(text: String) = measure.body(text, true) * size / 100
    return value.split("\n").sumOf { line ->
        var used = 0.0
        var count = 1
        for (word in line.split(Regex("(?<=[\\s-])"))) {
            if (used > 0 && used + wide(word.trimEnd()) > width) {
                count++
                used = 0.0
            }
            used += wide(word)
        }
        count
    }
}

/**
 * Die Leiste wächst mit dem Text. [line]: Zeile über dem Text, etwa ein Fehler. [groups]: Zeilen mit
 * Treffern ohne Feld. [text] vergrößert die Schrift, ohne dass die Leiste breiter als das Fenster wird.
 */
fun barSize(value: String, line: Boolean, groups: Int, size: Size, measure: Measure, text: Double = 1.0): BarSize {
    val scale = scaleOf(size)
    val s = scale * text
    if (isCompact(size)) {
        val lines = if (value.isEmpty()) 1 else min(6, countLines(value, size.width - 60 * scale, 20 * s, measure))
        return BarSize(size.width - 16 * scale, (60 + (lines - 1) * 27 + if (line) 34 else 0) * s + groups * GROUP_ROW * s, lines)
    }
    val beside = 70 * s
    val first = measure.body(value.substringBefore('\n'), true) * 36 * s / 100
    val width = min(min(max(first + beside, 760 * s), 1060 * s), size.width - 80)
    val lines = if (value.isEmpty()) 1 else min(8, countLines(value, width - beside, 36 * s, measure))
    return BarSize(width, (92 + (lines - 1) * 46 + if (line) 36 else 0) * s + groups * GROUP_ROW * s, lines)
}

/** Darunter ([floor]) steht kein Text: am Handy die Oberkante der Leiste, sonst der untere Rand. */
class SearchLayout(val frame: Frame, val bar: Bar, val floor: Double)

/** Anteile der Felder: nach Treffern, Felder ohne Treffer bleiben als schmaler Streifen antippbar. */
fun searchWeights(shares: List<Double>): List<Double> = shares.map { if (it > 0) 0.14 + 0.72 * it else 0.045 }

/**
 * Breite Fenster: Punkt in der Mitte, Leiste darum. Handy: Leiste unten, die Felder laufen von ihrem
 * linken Ende aus nach oben, [lead] zuerst. [size] endet über der Bildschirmtastatur,
 * [scale] gilt für das ganze Fenster.
 */
fun searchLayout(weights: List<Double>, lead: Int, box: BarSize, size: Size, scale: Double = scaleOf(size)): SearchLayout {
    val compact = isCompact(size)
    val radius = min(box.height / 2, (if (compact) 30 else 46) * scale)
    if (!compact) {
        val dot = Point(size.width * 0.5, size.height * 0.53)
        return SearchLayout(Frame(dot, 46 * scale, splitByArea(dot, size, -1.62, weights)), Bar(dot.x, dot.y, box.width, box.height, radius), size.height)
    }
    val top = size.height - 10 * scale - box.height
    val bar = Bar(size.width / 2, top + box.height / 2, box.width, box.height, radius)
    val dot = Point(38 * scale, bar.y)
    val first = if (lead >= 0) lead else weights.indexOf(weights.max())
    val ordered = weights.indices.map { weights[(first + it) % weights.size] }
    return SearchLayout(Frame(dot, 30 * scale, rotate(splitByArea(dot, Size(size.width, bar.y), PI, ordered), first)), bar, top)
}
