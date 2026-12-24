package com.n3ri.blossom.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color

// Markenfarben (brand/): Blüte #FFFFFF → #FBD3E0 → #F28DB2 auf #232634 → #0D0F15.
private val Rose = Color(0xFFF28DB2)
private val Blush = Color(0xFFFBD3E0)
private val Night = Color(0xFF0D0F15)
private val Slate = Color(0xFF232634)

val BackgroundBrush: Brush get() = Brush.verticalGradient(listOf(Slate, Night))

private val scheme = darkColorScheme(primary = Rose, onPrimary = Night, secondary = Blush, onSecondary = Night, background = Night, surface = Night)

@Composable
fun BlossomTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme, content = content)
}
