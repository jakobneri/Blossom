package com.n3ri.blossom.neu

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Untergrund und Schrift der Bildschirme vor und neben der Oberfläche (Anmeldung, Schnellnotiz): Creme am Tag, Schwarzbraun am Abend. */
@Composable
internal fun basePaint(): Paint =
    if (isSystemInDarkTheme()) Paint(Color(0xFF141413), Color(0xFFF6F3EE)) else Paint(Color(0xFFF6F3EE), Color(0xFF0A0A0A))

/** Schrift der neuen Oberfläche für alles darunter. */
@Composable
internal fun WithNeuText(content: @Composable () -> Unit) = CompositionLocalProvider(
    LocalTextStyle provides LocalTextStyle.current.copy(fontFamily = BodyFamily, fontWeight = FontWeight.Medium),
    content = content,
)

/** Eingabefeld mit Beschriftung darüber und Rand, wie die Knöpfe gerundet. */
@Composable
internal fun Eingabe(
    value: String,
    onChange: (String) -> Unit,
    label: String,
    paint: Paint,
    singleLine: Boolean = true,
    keyboard: KeyboardOptions = KeyboardOptions.Default,
    actions: KeyboardActions = KeyboardActions.Default,
    minHeight: androidx.compose.ui.unit.Dp = 56.dp,
    modifier: Modifier = Modifier,
    hint: String = "",
) {
    Column(modifier.fillMaxWidth().padding(bottom = 12.dp)) {
        Text(label, color = paint.ink.copy(alpha = 0.75f), fontSize = 14.sp, fontWeight = FontWeight.Bold)
        BasicTextField(
            value = value,
            onValueChange = onChange,
            singleLine = singleLine,
            keyboardOptions = keyboard,
            keyboardActions = actions,
            textStyle = LocalTextStyle.current.copy(color = paint.ink, fontSize = 17.sp, lineHeight = 24.sp),
            cursorBrush = SolidColor(paint.ink),
            modifier = Modifier.fillMaxWidth().padding(top = 4.dp)
                .border(2.dp, paint.ink, RoundedCornerShape(20.dp))
                .heightIn(min = minHeight)
                .padding(horizontal = 16.dp, vertical = 14.dp)
                .semantics { contentDescription = label },
            decorationBox = { inner ->
                if (value.isEmpty() && hint.isNotEmpty()) Text(hint, color = paint.ink.copy(alpha = 0.4f), fontSize = 17.sp, lineHeight = 24.sp)
                inner()
            },
        )
    }
}
