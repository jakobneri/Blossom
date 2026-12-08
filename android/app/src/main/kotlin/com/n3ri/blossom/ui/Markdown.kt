package com.n3ri.blossom.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.ui.theme.Blush
import com.n3ri.blossom.ui.theme.Rose
import com.n3ri.blossom.ui.theme.Slate

/** Blöcke eines kleinen Markdown-Subsets (genug für Notizen; kein voller CommonMark). */
sealed interface MdBlock {
    data class Heading(val level: Int, val text: String) : MdBlock
    data class Paragraph(val text: String) : MdBlock
    data class Item(val indent: Int, val marker: String, val text: String) : MdBlock
    data class Quote(val text: String) : MdBlock
    data class Code(val text: String) : MdBlock
    data object Rule : MdBlock
}

private val heading = Regex("^(#{1,6})\\s+(.*)$")
private val rule = Regex("^\\s*([-*_])(\\s*\\1){2,}\\s*$")
private val bullet = Regex("^(\\s*)[-*+]\\s+(\\[[ xX]]\\s+)?(.*)$")
private val ordered = Regex("^(\\s*)(\\d+)[.)]\\s+(.*)$")
private val quote = Regex("^>\\s?(.*)$")

fun parseMarkdown(src: String): List<MdBlock> {
    val out = mutableListOf<MdBlock>()
    var lines = src.replace("\r\n", "\n").split("\n")
    // YAML-Frontmatter überspringen
    if (lines.firstOrNull()?.trim() == "---") {
        val end = lines.drop(1).indexOfFirst { it.trim() == "---" }
        if (end >= 0) lines = lines.drop(end + 2)
    }
    val para = StringBuilder()
    fun flush() {
        if (para.isNotBlank()) out += MdBlock.Paragraph(para.toString().trimEnd())
        para.clear()
    }
    var i = 0
    while (i < lines.size) {
        val line = lines[i]
        if (line.trimStart().startsWith("```")) {
            flush()
            val code = StringBuilder()
            i++
            while (i < lines.size && !lines[i].trimStart().startsWith("```")) {
                code.appendLine(lines[i]); i++
            }
            out += MdBlock.Code(code.toString().trimEnd())
            i++
            continue
        }
        when {
            line.isBlank() -> flush()
            rule.matches(line) -> { flush(); out += MdBlock.Rule }
            heading.matches(line) -> {
                flush()
                val m = heading.find(line)!!
                out += MdBlock.Heading(m.groupValues[1].length, m.groupValues[2].trimEnd('#', ' '))
            }
            bullet.matches(line) -> {
                flush()
                val m = bullet.find(line)!!
                val box = m.groupValues[2].trim()
                val marker = when {
                    box.isEmpty() -> "•"
                    box.contains('x', ignoreCase = true) -> "☑"
                    else -> "☐"
                }
                out += MdBlock.Item(m.groupValues[1].length / 2, marker, m.groupValues[3])
            }
            ordered.matches(line) -> {
                flush()
                val m = ordered.find(line)!!
                out += MdBlock.Item(m.groupValues[1].length / 2, m.groupValues[2] + ".", m.groupValues[3])
            }
            quote.matches(line) -> { flush(); out += MdBlock.Quote(quote.find(line)!!.groupValues[1]) }
            else -> para.append(line).append('\n')
        }
        i++
    }
    flush()
    return out
}

private val inlinePattern = Regex(
    "`([^`]+)`" + // 1 code
        "|\\[\\[([^\\]|]+)(?:\\|([^\\]]+))?]]" + // 2 wiki, 3 alias
        "|\\[([^\\]]+)]\\(([^)\\s]+)\\)" + // 4 text, 5 url
        "|\\*\\*(.+?)\\*\\*|__(.+?)__" + // 6,7 bold
        "|~~(.+?)~~" + // 8 strike
        "|(?<![\\w*])\\*(?!\\s)(.+?)(?<!\\s)\\*(?!\\w)|(?<![\\w_])_(?!\\s)(.+?)(?<!\\s)_(?!\\w)" + // 9,10 italic
        "|(https?://[^\\s)\\]]+)", // 11 bare url
)

/** Inline-Formatierung als AnnotatedString; [[Wikilinks]] rufen [onWiki] auf. */
fun inlineMarkdown(text: String, onWiki: ((String) -> Unit)? = null): AnnotatedString = buildAnnotatedString {
    appendInline(text, onWiki)
}

private val linkStyle get() = TextLinkStyles(SpanStyle(color = Rose, textDecoration = TextDecoration.Underline))
private val wikiStyle get() = TextLinkStyles(SpanStyle(color = Blush, fontWeight = FontWeight.Medium))

private fun AnnotatedString.Builder.appendInline(text: String, onWiki: ((String) -> Unit)?) {
    var pos = 0
    for (m in inlinePattern.findAll(text)) {
        append(text.substring(pos, m.range.first))
        val g = m.groups
        when {
            g[1] != null -> withStyle(SpanStyle(fontFamily = FontFamily.Monospace, background = Slate)) { append(g[1]!!.value) }
            g[2] != null -> {
                val target = g[2]!!.value.trim()
                val label = g[3]?.value ?: target
                if (onWiki != null) {
                    withLink(LinkAnnotation.Clickable("wiki", wikiStyle) { onWiki(target) }) { append(label) }
                } else {
                    withStyle(wikiStyle.style!!) { append(label) }
                }
            }
            g[4] != null -> withLink(LinkAnnotation.Url(g[5]!!.value, linkStyle)) { appendInline(g[4]!!.value, null) }
            g[6] != null || g[7] != null ->
                withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = Blush)) { appendInline((g[6] ?: g[7])!!.value, onWiki) }
            g[8] != null -> withStyle(SpanStyle(textDecoration = TextDecoration.LineThrough)) { appendInline(g[8]!!.value, onWiki) }
            g[9] != null || g[10] != null ->
                withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { appendInline((g[9] ?: g[10])!!.value, onWiki) }
            g[11] != null -> withLink(LinkAnnotation.Url(g[11]!!.value, linkStyle)) { append(g[11]!!.value) }
        }
        pos = m.range.last + 1
    }
    append(text.substring(pos))
}

@Composable
fun Markdown(source: String, modifier: Modifier = Modifier, onWiki: (String) -> Unit) {
    val blocks = remember(source) { parseMarkdown(source) }
    val type = MaterialTheme.typography
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (b in blocks) {
            when (b) {
                is MdBlock.Heading -> Text(
                    inlineMarkdown(b.text, onWiki),
                    style = when (b.level) {
                        1 -> type.headlineSmall
                        2 -> type.titleLarge
                        3 -> type.titleMedium
                        else -> type.titleSmall
                    },
                    color = if (b.level <= 2) Blush else MaterialTheme.colorScheme.onBackground,
                    modifier = Modifier.padding(top = 6.dp),
                )
                is MdBlock.Paragraph -> Text(inlineMarkdown(b.text, onWiki), style = type.bodyLarge)
                is MdBlock.Item -> Row(Modifier.padding(start = (b.indent * 16).dp)) {
                    Text(b.marker, color = Rose, modifier = Modifier.width(24.dp), style = type.bodyLarge)
                    Text(inlineMarkdown(b.text, onWiki), style = type.bodyLarge)
                }
                is MdBlock.Quote -> {
                    val c = Rose
                    Text(
                        inlineMarkdown(b.text, onWiki),
                        style = type.bodyLarge.copy(fontStyle = FontStyle.Italic),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .drawBehind { drawLine(c, Offset(0f, 0f), Offset(0f, size.height), 3.dp.toPx()) }
                            .padding(start = 12.dp),
                    )
                }
                is MdBlock.Code -> Box(
                    Modifier.fillMaxWidth()
                        .background(Slate, RoundedCornerShape(8.dp))
                        .horizontalScroll(rememberScrollState())
                        .padding(12.dp),
                ) { Text(b.text, fontFamily = FontFamily.Monospace, style = type.bodyMedium) }
                MdBlock.Rule -> HorizontalDivider(Modifier.padding(vertical = 4.dp))
            }
        }
    }
}
