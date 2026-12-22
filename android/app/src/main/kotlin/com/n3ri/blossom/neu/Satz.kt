// Satz: ein Feldname und darunter Absätze, so groß wie möglich in ein schräges Feld gesetzt. Gegenstück
// zu fluss.ts, anfang.ts und faecher.ts in web/src/neu/felder: gleiche Regeln, gleiche Ergebnisse.
// SatzTest prüft das gegen eine Vorlage aus dem Web (tools/satz-vorlage.ts). Alle Längen in dp.
package com.n3ri.blossom.neu

import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** Leerraum neben der Tinte des ersten und letzten Buchstabens bei Größe 100. */
data class Bearings(val left: Double, val right: Double)

/** Schriftbreiten bei Größe 100; die Breite wächst linear mit der Größe. */
interface Measure {
    fun name(text: String): Double
    fun bearings(text: String): Bearings
    fun body(text: String, bold: Boolean): Double
    fun code(text: String): Double = body(text, false)
}

/** Tinte der Großbuchstaben in der Zeile eines Namens (Zeilenhöhe 1), Unterlängen reichen tiefer. */
const val INK_TOP = 0.18
const val INK_BOTTOM = 0.91
const val DESCENDER = 0.22

/** Innenabstand der weißen Zeilen in em, links und rechts. */
const val LABEL_PAD = 0.32

/** Kasten eines Namens: linke obere Ecke der Zeile und Schriftgröße. */
data class NameBox(val x: Double, val y: Double, val size: Double)

/** Stück eines Worts; [hit]: Fundstelle der Suche. */
data class Part(val text: String, val hit: Boolean)

/** [after]: Satzzeichen dahinter. [parts]: [text] mit Fundstellen. [code]: Befehl, ein Tipp kopiert ihn. */
data class Word(val text: String, val after: String = "", val parts: List<Part>? = null, val code: Boolean = false)

/** Ziel, das ein Tipp auf einen Absatz wählt, etwa ein Thema beim Speichern. */
data class Aim(val target: Target, val label: String)

class Paragraph(
    val words: List<Word>,
    val size: Double,
    val lineHeight: Double,
    val bold: Boolean = false,
    /** Abstand davor. */
    val before: Double = 0.0,
    /** Eintrag, den ein Tipp öffnet. */
    val opens: EntryTitle? = null,
    /** Ziel, das ein Tipp wählt, statt einen Eintrag zu öffnen. */
    val aim: Aim? = null,
    /** Höchstens so viele Zeilen, der Rest fällt weg. */
    val cut: Int? = null,
    /** Mehr Zeilen dürfen es nicht werden, sonst passt der Absatz nicht. */
    val most: Int? = null,
    /** Steht auf Weiß: Neues. */
    val fresh: Boolean = false,
    /** Überschrift: Die Zeilen werden gleichmäßig lang umbrochen. */
    val title: Boolean = false,
    /** Nummerierter Schritt: Einzug, in dem die Nummer steht. */
    val indent: Double = 0.0,
    val number: Int? = null,
)

/**
 * Eine gesetzte Zeile. Bei [right] ist [x] ihre rechte Kante, sonst beginnt dort der Einzug oder der Text.
 * [cut]: letzte Zeile eines gekürzten Absatzes. [first]: Hier steht die Nummer eines Schritts.
 */
class Row(val x: Double, val y: Double, val right: Boolean, var words: List<Word>, val p: Paragraph, val room: Double, val first: Boolean, var cut: Boolean = false)

sealed interface Obstacle
data class Circle(val x: Double, val y: Double, val radius: Double) : Obstacle
data class Rect(val x: Double, val y: Double, val width: Double, val height: Double) : Obstacle

data class FlowMargins(val left: Double, val right: Double, val top: Double, val bottom: Double, val inner: Double)

fun flowMargins(compact: Boolean, scale: Double) =
    if (compact) FlowMargins(18 * scale, 18 * scale, 40 * scale, 26 * scale, 15 * scale)
    else FlowMargins(40 * scale, 40 * scale, 36 * scale, 40 * scale, 30 * scale)

/** Umgebung, in der gesetzt wird. [textScale] ist [scale] mal eingestellte Textgröße, [rough] sucht gröber. */
class Setting(
    val size: Size,
    val measure: Measure,
    val textScale: Double,
    val obstacles: List<Obstacle> = emptyList(),
    val rough: Boolean = false,
    val margins: FlowMargins = flowMargins(isCompact(size), scaleOf(size)),
    /** Systemränder, an denen Überschrift und Fächer Abstand halten. */
    val safe: Safe = Safe(),
    /** Untere Grenze für Text, etwa die Oberkante der Leiste. */
    val floor: Double = size.height,
) {
    val compact = isCompact(size)
    val scale = scaleOf(size)
}

class Block(val name: NameBox, val rows: List<Row>, val value: Double, val top: Double, val bottom: Double)

fun hasDescender(name: String) = name.any { it in "gjpqyçß,;" }

private fun Polygon.edges() = indices.map { this[it] to this[(it + 1) % size] }

// ---------- Freie Strecken ----------

/** Halbebene `nx·x + ny·y + d ≥ 0`, schon um den Rand nach innen gerückt. */
class Edge(val nx: Double, val ny: Double, val d: Double)

private fun edgesOf(polygon: Polygon, margin: (Point, Point) -> Double): List<Edge> {
    val cx = polygon.sumOf { it.x } / polygon.size
    val cy = polygon.sumOf { it.y } / polygon.size
    return polygon.edges().mapNotNull { (a, b) ->
        val length = hypot(a.x - b.x, a.y - b.y)
        if (length < 0.5) return@mapNotNull null
        val nx = (a.y - b.y) / length
        val ny = (b.x - a.x) / length
        val d = -(nx * a.x + ny * a.y)
        if (nx * cx + ny * cy + d < 0) Edge(-nx, -ny, -d - margin(a, b)) else Edge(nx, ny, d - margin(a, b))
    }
}

private class Span(val left: Double, val right: Double)

/** Freie Strecke eines Zeilenbands; ein Hindernis lässt die breitere Seite übrig. */
private fun freeSpan(edges: List<Edge>, y0: Double, y1: Double, obstacles: List<Obstacle>): Span? {
    var left = -1e9
    var right = 1e9
    for (edge in edges) {
        // Die engere der beiden Bandkanten zählt.
        val c = min(edge.ny * y0, edge.ny * y1) + edge.d
        if (abs(edge.nx) < 1e-6) {
            if (c < -0.01) return null
            continue
        }
        val x = -c / edge.nx
        if (edge.nx > 0) left = max(left, x) else right = min(right, x)
    }
    for (o in obstacles) {
        val a: Double
        val b: Double
        when (o) {
            is Circle -> {
                val dy = max(0.0, max(y0 - o.y, o.y - y1))
                if (dy >= o.radius) continue
                val half = sqrt(o.radius * o.radius - dy * dy)
                a = o.x - half
                b = o.x + half
            }
            is Rect -> {
                if (y1 < o.y || y0 > o.y + o.height) continue
                a = o.x
                b = o.x + o.width
            }
        }
        if (b < left || a > right) continue
        if (a - left > right - b) right = a else left = b
    }
    return if (right > left) Span(left, right) else null
}

// ---------- Zeilen ----------

fun wordWidth(word: Word, p: Paragraph, measure: Measure) =
    if (word.code) (measure.code(word.text) / 100 * CODE_SIZE + CODE_SIZE + measure.body(word.after, p.bold) / 100) * p.size
    else measure.body(word.text + word.after, p.bold) / 100 * p.size

/** Schriftgröße von Befehlen in em; der Innenabstand links und rechts ist je die Hälfte davon. */
const val CODE_SIZE = 0.9

fun spaceWidth(p: Paragraph, measure: Measure) = (measure.body("n n", p.bold) - measure.body("nn", p.bold)) / 100 * p.size

class Flowed(val rows: List<Row>, val bottom: Double, val widows: Int)

/** Setzt Absätze ab [top] an die Kante [x0]; `null`, wenn etwas nicht passt oder eine Zeile schmaler als [narrowest] würde. */
internal fun flow(edges: List<Edge>, o: Setting, x0: Double, top: Double, paragraphs: List<Paragraph>, right: Boolean, widest: Double = 1e9, narrowest: Double = 0.0): Flowed? {
    val rows = mutableListOf<Row>()
    var widows = 0
    var y = top
    for (p in paragraphs) {
        y += p.before
        var at = 0
        var count = 0
        var longest = 0.0
        val gap = spaceWidth(p, o.measure)
        val pad = if (p.fresh) 2 * LABEL_PAD * p.size else 0.0
        while (at < p.words.size) {
            val span = freeSpan(edges, y, y + p.lineHeight * 0.86, o.obstacles)
            if (span == null || (if (right) span.right < x0 - 0.6 else span.left > x0 + 0.6)) {
                if (p.cut != null && at > 1) break
                return null
            }
            val room = min(if (right) x0 - span.left else span.right - x0, widest) - p.indent - pad
            if (room < narrowest) return null
            var used = 0.0
            val first = at
            while (at < p.words.size) {
                val width = wordWidth(p.words[at], p, o.measure)
                if (used + width > room) break
                at++
                used += width + gap
            }
            if (at == first) {
                if (p.cut != null && at > 1) break
                return null
            }
            count++
            rows += Row(if (count > 1 && !right) x0 + p.indent else x0, y, right, p.words.subList(first, at), p, room, count == 1)
            y += p.lineHeight
            longest = max(longest, used)
            if (at == p.words.size && used < longest * 0.3) widows++
            if (p.most != null && at < p.words.size && count >= p.most) return null
            if (p.cut != null && count >= p.cut) break
        }
        if (p.cut != null && at < p.words.size) rows.lastOrNull()?.cut = true
    }
    return Flowed(rows, y, widows)
}

private fun lengthOf(words: List<Word>, p: Paragraph, measure: Measure) =
    words.sumOf { wordWidth(it, p, measure) } + spaceWidth(p, measure) * (words.size - 1)

private val TITLE_WIDTHS = listOf(0.5, 0.56, 0.62, 0.68, 0.74, 0.8, 0.86, 0.93)

/** Verteilt Wörter auf die vorhandenen Zeilen, keine länger als [longest]; `null`, wenn es nicht aufgeht. */
private fun breakAt(rows: List<Row>, words: List<Word>, longest: Double, measure: Measure): List<List<Word>>? {
    var at = 0
    val out = rows.map { row ->
        val line = mutableListOf<Word>()
        while (at < words.size && (line.isEmpty() || lengthOf(line + words[at], row.p, measure) <= min(row.room, longest))) line += words[at++]
        if (line.isEmpty() || lengthOf(line, row.p, measure) > row.room + 0.5) return null
        line
    }
    return out.takeIf { at == words.size }
}

/** Überschriften gleichmäßig umbrechen, im Text kein einzelnes kurzes Wort am Ende. Zeilen werden nur schmaler. */
internal fun balance(rows: List<Row>, measure: Measure) {
    for ((p, list) in rows.groupBy { it.p }) {
        if (p.cut != null || list.size < 2) continue
        if (p.title) {
            val words = list.flatMap { it.words }
            val longest = list.maxOf { lengthOf(it.words, p, measure) }
            val found = TITLE_WIDTHS.firstNotNullOfOrNull { breakAt(list, words, longest * it, measure) } ?: continue
            list.zip(found).forEach { (row, line) -> row.words = line }
            continue
        }
        val last = list[list.size - 1]
        val above = list[list.size - 2]
        val only = last.words.singleOrNull()?.takeIf { !it.code } ?: continue
        val moved = above.words.last()
        if (only.text.length < 14 && above.words.size > 2 && !moved.code && lengthOf(listOf(moved, only), p, measure) <= last.room) {
            above.words = above.words.dropLast(1)
            last.words = listOf(moved, only)
        }
    }
}

// ---------- Name samt Text ----------

private val STEPS_ROUGH = doubleArrayOf(0.0, 0.5, 1.0)
private val STEPS_FINE = doubleArrayOf(0.0, 0.17, 0.33, 0.5, 0.67, 0.83, 1.0)
private val ONLY_START = doubleArrayOf(0.0)
private val ONLY_END = doubleArrayOf(1.0)

/** Setzt den Text unter den Namen: ab `x`, `y`, höchstens bis `bottom`. `deep` gilt unterhalb der Leiste. */
internal fun interface Arrange {
    fun set(edges: List<Edge>, x: Double, y: Double, bottom: Double, right: Boolean, deep: List<Edge>?): Flowed?
}

/**
 * Sucht für eine Größe des Namens den besten Platz in einem Feld. Bewertet wird die Fläche des Namens,
 * dazu ein Aufschlag für Lagen an den Außenkanten. [space]: Abstand zwischen Name und Text. [deep]: größere
 * Fläche, in der Text unter der Leiste weiterlaufen darf.
 */
internal class Placer(polygon: Polygon, name: String, private val o: Setting, private val space: Double, deep: Polygon? = null) {
    private val m = o.margins
    private var left = false
    private var rightEdge = false
    private var topEdge = false
    private var bottomEdge = false
    private val below = deep?.let { edgesOf(it) { a, b -> inset(a, b, count = false) } }
    private val edges = edgesOf(polygon) { a, b -> inset(a, b, count = true) }
    private val right = o.compact && rightEdge && !left
    private val top = max(polygon.minOf { it.y }, 0.0) + if (topEdge) m.top else 0.0
    private val bottom = min(polygon.maxOf { it.y }, o.floor) - if (bottomEdge || o.floor < o.size.height) m.bottom else 0.0
    private val descends = hasDescender(name)
    private val side = o.measure.bearings(name)

    // Die Tinte steht an der Kante, nicht der Kasten des Worts.
    private val nameWidth = (o.measure.name(name) - side.left - side.right) / 100

    private fun inset(a: Point, b: Point, count: Boolean): Double {
        fun on(p: Double, q: Double, value: Double) = abs(p - value) < 0.5 && abs(q - value) < 0.5
        val long = count && hypot(a.x - b.x, a.y - b.y) > 90 * o.scale
        return when {
            on(a.x, b.x, 0.0) -> m.left.also { left = left || long }
            on(a.x, b.x, o.size.width) -> m.right.also { rightEdge = rightEdge || long }
            on(a.y, b.y, 0.0) -> m.top.also { topEdge = topEdge || long }
            on(a.y, b.y, o.size.height) -> (m.bottom + o.size.height - o.floor).also { bottomEdge = bottomEdge || long }
            else -> m.inner
        }
    }

    fun place(fs: Double, steps: Int, arrange: Arrange?): Block? {
        val w = nameWidth * fs
        val h = (INK_BOTTOM - INK_TOP) * fs
        val tail = if (descends) DESCENDER * fs else 0.0
        val gap = max(space, tail + space * 0.45)
        var best: Block? = null
        fun test(y: Double) {
            val span = freeSpan(edges, y, y + h + tail, o.obstacles) ?: return
            val free = span.right - span.left - w
            if (free < 0) return
            val tries = if (right) ONLY_END else if (free < 2) ONLY_START else if (steps < 6) STEPS_ROUGH else STEPS_FINE
            for (u in tries) {
                val x = span.left + free * u
                val text =
                    if (arrange == null) Flowed(emptyList(), y + h + tail, 0)
                    else arrange.set(edges, if (right) span.right else x, y + h + gap, bottom + 6, right, below) ?: continue
                if (text.bottom > bottom + 6) continue
                // Name und Text sollen beieinander stehen.
                val leap = text.rows.firstOrNull()?.let { max(0.0, it.y - y - h - gap - 4) } ?: 0.0
                var bonus = 1.0
                if (left && abs(x - m.left) < 1) bonus += 0.14
                if (topEdge && abs(y - m.top) < 1) bonus += 0.14
                if (bottomEdge && !topEdge && abs(text.bottom - bottom) < 3) bonus += 0.1
                if (rightEdge && !left && abs(x + w - o.size.width + m.right) < 1) bonus += 0.06
                val value = w * h * (1 - 0.03 * text.rows.size - 0.08 * text.widows) *
                    (1 - min(0.6, leap / o.size.height * 1.6)) * bonus
                if (value > (best?.value ?: Double.NEGATIVE_INFINITY)) {
                    best = Block(NameBox(x - side.left / 100 * fs, y - INK_TOP * fs, fs), text.rows, value, y, text.bottom)
                }
            }
        }
        for (i in 0..steps) test(top + (bottom - h - top) * i / steps)
        if (bottomEdge) {
            test(bottom - h * 1.5)
            // Text bis an die untere Kante schieben.
            for (i in 0 until 3) best?.let { test(bottom - (it.bottom - it.top)) }
        }
        return best
    }
}

/** Größter Name mit allen Absätzen in einem Feld; `null`, wenn der Text nicht hineinpasst. */
fun fitBlock(polygon: Polygon, name: String, paragraphs: List<Paragraph>, o: Setting, smallest: Double, largest: Double, gap: Double): Block? {
    if (polygon.size < 3) return null
    val placer = Placer(polygon, name, o, gap)
    val arrange = if (paragraphs.isEmpty()) null else Arrange { edges, x, y, _, right, _ -> flow(edges, o, x, y, paragraphs, right) }
    val steps = if (o.rough) 5 else 12
    if (placer.place(smallest, steps, arrange) == null) return null
    var low = smallest
    var high = largest
    if (placer.place(high, steps, arrange) != null) low = high
    else repeat(if (o.rough) 5 else 8) {
        val middle = (low + high) / 2
        if (placer.place(middle, steps, arrange) != null) low = middle else high = middle
    }
    var best: Block? = null
    for (q in if (o.rough) doubleArrayOf(1.0) else doubleArrayOf(1.0, 0.97, 0.94, 0.9)) {
        val found = placer.place(max(smallest, low * q), steps * 2, arrange)
        if (found != null && found.value > (best?.value ?: Double.NEGATIVE_INFINITY)) best = found
    }
    val chosen = best ?: placer.place(low, steps, arrange)
    chosen?.let { balance(it.rows, o.measure) }
    return chosen
}

// ---------- Startseite ----------

/** Text eines Felds auf der Startseite. [freshText] ist „2 neu“, leer ohne Neues. */
data class FieldText(val name: String, val freshText: String, val newest: List<EntryTitle>, val topics: List<String>)

/**
 * [weight]: So viel ist der Text gegenüber der Größe des Namens wert. [fresh]: Größe der neuen Titel, 0 =
 * Neues weglassen. [count]: nur „2 neu“ statt der Titel.
 */
private class Variant(val weight: Double, val fresh: Double, val titleLines: Int, val topicLines: Int, val count: Boolean = false)

private const val ALL = Int.MAX_VALUE
private val WIDE = listOf(
    Variant(1.0, 23.0, 1, ALL),
    Variant(0.6, 23.0, 1, 2),
    Variant(0.56, 21.0, 2, 2),
    Variant(0.5, 23.0, 1, 1, count = true),
    Variant(0.34, 20.0, 1, 0, count = true),
    Variant(0.25, 0.0, 0, 0),
)
private val COMPACT = listOf(
    Variant(1.0, 16.0, 1, 2),
    Variant(0.7, 14.5, 1, 2),
    Variant(0.88, 16.0, 2, 2),
    Variant(0.62, 16.0, 1, 1, count = true),
    Variant(0.42, 14.5, 1, 0, count = true),
    Variant(0.3, 0.0, 0, 0),
)

private fun paragraphs(field: FieldText, v: Variant, o: Setting): List<Paragraph> {
    val out = mutableListOf<Paragraph>()
    val size = v.fresh * o.textScale
    fun label(words: List<Word>, opens: EntryTitle?, before: Double = 0.0) =
        Paragraph(words, size, floor(size * 1.6 + 0.5), bold = true, before = before, opens = opens, most = v.titleLines, fresh = true)
    if (v.fresh > 0 && field.freshText.isNotEmpty()) {
        if (v.count || field.newest.isEmpty()) {
            out += label(listOf(Word(field.freshText)), field.newest.firstOrNull())
        } else {
            field.newest.take(if (o.compact) 1 else 2).forEachIndexed { i, entry ->
                val words = entry.title.split(Regex("\\s+")).filter { it.isNotEmpty() }.map { Word(it) }
                out += label(words, entry, if (i > 0) 5 * o.scale else 0.0)
            }
        }
    }
    if (v.topicLines > 0 && field.topics.isNotEmpty()) {
        out += Paragraph(
            words = field.topics.mapIndexed { i, name -> Word(name, if (i < field.topics.lastIndex) "," else "") },
            size = (if (o.compact) 15.0 else 20.0) * o.textScale,
            lineHeight = (if (o.compact) 20.5 else 28.0) * o.textScale,
            before = if (out.isEmpty()) 0.0 else (if (o.compact) 6 else 9) * o.scale,
            cut = v.topicLines.takeIf { it != ALL },
        )
    }
    return out
}

/** Name und Text eines Felds ohne Suche. Wird es eng, fällt zuerst Text weg, nie der Name. */
fun fitStart(
    polygon: Polygon,
    field: FieldText,
    o: Setting,
    smallest: Double = 14.0,
    largest: Double = (if (o.compact) 150 else 400) * o.scale,
    gap: Double = (if (o.compact) 11 else 17) * o.scale,
): Block? {
    val fresh = field.freshText.isNotEmpty()
    var best: Block? = null
    var bestValue = 0.0
    for (v in if (o.compact) COMPACT else WIDE) {
        if (o.rough && v.weight == 1.0) continue
        // Ohne Neues bringt eine Fassung mit weniger Neuem nichts.
        if (v.topicLines == 0 && v.fresh > 0 && !fresh) continue
        // Neues nicht verschweigen.
        val weight = if (v.topicLines == 0 && v.fresh == 0.0 && fresh) v.weight * 0.3 else v.weight
        val block = fitBlock(polygon, field.name, paragraphs(field, v, o), o, smallest, largest, gap)
        if (block != null && (best == null || block.value * weight > bestValue)) {
            best = block
            bestValue = block.value * weight
        }
        if (o.rough && best != null) break
    }
    if (best != null) return best
    fitBlock(polygon, field.name, emptyList(), o, 9.0, 20 * o.scale, 0.0)?.let { return it }
    // Sehr viele Felder auf kleinem Bildschirm: engere Ränder, der Name bleibt.
    val tight = with(o.margins) { FlowMargins(left / 4, right / 4, top / 4, bottom / 4, inner / 4) }
    return fitBlock(polygon, field.name, emptyList(), Setting(o.size, o.measure, o.textScale, o.obstacles, o.rough, tight, floor = o.floor), 7.0, 20 * o.scale, 0.0)
}

// ---------- Offenes Feld ----------

/** Senkrechte Strecke eines konvexen Vielecks bei [x]; `null` daneben. */
private fun heightAt(polygon: Polygon, x: Double): Span? {
    var top = Double.POSITIVE_INFINITY
    var bottom = Double.NEGATIVE_INFINITY
    for ((a, b) in polygon.edges()) {
        if (x < min(a.x, b.x) - 0.01 || x > max(a.x, b.x) + 0.01) continue
        val across = abs(b.x - a.x) >= 0.01
        val t = if (across) (x - a.x) / (b.x - a.x) else 0.0
        val y = a.y + (b.y - a.y) * t
        val end = if (across) y else b.y
        top = min(top, min(y, end))
        bottom = max(bottom, max(y, end))
    }
    return if (top < bottom) Span(top, bottom) else null
}

/** Name im Fächer: steht am Fensterrand, so groß, wie der Keil dort hoch ist. Unter [floor] steht nichts. */
fun fitFanName(polygon: Polygon, name: String, floor: Double, o: Setting): NameBox? {
    val side = o.measure.bearings(name)
    val ink = (o.measure.name(name) - side.left - side.right) / 100
    val cap = INK_BOTTOM - INK_TOP
    val edge = (if (o.compact) 18 else 28) * o.scale
    val right = polygon.sumOf { it.x } / polygon.size > o.size.width / 2
    val outer = if (right) o.size.width - max(edge, o.safe.right) else max(edge, o.safe.left)
    var fs = (if (o.compact) 18.5 else 27.0) * o.textScale
    while (fs > 7) {
        val inner = if (right) outer - ink * fs else outer + ink * fs
        val a = heightAt(polygon, outer)
        val b = heightAt(polygon, inner)
        if (a != null && b != null) {
            val top = max(a.left, b.left)
            val bottom = min(min(a.right, b.right), floor - 6 * o.scale)
            // Unter 11 dp Schrift zählt nur noch, dass der Name überhaupt Platz hat.
            if (bottom - top >= fs * cap * (if (fs > 11 * o.scale) 1.35 else 1.0)) {
                return NameBox(min(outer, inner) - side.left / 100 * fs, (top + bottom) / 2 - (INK_TOP + INK_BOTTOM) / 2 * fs, fs)
            }
        }
        fs *= 0.95
    }
    return null
}

/** Überschrift des offenen Felds: Die Tinte passt in die Breite und beginnt an der Textkante. */
fun pageHeading(name: String, o: Setting): NameBox {
    val side = o.measure.bearings(name)
    val ink = (o.measure.name(name) - side.left - side.right) / 100
    val width = o.size.width - o.safe.left - o.safe.right
    val room = if (o.compact) width - 36 * o.scale else min(width * 0.59, 940 * o.scale)
    val cap = (if (o.compact) 104 else 212) * o.scale
    val fs = max(24.0, min(cap, if (ink > 0) room / ink else cap))
    val x = o.safe.left + (if (o.compact) 18 else 64) * o.textScale
    return NameBox(x - side.left / 100 * fs, o.safe.top + (if (o.compact) 26 else 40) * o.textScale, fs)
}
