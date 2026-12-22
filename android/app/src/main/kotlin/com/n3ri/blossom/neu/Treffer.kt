// Treffer der Suche in den Feldern: Name, Überschriften, Auszüge und Befehle, so groß wie sie passen.
// Gegenstück zu treffer.ts im Web.
package com.n3ri.blossom.neu

import kotlin.math.PI
import kotlin.math.max
import kotlin.math.min

class Hit(val title: List<Word>, val text: List<Word>, val steps: List<List<Word>>, val opens: EntryTitle?, val aim: Aim? = null)

/** Ein Ziel als Zeile in einem Feld: das Thema, in dem gespeichert wird. */
fun aimHit(aim: Aim) = Hit(listOf(Word(aim.label)), emptyList(), emptyList(), null, aim)

// ---------- Wörter ----------

private val SPACE = Regex("\\s+")
private val MARKED = Regex("\\*\\*([^*]+)\\*\\*")
private val LINK = Regex("\\[\\[([^\\]]+)]]")
private val STEP = Regex("^\\d+\\.\\s+")

fun queryWords(query: String) = query.lowercase().split(SPACE).filter { it.length > 1 }

/** Fundstellen in einem Wort; `null`, wenn es keine gibt. */
private fun parts(text: String, found: List<String>): List<Part>? {
    if (found.isEmpty()) return null
    val out = mutableListOf<Part>()
    var at = 0
    for (match in Regex(found.joinToString("|") { Regex.escape(it) }, RegexOption.IGNORE_CASE).findAll(text)) {
        if (match.range.first > at) out += Part(text.substring(at, match.range.first), false)
        out += Part(match.value, true)
        at = match.range.last + 1
    }
    if (out.isEmpty()) return null
    if (at < text.length) out += Part(text.substring(at), false)
    return out
}

/** Text in Wörter zerlegt. `Befehle` bleiben ganz, ein Satzzeichen dahinter bleibt an ihnen. */
fun toWords(source: String, found: List<String>): List<Word> {
    // Vom Server markierte Stellen (`**…**`) gelten zusätzlich, auch wenn sie anders lauten als die Eingabe.
    val all = (found + MARKED.findAll(source).flatMap { queryWords(it.groupValues[1]) }).distinct().sortedByDescending { it.length }
    val pieces = source.replace(LINK, "$1").replace("**", "").split("`")
    return pieces.flatMapIndexed { i, piece ->
        if (i % 2 == 1 && i < pieces.lastIndex) {
            listOf(Word(piece, pieces[i + 1].takeWhile { !it.isWhitespace() }, code = true))
        } else {
            (if (i > 0) piece.dropWhile { !it.isWhitespace() } else piece)
                .split(SPACE).filter { it.isNotEmpty() }.map { Word(it, parts = parts(it, all)) }
        }
    }
}

/** Ziele eines Felds als Zeilen. Ein Feld ohne Themen bietet sich selbst an ([here]). */
fun aimsOf(field: Field, here: String): List<Aim> =
    if (field.topics.isEmpty()) listOf(Aim(Target(field = field.id), here)) else field.topics.map { Aim(Target(topic = it.id), it.name) }

/** Treffer eines Felds; der beste Treffer steht, falls er hier liegt, zuerst und mit ganzem Text und Schritten. */
fun hitsOf(search: FieldSearch, field: String): List<Hit> {
    val found = queryWords(search.query)
    val out = mutableListOf<Hit>()
    val best = search.best
    if (best != null && best.placement?.field == field) {
        val (steps, lines) = best.text.split("\n").filter { it.isNotBlank() }.partition { STEP.containsMatchIn(it) }
        out += Hit(
            toWords(best.title, found),
            toWords(lines.joinToString(" "), found),
            steps.map { toWords(it.replace(STEP, ""), found) },
            EntryTitle(best.kind, best.id, best.title),
        )
    }
    for (hit in search.groups.find { it.field == field }?.hits.orEmpty()) {
        if (hit.id == best?.id) continue
        out += Hit(toWords(hit.title, found), toWords(hit.snippet.replace(Regex("\\n(\\d+\\.\\s+)?"), " "), found), emptyList(), EntryTitle(hit.kind, hit.id, hit.title))
    }
    return out
}

// ---------- Lage ----------

/** Treffer untereinander. Sie rutschen unter die Leiste [bar], wenn sie daneben zu schmal würden. */
private fun stacked(hits: List<List<Paragraph>>, o: Setting, bar: Rect, widest: Double, narrowest: Double, gap: Double) =
    Arrange { edges, x, top, bottom, right, deep ->
        val rows = mutableListOf<Row>()
        var widows = 0
        var y = top
        val below = bar.y + bar.height + 1
        for ((n, hit) in hits.withIndex()) {
            fun set(at: Double): Flowed? {
                if (at < y) return null
                return flow(if (deep != null && at >= below) deep else edges, o, x, at, hit, right, widest, narrowest)?.takeIf { it.bottom <= bottom }
            }
            val at = y + if (n > 0) gap else 0.0
            var set = set(at)
            if (set == null || (n > 0 && at < below && set.bottom > bar.y)) set = set(below) ?: set
            if (set == null) return@Arrange null
            rows += set.rows
            widows += set.widows
            y = set.bottom
        }
        Flowed(rows, y, widows)
    }

/** Treffer nebeneinander in Spalten. */
private fun columns(hits: List<List<Paragraph>>, o: Setting, bar: Rect, width: Double, gap: Double) =
    Arrange { edges, x, y, bottom, _, _ ->
        for (at in doubleArrayOf(y, bar.y + bar.height + 1)) {
            if (at < y) continue
            val set = hits.mapIndexed { n, hit -> flow(edges, o, x + n * (width + gap), at, hit, false, width, width * 0.8) }
            if (set.all { it != null && it.bottom <= bottom }) {
                return@Arrange Flowed(set.flatMap { it!!.rows }, set.maxOf { it!!.bottom }, 0)
            }
        }
        null
    }

/** [text] und [name]: Größe, 1 = voll. [column]: Spaltenbreite, 0 = untereinander. [titles]: ohne Auszüge. */
private class HitVariant(val count: Int, val text: Double, val name: Double, val column: Double, val titles: Boolean, val steps: Boolean, val score: Double)

/** Alle Fassungen, die schönste zuerst: wie viele Treffer, wie groß, mit oder ohne Text und Schritte. */
private fun variants(hits: List<Hit>, lead: Boolean, o: Setting, nameMax: Double, all: Boolean): List<HitVariant> {
    val out = mutableListOf<HitVariant>()
    for (count in (if (all) hits.size else min(hits.size, if (lead) 3 else 2)) downTo 1)
        for (text in doubleArrayOf(1.0, 0.9, 0.8, 0.72, 0.64))
            for (name in doubleArrayOf(1.0, 0.8, 0.64, 0.5)) {
                if (nameMax * name < (if (o.compact) 24 else 40) * o.scale) continue
                for (column in if (o.compact || count < 2) listOf(0.0) else listOf(0.0, 420 * o.scale, 350 * o.scale))
                    for (titles in if (all) listOf(true) else listOf(false, true))
                        for (steps in if (lead && hits[0].steps.isNotEmpty() && column == 0.0 && !titles) listOf(true, false) else listOf(false)) {
                            val score = count * 0.55 + text * 1.7 + name * 0.7 - (if (titles) 1.6 else 0.0) +
                                (if (steps) (if (o.compact) 0.5 else 1.0) else 0.0) +
                                (if (column > 0) (if (count == 3) 0.55 else -0.2) else 0.0)
                            out += HitVariant(count, text, name, column, titles, steps, score)
                        }
            }
    return out.sortedByDescending { it.score }
}

/**
 * Name und Treffer eines Felds. [polygons]: konvexe Ausschnitte. [deep]: die Fläche unter der Leiste, wenn
 * das Feld sie ganz einnimmt. Nach [budgetMs] steht nur noch der Name da, damit das Tippen nicht stockt.
 */
fun fitHits(polygons: List<Polygon>, deep: Polygon?, name: String, hits: List<Hit>, lead: Boolean, o: Setting, bar: Rect, budgetMs: Long = 140, all: Boolean = false): Block? {
    if (polygons.isEmpty()) return null
    val compact = o.compact
    val t = o.textScale
    if (hits.isNotEmpty()) {
        val titleSize = (if (compact) (if (lead) 27.0 else 20.0) else if (lead) 50.0 else 34.0) * t
        val textSize = (if (compact) (if (lead) 18.0 else 16.5) else if (lead) 27.0 else 22.0) * t
        val nameMax = (if (compact) (if (lead) 54 else 32) else if (lead) 128 else 74) * o.scale
        val gap = (if (compact) 11 else if (lead) 26 else 20) * o.scale
        val placers = polygons.filter { it.size > 2 }.map { Placer(it, name, o, gap, deep) }
        val until = System.nanoTime() + budgetMs * 1_000_000
        for (v in variants(hits, lead, o, nameMax, all)) {
            if (System.nanoTime() > until) break
            val f1 = max((if (compact) 15.5 else 20.0) * t, v.text * titleSize)
            val f2 = max((if (compact) 14.5 else 18.0) * t, v.text * textSize)
            val f3 = max((if (compact) 14.5 else 18.0) * t, f2 * 0.84)
            val blocks = hits.take(v.count).mapIndexed { n, hit ->
                buildList {
                    add(Paragraph(hit.title, f1, f1 * 1.16, bold = true, title = true, opens = hit.opens, aim = hit.aim))
                    if (!v.titles && hit.text.isNotEmpty()) add(Paragraph(hit.text, f2, f2 * 1.4, before = f1 * 0.14, opens = hit.opens, aim = hit.aim))
                    if (v.steps && n == 0) hit.steps.forEachIndexed { i, words ->
                        add(Paragraph(words, f3, f3 * 1.42, before = f3 * (if (i > 0) 0.38 else 0.5), opens = hit.opens, aim = hit.aim, indent = f3 * 1.55, number = i + 1))
                    }
                }
            }
            val arrange =
                if (v.column > 0) columns(blocks, o, bar, v.column, 44 * o.scale)
                else stacked(blocks, o, bar, (if (compact) 330 else if (lead) 620 else 540) * o.scale, (if (compact) 105 else if (lead) 300 else 230) * o.scale, f1 * 0.55)
            var best: Block? = null
            for (placer in placers) {
                val found = placer.place(nameMax * v.name, if (lead) 9 else 14, arrange)
                if (found != null && found.value > (best?.value ?: Double.NEGATIVE_INFINITY)) best = found
            }
            if (best != null) {
                balance(best.rows, o.measure)
                return best
            }
        }
    }
    return fitBlock(polygons.maxBy(::area), name, emptyList(), o, (if (compact) 11 else 17) * o.scale, (if (compact) 24 else 46) * o.scale, 0.0)
}

/** Rahmen der Leiste mit Abstand; am Handy reicht er bis unter den Rand, dort steht kein Text. */
fun barRect(bar: Bar, size: Size): Rect {
    val compact = isCompact(size)
    val air = (if (compact) 12 else 34) * scaleOf(size)
    return Rect(bar.x - bar.width / 2 - air, bar.y - bar.height / 2 - air, bar.width + 2 * air, bar.height + 2 * air + if (compact) size.height else 0.0)
}

/** Feld [index] in der Suche. [size] ist das ganze Fenster, auch unter der Bildschirmtastatur. */
fun fitSearchField(
    layout: SearchLayout,
    index: Int,
    name: String,
    hits: List<Hit>,
    lead: Boolean,
    size: Size,
    measure: Measure,
    textScale: Double,
    margins: FlowMargins,
    budgetMs: Long = 140,
    /** Alle [hits] zeigen, jeder als eine Zeile: die Ziele beim Speichern. */
    all: Boolean = false,
): Block? {
    val frame = layout.frame
    val bar = barRect(layout.bar, size)
    val from = frame.bounds[index].mod(TAU)
    val spans = from < 1e-3 || from + frame.bounds[index + 1] - frame.bounds[index] >= TAU + PI
    val deep = if (isCompact(size) || !spans) null else listOf(
        Point(0.0, frame.dot.y), Point(size.width, frame.dot.y), Point(size.width, size.height), Point(0.0, size.height),
    )
    val setting = Setting(size, measure, textScale, listOf(bar), margins = margins, floor = layout.floor)
    return fitHits(cutouts(frame.dot, size, frame.bounds[index], frame.bounds[index + 1]), deep, name, hits, lead, setting, bar, budgetMs, all)
}
