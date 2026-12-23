package com.n3ri.blossom.neu

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.R

private fun androidx.compose.ui.text.AnnotatedString.Builder.add(spans: List<MdSpan>) {
    for (span in spans) when (span) {
        is MdSpan.Text -> append(span.text)
        is MdSpan.Bold -> withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { add(span.children) }
        is MdSpan.Italic -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { add(span.children) }
        is MdSpan.Underline -> withStyle(SpanStyle(textDecoration = TextDecoration.Underline)) { add(span.children) }
        is MdSpan.Code -> withStyle(SpanStyle(fontFamily = FontFamily.Monospace)) { append(span.text) }
        is MdSpan.Link -> append(span.name)
    }
}

/** Eine Zeile mit fett, kursiv und unterstrichen. */
fun styled(source: String): AnnotatedString = buildAnnotatedString { add(spansOf(source)) }

/** Der Text eines Eintrags: Überschriften, Unterüberschriften, Listen, Schritte und Absätze. */
@Composable
internal fun Marked(source: String, paint: Paint) {
    Column(Modifier.fillMaxWidth()) {
        for (block in blocksOf(source)) when (block) {
            is MdBlock.Heading -> Text(
                styled(block.text),
                Modifier.padding(top = if (block.level == 1) 16.dp else 12.dp, bottom = 4.dp),
                color = paint.ink,
                fontSize = if (block.level == 1) 24.sp else 20.sp,
                lineHeight = if (block.level == 1) 28.sp else 24.sp,
                fontWeight = FontWeight.Bold,
            )
            is MdBlock.Bullets -> for (item in block.items) Row(Modifier.padding(vertical = 3.dp)) {
                Text("•", Modifier.widthIn(min = 24.dp), color = paint.ink, fontSize = 17.sp, lineHeight = 25.sp)
                Text(styled(item), color = paint.ink, fontSize = 17.sp, lineHeight = 25.sp)
            }
            is MdBlock.Steps -> block.items.forEachIndexed { i, item ->
                Row(Modifier.padding(vertical = 3.dp)) {
                    Text("${i + 1}.", Modifier.widthIn(min = 28.dp), color = paint.ink, fontSize = 17.sp, lineHeight = 25.sp, fontWeight = FontWeight.Bold)
                    Text(styled(item), color = paint.ink, fontSize = 17.sp, lineHeight = 25.sp)
                }
            }
            is MdBlock.Paragraph -> Text(styled(block.text), Modifier.padding(vertical = 3.dp), color = paint.ink, fontSize = 17.sp, lineHeight = 25.sp)
        }
    }
}

/** Text und Auswahl des Editors; die Knöpfe der Formatleiste wirken auf die Auswahl oder die Zeilen des Cursors. */
internal class FormatState(value: String, var onChange: (String) -> Unit) {
    var field by mutableStateOf(TextFieldValue(value, TextRange(value.length)))

    fun apply(change: (String, Int, Int) -> Edit) {
        val sel = field.selection
        val edit = change(field.text, minOf(sel.start, sel.end), maxOf(sel.start, sel.end))
        field = TextFieldValue(edit.value, TextRange(edit.start, edit.end))
        onChange(edit.value)
    }
}

@Composable
internal fun rememberFormat(value: String, onChange: (String) -> Unit): FormatState {
    val state = remember { FormatState(value, onChange) }
    state.onChange = onChange
    // Ein Text von außen (etwa nach einem Konflikt) ersetzt den Inhalt.
    LaunchedEffect(value) { if (value != state.field.text) state.field = TextFieldValue(value, TextRange(value.length)) }
    return state
}

/** Formatleiste als Knöpfe, waagerecht zu wischen. */
@Composable
internal fun FormatBar(state: FormatState, paint: Paint) {
    val tools = listOf<Triple<String, Int, (String, Int, Int) -> Edit>>(
        Triple("F", R.string.neu_fmt_bold) { v, s, e -> wrapSelection(v, s, e, "**") },
        Triple("K", R.string.neu_fmt_italic) { v, s, e -> wrapSelection(v, s, e, "*") },
        Triple("U", R.string.neu_fmt_underline) { v, s, e -> wrapSelection(v, s, e, "++") },
        Triple("H1", R.string.neu_fmt_heading) { v, s, e -> prefixLines(v, s, e, "# ") },
        Triple("H2", R.string.neu_fmt_subheading) { v, s, e -> prefixLines(v, s, e, "## ") },
        Triple("•", R.string.neu_fmt_list) { v, s, e -> prefixLines(v, s, e, "- ") },
        Triple("1.", R.string.neu_fmt_numbers) { v, s, e -> prefixLines(v, s, e, "1. ") },
    )
    Knoepfe {
        for ((mark, name, change) in tools) {
            val description = stringResource(name)
            Box(Modifier.semantics { contentDescription = description }) { Knopf(mark, paint) { state.apply(change) } }
        }
    }
    Box(Modifier.padding(top = 8.dp))
}

/** Das Textfeld zum Ändern. */
@Composable
internal fun FormatInput(state: FormatState, label: String, paint: Paint) {
    BasicTextField(
        value = state.field,
        onValueChange = { new ->
            val changed = new.text != state.field.text
            state.field = new
            if (changed) state.onChange(new.text)
        },
        modifier = Modifier.fillMaxWidth().heightIn(min = 120.dp).padding(bottom = 12.dp).semantics { contentDescription = label },
        textStyle = LocalTextStyle.current.copy(color = paint.ink, fontSize = 17.sp, lineHeight = 25.sp, fontWeight = FontWeight.Medium),
        cursorBrush = SolidColor(paint.ink),
    )
}
