package com.n3ri.blossom.neu

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import android.widget.Toast
import androidx.compose.material3.Icon
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** Antippbarer Text in der Leiste. */
class BarLink(val label: String, val icon: ImageVector? = null, val onTap: () -> Unit)

/** Eine Zeile unter dem Getippten: Treffer, die in keinem Feld liegen. */
class BarGroup(val label: String, val items: List<BarLink>, val more: BarLink?)

/** Was die Leiste zeigt. [message]: Fehler oder „Nichts gefunden“ über dem Text, sonst leer. */
class Search(
    val value: String,
    val results: FieldSearch?,
    val message: String,
    /** Das Getippte wird ein Eintrag; [suggest] ist der Vorschlag dazu, solange er noch aussteht `null`. */
    val drafting: Boolean = false,
    val suggest: SuggestResponse? = null,
    /** Ziele je Feld, solange [drafting] gilt. */
    val aims: List<List<Aim>>? = null,
    /** Ein Ziel in einem Feld wurde angetippt. */
    val onAim: (Aim) -> Unit = {},
    val groups: List<BarGroup>,
    /** Gerade geöffnet: Tastatur zeigen, früher Getipptes ist markiert. */
    val focus: Boolean,
    val onFocused: () -> Unit,
    val onChange: (String) -> Unit,
    val onSubmit: () -> Unit,
)

/** Inhalt der Leiste, unten bündig in [box]. [s]: Maßstab samt Schriftgröße. Lage und Form setzt [modifier]. */
@Composable
internal fun Leiste(search: Search, box: BarSize, compact: Boolean, s: Double, ink: Color, label: String, placeholder: String, modifier: Modifier) {
    val density = LocalDensity.current
    val keyboard = LocalSoftwareKeyboardController.current
    val focus = remember { FocusRequester() }
    fun size(v: Double) = with(density) { (v * s).dp.toSp() }
    LaunchedEffect(search.focus) {
        if (!search.focus) return@LaunchedEffect
        focus.requestFocus()
        search.onFocused()
    }
    var field by remember { mutableStateOf(TextFieldValue(search.value, TextRange(if (search.focus) 0 else search.value.length, search.value.length))) }
    if (field.text != search.value) field = TextFieldValue(search.value, TextRange(search.value.length))
    val line = (if (compact) 27 else 46) * s
    val style = TextStyle(ink, size(if (compact) 20.0 else 36.0), FontWeight.SemiBold, fontFamily = BodyFamily, lineHeight = with(density) { line.dp.toSp() })
    val small = TextStyle(ink, size(if (compact) 16.0 else 19.0), FontWeight.Medium, fontFamily = BodyFamily)

    Box(
        // Die ganze Leiste gehört zum Textfeld, nichts davon öffnet das Feld darunter.
        modifier.pointerInput(Unit) {
            detectTapGestures {
                focus.requestFocus()
                keyboard?.show()
            }
        },
    ) {
        Column(
            Modifier
                .wrapContentSize(Alignment.BottomCenter, unbounded = true)
                .size(box.width.dp, box.height.dp)
                .padding(start = ((if (compact) 22 else 34) * s).dp, end = ((if (compact) 7 else 10) * s).dp, bottom = ((if (compact) 7 else 10) * s).dp),
            verticalArrangement = Arrangement.Bottom,
        ) {
            if (search.message.isNotEmpty()) {
                Text(
                    search.message,
                    Modifier.padding(bottom = (4 * s).dp).semantics { liveRegion = LiveRegionMode.Polite },
                    style = small, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            BasicTextField(
                value = field,
                onValueChange = {
                    val changed = it.text != field.text
                    field = it
                    if (changed) search.onChange(it.text)
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(end = (12 * s).dp, bottom = ((if (compact) 10 else 13) * s).dp)
                    .height((line * box.lines).dp)
                    .focusRequester(focus)
                    .semantics { contentDescription = label }
                    .onPreviewKeyEvent {
                        val enter = it.key == Key.Enter || it.key == Key.NumPadEnter
                        if (enter && it.type == KeyEventType.KeyDown) search.onSubmit()
                        enter
                    },
                textStyle = style,
                cursorBrush = SolidColor(ink),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { search.onSubmit() }),
                decorationBox = { inner ->
                    if (field.text.isEmpty()) Text(placeholder, Modifier.alpha(0.6f), style = style, maxLines = 1)
                    inner()
                },
            )
            for (group in search.groups) {
                Row(Modifier.fillMaxWidth().height((GROUP_ROW * s).dp), Arrangement.spacedBy(((if (compact) 12 else 22) * s).dp), Alignment.CenterVertically) {
                    Text(group.label, Modifier.alpha(0.7f), style = small, maxLines = 1)
                    for (item in group.items) {
                        if (item.icon != null) IconLink(item, ink)
                        else Link(item, small.copy(fontWeight = FontWeight.Bold), Modifier.weight(1f, fill = false))
                    }
                    group.more?.let { Link(it, small.copy(textDecoration = TextDecoration.Underline), Modifier.padding(end = (12 * s).dp)) }
                }
            }
        }
    }
}

@Composable
private fun Link(link: BarLink, style: TextStyle, modifier: Modifier) = Text(
    link.label,
    modifier.fillMaxHeight().clickable(role = Role.Button, onClick = link.onTap).wrapContentHeight(),
    style = style, maxLines = 1, overflow = TextOverflow.Ellipsis,
)

/**
 * Nur das Symbol, ohne Kreis und Rand. Die Tippfläche ist 48 dp groß, beim Drücken zeigt sie eine Rückmeldung.
 * Der Name steht für den Screenreader und erscheint bei langem Druck.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun IconLink(link: BarLink, ink: Color) {
    val context = LocalContext.current
    Box(
        Modifier.size(48.dp).clip(RoundedCornerShape(12.dp))
            .combinedClickable(
                role = Role.Button,
                onClickLabel = link.label,
                onLongClick = { Toast.makeText(context, link.label, Toast.LENGTH_SHORT).show() },
                onClick = link.onTap,
            )
            .semantics { contentDescription = link.label },
        contentAlignment = Alignment.Center,
    ) {
        Icon(link.icon!!, contentDescription = null, Modifier.size(28.dp), tint = ink)
    }
}
