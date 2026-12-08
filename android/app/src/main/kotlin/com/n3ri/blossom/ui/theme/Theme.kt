package com.n3ri.blossom.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver

/**
 * Farben, die der Nutzer in seiner Einstellungs-Datei gesetzt hat (`ui.colors.*`, ADR 0012).
 * Nur ausdrücklich gesetzte Schlüssel überschreiben das App-Design; ohne Datei sieht alles aus wie bisher.
 * Snapshot-State: Compose zeichnet neu, sobald neue Werte vom Server kommen.
 */
object UiColors {
    var overrides by mutableStateOf<Map<String, Color>>(emptyMap())

    fun pick(key: String, default: Color): Color = overrides["ui.colors.$key"] ?: default
}

// Markenfarben (brand/): Blüte #FFFFFF → #FBD3E0 → #F28DB2 auf #232634 → #0D0F15.
val Rose: Color get() = UiColors.pick("accent", Color(0xFFF28DB2))
val Blush: Color get() = UiColors.pick("accent_soft", Color(0xFFFBD3E0))
val Night: Color get() = UiColors.pick("background", Color(0xFF0D0F15))
val Slate: Color get() = UiColors.pick("surface", Color(0xFF232634))
val SlateHigh: Color get() = UiColors.pick("surface_2", Color(0xFF2E3242))
val Muted: Color get() = UiColors.pick("muted", Color(0xFF9AA0B4))
private val Text: Color get() = UiColors.pick("text", Color(0xFFECEDF3))

val BackgroundBrush: Brush get() = Brush.verticalGradient(listOf(Slate, Night))
val RoseBrush: Brush get() = Brush.linearGradient(listOf(Color.White, Blush, Rose))

private fun scheme() = darkColorScheme(
    primary = Rose,
    onPrimary = Night,
    primaryContainer = UiColors.overrides["ui.colors.accent"]?.copy(alpha = 0.35f)?.compositeOver(Night)
        ?: Color(0xFF5A2A40),
    onPrimaryContainer = Blush,
    secondary = Blush,
    onSecondary = Night,
    secondaryContainer = SlateHigh,
    onSecondaryContainer = Blush,
    background = Night,
    onBackground = Text,
    surface = Night,
    onSurface = Text,
    surfaceVariant = Slate,
    onSurfaceVariant = Muted,
    surfaceContainer = Slate,
    surfaceContainerLow = UiColors.pick("surface", Color(0xFF181B25)),
    surfaceContainerHigh = SlateHigh,
    surfaceContainerHighest = UiColors.pick("surface_2", Color(0xFF383C4E)),
    outline = UiColors.pick("line", Color(0xFF4A4F64)),
    outlineVariant = UiColors.pick("line", Color(0xFF30344A)),
    error = UiColors.pick("danger", Color(0xFFFF8A80)),
)

@Composable
fun BlossomTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme(), content = content)
}

/** `#rrggbb` oder `#rrggbbaa` → Farbe; sonst null. */
fun parseHexColor(s: String): Color? {
    if (!s.startsWith('#') || (s.length != 7 && s.length != 9)) return null
    val v = s.substring(1).toLongOrNull(16) ?: return null
    return if (s.length == 7) Color(0xFF000000 or v) else Color(((v and 0xFF) shl 24) or (v ushr 8))
}
