package com.n3ri.blossom.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color

// Markenfarben (brand/): Blüte #FFFFFF → #FBD3E0 → #F28DB2 auf #232634 → #0D0F15.
val Rose = Color(0xFFF28DB2)
val Blush = Color(0xFFFBD3E0)
val Night = Color(0xFF0D0F15)
val Slate = Color(0xFF232634)
val SlateHigh = Color(0xFF2E3242)
val Muted = Color(0xFF9AA0B4)

val BackgroundBrush = Brush.verticalGradient(listOf(Slate, Night))
val RoseBrush = Brush.linearGradient(listOf(Color.White, Blush, Rose))

private val scheme = darkColorScheme(
    primary = Rose,
    onPrimary = Night,
    primaryContainer = Color(0xFF5A2A40),
    onPrimaryContainer = Blush,
    secondary = Blush,
    onSecondary = Night,
    secondaryContainer = SlateHigh,
    onSecondaryContainer = Blush,
    background = Night,
    onBackground = Color(0xFFECEDF3),
    surface = Night,
    onSurface = Color(0xFFECEDF3),
    surfaceVariant = Slate,
    onSurfaceVariant = Muted,
    surfaceContainer = Slate,
    surfaceContainerLow = Color(0xFF181B25),
    surfaceContainerHigh = SlateHigh,
    surfaceContainerHighest = Color(0xFF383C4E),
    outline = Color(0xFF4A4F64),
    outlineVariant = Color(0xFF30344A),
    error = Color(0xFFFF8A80),
)

@Composable
fun BlossomTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme, content = content)
}
