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

/** Fertige Zeile: [x] ist die linke Kante des Texts, [width] seine Breite. */
class Line(val text: String, val x: Double, val top: Double, val width: Double, val p: Paragraph)

class Scene(val frame: Frame, val names: List<StageName>, val lines: List<List<Line>>)

data class SceneInput(
    val fields: List<FieldText>,
    val weights: List<Weighted>,
    val size: Size,
    val safe: Safe,
    val evening: Boolean,
    val right: Boolean,
    /** Eingestellte Textgröße im Verhältnis zu 18. */
    val textSize: Double,
    /** Hinweis am Punkt, leer = keiner. */
    val hint: String,
    val measure: Measure,
) {
    val scale = scaleOf(size)
    val home: Frame by lazy { startFrame(shares(weights, evening, isCompact(size)), size, right) }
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
    val base = flowMargins(compact, scale)
    val safe = input.safe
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
        margins = base.copy(
            left = max(base.left, safe.left + AIR),
            right = max(base.right, safe.right + AIR),
            top = max(base.top, safe.top + AIR),
            bottom = max(base.bottom, safe.bottom + AIR),
        ),
    )
}

private fun NameBox?.shown() = this?.let { StageName(it.x, it.y, it.size, 1.0) } ?: HIDDEN

private fun lineOf(row: Row, measure: Measure): Line {
    val p = row.p
    val text = row.words.mapIndexed { i, word ->
        // Gekürzt wird ohne Zeichen, nur das Komma am Ende fällt weg.
        if (row.cut && i == row.words.lastIndex) word.text else word.text + word.after
    }.joinToString(" ")
    val width = measure.body(text, p.bold) / 100 * p.size
    val pad = if (p.fresh) LABEL_PAD * p.size else 0.0
    return Line(text, if (row.right) row.x - pad - width else row.x + pad, row.y, width, p)
}

private fun startLike(frame: Frame, input: SceneInput, hint: Boolean, rough: Boolean): Scene {
    val setting = settingFor(input, frame, hint, rough)
    val blocks = wedges(frame, input.size).mapIndexed { i, parts -> biggest(parts)?.let { fitStart(it, input.fields[i], setting) } }
    return Scene(frame, blocks.map { it?.name.shown() }, blocks.map { block -> block?.rows.orEmpty().map { lineOf(it, input.measure) } })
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
