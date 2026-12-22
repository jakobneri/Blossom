package com.n3ri.blossom.neu

import android.content.Context
import android.graphics.Paint
import android.graphics.Rect as PixelRect
import android.graphics.Typeface
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import com.n3ri.blossom.R

@OptIn(ExperimentalTextApi::class)
private fun atkinson(weight: Int) =
    Font(R.font.neu_atkinson, FontWeight(weight), variationSettings = FontVariation.Settings(FontVariation.weight(weight)))

/** Schriften für Seiten. Auf der Bühne zeichnet [StageType] selbst. */
val BodyFamily = FontFamily(atkinson(500), atkinson(600), atkinson(700))
val HeadingFamily = FontFamily(Font(R.font.neu_heros, FontWeight.Bold))

/**
 * Schriften der Bühne: misst für den Satz und zeichnet. Überschriften gibt es in Heros und Atkinson,
 * andere Einstellungen fallen auf Heros zurück. Gemessen wird auch außerhalb des UI-Threads.
 */
class StageType(context: Context, heading: String) : Measure {
    private val hyperlegible = heading == "atkinson"
    private val heros = context.resources.getFont(R.font.neu_heros)
    private val atkinson = context.resources.getFont(R.font.neu_atkinson)
    private val mono = context.resources.getFont(R.font.neu_atkinson_mono)

    private fun paint(weight: Int?, spacing: Float, body: Typeface = atkinson) = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
        isLinearText = true
        textSize = BASE
        letterSpacing = spacing
        typeface = if (weight == null) heros else body
        if (weight != null) fontVariationSettings = "'wght' $weight"
    }

    private fun headingPaint() = if (hyperlegible) paint(800, -0.03f) else paint(null, -0.036f)

    /** Nur zum Zeichnen, in Größe [BASE]; Größe über die Leinwand skalieren. */
    val name = headingPaint()
    val regular = paint(500, 0f)
    val bold = paint(700, 0f)
    val code = paint(500, -0.03f, mono)

    private val nameRuler = headingPaint()
    private val regularRuler = paint(500, 0f)
    private val boldRuler = paint(700, 0f)
    private val codeRuler = paint(500, -0.03f, mono)
    private val widths = HashMap<String, Double>()
    private val sides = HashMap<String, Bearings>()

    override fun name(text: String) = width("h", nameRuler, text)
    override fun body(text: String, bold: Boolean) = if (bold) width("b", boldRuler, text) else width("r", regularRuler, text)
    override fun code(text: String) = width("c", codeRuler, text)

    override fun bearings(text: String): Bearings = synchronized(this) {
        sides.getOrPut(text) {
            // Zehnfach messen: Android gibt die Tinte nur in ganzen Pixeln an.
            val bounds = PixelRect()
            nameRuler.textSize = BASE * 10
            nameRuler.getTextBounds(text, 0, text.length, bounds)
            val advance = nameRuler.measureText(text)
            nameRuler.textSize = BASE
            Bearings(bounds.left / 10.0, (advance - bounds.right) / 10.0)
        }
    }

    private fun width(key: String, ruler: Paint, text: String): Double = synchronized(this) {
        widths.getOrPut("$key$text") { ruler.measureText(text).toDouble() }
    }

    companion object {
        const val BASE = 100f

        /** Grundlinie in einer Zeile der Höhe [lineHeight], wie im Browser mittig gesetzt; Maße von Atkinson. */
        fun baseline(lineHeight: Double, size: Double) = (lineHeight - 1.3 * size) / 2 + 0.984 * size
    }
}
