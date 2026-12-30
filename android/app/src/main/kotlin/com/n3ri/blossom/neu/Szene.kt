// Eine Szene: Lage der Felder, aller Namen und Zeilen für einen Zustand der Bühne. Gegenstück zu szene.ts
// im Web, reine Rechnung in dp und deshalb auch neben dem UI-Thread erlaubt.
package com.n3ri.blossom.neu

import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.pow

/** Systemränder in dp: Statusleiste, Kameraausschnitt, Navigationsleiste. */
data class Safe(val left: Double = 0.0, val top: Double = 0.0, val right: Double = 0.0, val bottom: Double = 0.0)

/** Name auf der Bühne; [alpha] 0 heißt unsichtbar. */
data class StageName(val x: Double, val y: Double, val size: Double, val alpha: Double)

enum class Look { PLAIN, HIT, CODE }

/** Stück einer Zeile, [x] ab ihrem Anfang. */
class Piece(val text: String, val x: Double, val width: Double, val look: Look)

/** Fertige Zeile: [x] ist die linke Kante des Texts, [width] seine Breite. [number] steht im Einzug davor. */
class Line(val pieces: List<Piece>, val x: Double, val top: Double, val width: Double, val p: Paragraph, val number: Int?)

/** [box]: der Punkt als Kasten, beim Suchen die Leiste. */
class Scene(val frame: Frame, val names: List<StageName>, val lines: List<List<Line>>, val box: Bar = circle(frame))

/** Was die Suche gerade braucht. [visible]: Höhe über der Bildschirmtastatur. */
data class Typing(
    val bar: BarSize,
    val results: FieldSearch?,
    val visible: Double,
    /** Das Getippte wird ein Eintrag: Die Felder richten sich nach dem Vorschlag, nicht nach Treffern. */
    val drafting: Boolean = false,
    val suggest: SuggestResponse? = null,
    /** Ziele je Feld, wenn das Getippte gespeichert wird; ein Tipp darauf speichert dort. */
    val aims: List<List<Aim>>? = null,
)

data class SceneInput(
    val fields: List<FieldText>,
    val weights: List<Weighted>,
    val size: Size,
    val safe: Safe,
    val evening: Boolean,
    val right: Boolean,
    /** Textgröße im Verhältnis zu 18: Einstellung mal Schriftgröße des Systems. */
    val textSize: Double,
    /** Hinweis am Punkt, leer = keiner. */
    val hint: String,
    val measure: Measure,
    /** Kennungen der Felder, danach ordnet die Suche ihre Treffer zu. */
    val ids: List<String> = emptyList(),
) {
    val scale = scaleOf(size)
    val parts: List<Double> by lazy { shares(weights, evening, isCompact(size)) }
    val home: Frame by lazy { startFrame(parts, size, right) }
    val margins: FlowMargins by lazy {
        val base = flowMargins(isCompact(size), scale)
        FlowMargins(max(base.left, safe.left + AIR), max(base.right, safe.right + AIR), max(base.top, safe.top + AIR), max(base.bottom, safe.bottom + AIR), base.inner)
    }
}

private val HIDDEN = StageName(0.0, 0.0, 10.0, 0.0)
private const val AIR = 8.0

/** Kleinste Fläche zum Antippen unter Android. */
const val TOUCH = 48.0

fun biggest(parts: List<Polygon>): Polygon? = parts.maxByOrNull(::area)

/** Platz des Hinweises am Punkt: darunter, sonst darüber, immer im Fenster. */
fun hintBox(frame: Frame, input: SceneInput): Rect? {
    if (input.hint.isEmpty()) return null
    val width = input.measure.body(input.hint, true) / 100 * HINT_TEXT * input.textSize + 36
    val under = frame.dot.y + frame.radius + 10
    val fits = under + TOUCH < input.size.height - input.safe.bottom
    val y = if (fits) under else frame.dot.y - frame.radius - 10 - TOUCH
    val left = input.safe.left + AIR
    val x = (frame.dot.x - width / 2).coerceAtMost(input.size.width - input.safe.right - width - AIR).coerceAtLeast(left)
    return Rect(x, max(input.safe.top + AIR, y), width, TOUCH)
}

const val HINT_TEXT = 18.0

private fun settingFor(input: SceneInput, frame: Frame, hint: Boolean, rough: Boolean): Setting {
    val compact = isCompact(input.size)
    val scale = input.scale
    val air = 6 * scale
    val box = if (hint) hintBox(frame, input) else null
    return Setting(
        size = input.size,
        measure = input.measure,
        textScale = scale * input.textSize,
        obstacles = listOfNotNull(
            Circle(frame.dot.x, frame.dot.y, frame.radius + (if (compact) 8 else 18) * scale),
            box?.let { Rect(it.x - air, it.y - air, it.width + 2 * air, it.height + 2 * air) },
        ),
        rough = rough,
        margins = input.margins,
    )
}

private fun NameBox?.shown() = this?.let { StageName(it.x, it.y, it.size, 1.0) } ?: HIDDEN

private fun lineOf(row: Row, measure: Measure): Line {
    val p = row.p
    fun wide(text: String) = measure.body(text, p.bold) / 100 * p.size
    // Gekürzt wird ohne Zeichen, nur das Komma am Ende fällt weg.
    val words = if (row.cut) row.words.dropLast(1) + row.words.last().copy(after = "") else row.words
    val pieces = mutableListOf<Piece>()
    var width = 0.0
    fun add(text: String, look: Look = Look.PLAIN, wide: Double = wide(text)) {
        if (text.isEmpty()) return
        pieces += Piece(text, width, wide, look)
        width += wide
    }
    if (words.none { it.code || it.parts != null }) add(words.joinToString(" ") { it.text + it.after })
    else words.forEachIndexed { i, word ->
        if (i > 0) width += spaceWidth(p, measure)
        if (word.code) add(word.text, Look.CODE, wordWidth(word.copy(after = ""), p, measure))
        else word.parts?.forEach { add(it.text, if (it.hit) Look.HIT else Look.PLAIN) } ?: add(word.text)
        add(word.after)
    }
    val pad = if (p.fresh) LABEL_PAD * p.size else 0.0
    val x = if (row.right) row.x - pad - width else row.x + pad + if (row.first) p.indent else 0.0
    return Line(pieces, x, row.y, width, p, p.number.takeIf { row.first })
}

private fun sceneOf(frame: Frame, blocks: List<Block?>, input: SceneInput, box: Bar = circle(frame)) =
    Scene(frame, blocks.map { it?.name.shown() }, blocks.map { block -> block?.rows.orEmpty().map { lineOf(it, input.measure) } }, box)

/** Felder über der Leiste: mit Treffern nach deren Anteil, sonst wie auf der Startseite. */
fun searchScene(input: SceneInput, typing: Typing): Scene {
    val size = input.size
    val scale = input.scale
    val results = typing.results?.takeIf { found -> !typing.drafting && found.groups.any { it.field in input.ids } }
    val draft = if (typing.drafting) draftShares(input.ids, typing.suggest, input.parts) else null
    val weights = draft?.weights ?: if (results == null) input.parts else searchWeights(input.ids.map { id -> results.groups.find { it.field == id }?.share ?: 0.0 })
    val lead = draft?.lead ?: if (results == null) -1 else weights.maxOrNull()?.let { weights.indexOf(it) } ?: -1
    val layout = searchLayout(weights, lead, typing.bar, Size(size.width, typing.visible), scale)
    val textScale = scale * input.textSize
    // Die Leiste hält schon Abstand zum unteren Rand.
    val margins = input.margins.copy(bottom = flowMargins(isCompact(size), scale).bottom)
    val aims = typing.aims?.takeIf { typing.drafting && it.size == input.fields.size }
    val blocks = if (results != null) input.fields.mapIndexed { i, field ->
        fitSearchField(layout, i, field.name, hitsOf(results, input.ids[i]), i == lead, size, input.measure, textScale, margins)
    } else if (aims != null) input.fields.mapIndexed { i, field ->
        fitSearchField(layout, i, field.name, aims[i].map(::aimHit), i == lead, size, input.measure, textScale, margins, all = true)
    } else {
        val o = Setting(size, input.measure, textScale, listOf(barRect(layout.bar, size)), margins = margins, floor = layout.floor)
        wedges(layout.frame, size).mapIndexed { i, parts ->
            biggest(parts)?.let { fitStart(it, input.fields[i], o, (if (o.compact) 22 else 40) * scale, (if (o.compact) 90 else 260) * scale, (if (o.compact) 9 else 14) * scale) }
        }
    }
    return sceneOf(layout.frame, blocks, input, layout.bar)
}

private fun startLike(frame: Frame, input: SceneInput, hint: Boolean, rough: Boolean): Scene {
    val setting = settingFor(input, frame, hint, rough)
    val blocks = wedges(frame, input.size).mapIndexed { i, parts -> biggest(parts)?.let { fitStart(it, input.fields[i], setting) } }
    return sceneOf(frame, blocks, input)
}

fun startScene(input: SceneInput) = startLike(input.home, input, hint = true, rough = false)

/** Startseite für eine beliebige Lage des Punkts, solange er gezogen wird. */
fun dragScene(frame: Frame, input: SceneInput, rough: Boolean) = startLike(frame, input, hint = false, rough = rough)

/** Ein Feld offen. Punkt und Namen im Fächer bleiben über der Navigationsleiste. */
fun openScene(open: Int, input: SceneInput): Scene {
    val floor = input.size.height - input.safe.bottom
    val frame = openFrame(open, input.fields.size, input.size.copy(height = floor))
    val setting = Setting(input.size, input.measure, input.scale * input.textSize, safe = input.safe)
    val names = wedges(frame, input.size).mapIndexed { i, parts ->
        val name = input.fields[i].name
        if (i == open) pageHeading(name, setting).shown() else biggest(parts)?.let { fitFanName(it, name, floor, setting) }.shown()
    }
    return Scene(frame, names, List(names.size) { emptyList() })
}

private fun mix(a: Double, b: Double, t: Double) = a + (b - a) * t

/**
 * Zwischenbild eines Namens. Weite Wege würden sich kreuzen: Dort blendet der Name aus und am Ziel wieder
 * ein, außer er [stays]. [t] ist der Wert der Kurve, [progress] die verstrichene Zeit, beide 0 bis 1.
 */
fun travel(a: StageName, b: StageName, t: Double, progress: Double, far: Double, stays: Boolean): StageName {
    val out = max(0.0, 1 - progress / 0.3)
    if (b.alpha == 0.0) return a.copy(alpha = a.alpha * out)
    if (a.alpha > 0 && (stays || hypot(a.x - b.x, a.y - b.y) < far)) return between(a, b, t)
    if (progress < 0.42 && a.alpha > 0) return a.copy(alpha = a.alpha * out)
    return b.copy(alpha = b.alpha * ((progress - 0.5) / 0.3).coerceIn(0.0, 1.0))
}

fun between(a: StageName, b: StageName, t: Double) =
    StageName(mix(a.x, b.x, t), mix(a.y, b.y, t), max(1.0, mix(a.size, b.size, t)), mix(a.alpha, b.alpha, t).coerceIn(0.0, 1.0))

/** Anteil, um den Namen dem Finger in [ms] nachrücken: 34 % je Bild bei 60 Hz, bei 120 Hz gleich schnell. */
fun chase(ms: Double) = 1 - 0.66.pow(ms * 60 / 1000)

/** Lage beim Ziehen. Aus einem offenen Feld ([home]) nähern sich die Grenzen dabei der Startseite. */
class Pull(val frame: Frame, val near: Double)

fun pull(base: Frame, home: Frame?, dot: Point, size: Size): Pull {
    val frame = dragFrame(base, dot, size)
    if (home == null) return Pull(frame, 0.0)
    val near = ((base.dot.y - frame.dot.y) / max(1.0, kotlin.math.abs(base.dot.y - home.dot.y))).coerceIn(0.0, 1.0)
    return Pull(Frame(frame.dot, frame.radius, DoubleArray(base.bounds.size) { mix(base.bounds[it], home.bounds[it], near) }), near)
}

fun between(a: Bar, b: Bar, t: Double) =
    Bar(mix(a.x, b.x, t), mix(a.y, b.y, t), max(0.0, mix(a.width, b.width, t)), max(0.0, mix(a.height, b.height, t)), max(0.0, mix(a.radius, b.radius, t)))

/** Alle Zeilen eines Eintrags als ein Rechteck, zum Vorlesen und Antippen. */
fun entryBoxes(lines: List<Line>): List<Pair<EntryTitle, Rect>> =
    lines.filter { it.p.opens != null }.groupBy { it.p.opens!! }.map { (entry, own) ->
        val left = own.minOf { it.x }
        val top = own.minOf { it.top }
        entry to Rect(left, top, own.maxOf { it.x + it.width } - left, own.maxOf { it.top + it.p.lineHeight } - top)
    }

/** Wie [entryBoxes] für die Ziele beim Speichern. */
fun aimBoxes(lines: List<Line>): List<Pair<Aim, Rect>> =
    lines.filter { it.p.aim != null }.groupBy { it.p.aim!! }.map { (aim, own) ->
        val left = own.minOf { it.x }
        val top = own.minOf { it.top }
        aim to Rect(left, top, own.maxOf { it.x + it.width } - left, own.maxOf { it.top + it.p.lineHeight } - top)
    }
