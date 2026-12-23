package com.n3ri.blossom.neu

/*
 * Auszeichnung in Einträgen: Überschriften, Listen, fett, kursiv, unterstrichen. Dieselben Regeln wie im Web
 * (web/src/neu/eintrag/auszeichnung.ts). Unterstrichen gibt es in Markdown nicht, hier gilt ++Text++.
 */

sealed interface MdBlock {
    /** [level] 1 ist eine Überschrift, 2 eine Unterüberschrift. */
    data class Heading(val level: Int, val text: String) : MdBlock
    data class Bullets(val items: List<String>) : MdBlock
    data class Steps(val items: List<String>) : MdBlock
    data class Paragraph(val text: String) : MdBlock
}

private val HEADING = Regex("^(#{1,3})\\s+(.+?)\\s*$")
private val BULLET = Regex("^[-*+]\\s+(.*)$")
private val STEP = Regex("^\\d+\\.\\s+(.*)$")

/** Zeilen zu Blöcken: `#` Überschrift, `##` und `###` Unterüberschrift, `- ` Liste, `1. ` Schritte, sonst Absatz. */
fun blocksOf(source: String): List<MdBlock> {
    val blocks = mutableListOf<MdBlock>()
    for (line in source.split('\n')) {
        val heading = HEADING.find(line)
        val bullet = BULLET.find(line)
        val step = STEP.find(line)
        val last = blocks.lastOrNull()
        when {
            heading != null -> blocks += MdBlock.Heading(if (heading.groupValues[1].length == 1) 1 else 2, heading.groupValues[2])
            bullet != null -> if (last is MdBlock.Bullets) blocks[blocks.lastIndex] = MdBlock.Bullets(last.items + bullet.groupValues[1])
            else blocks += MdBlock.Bullets(listOf(bullet.groupValues[1]))
            step != null -> if (last is MdBlock.Steps) blocks[blocks.lastIndex] = MdBlock.Steps(last.items + step.groupValues[1])
            else blocks += MdBlock.Steps(listOf(step.groupValues[1]))
            line.isNotBlank() -> blocks += MdBlock.Paragraph(line)
        }
    }
    return blocks
}

sealed interface MdSpan {
    data class Text(val text: String) : MdSpan
    data class Bold(val children: List<MdSpan>) : MdSpan
    data class Italic(val children: List<MdSpan>) : MdSpan
    data class Underline(val children: List<MdSpan>) : MdSpan
    data class Code(val text: String) : MdSpan
    data class Link(val name: String) : MdSpan
}

private val TOKENS = Regex("\\*\\*[^*]+\\*\\*|\\+\\+[^+]+\\+\\+|\\*[^*\\s][^*]*\\*|`[^`]+`|\\[\\[[^\\]]+\\]\\]")

/** Eine Zeile in Abschnitte; fett, kursiv und unterstrichen dürfen ineinander stehen, wenn die Zeichen sich nicht stören. */
fun spansOf(source: String): List<MdSpan> {
    val spans = mutableListOf<MdSpan>()
    var from = 0
    for (m in TOKENS.findAll(source)) {
        if (m.range.first > from) spans += MdSpan.Text(source.substring(from, m.range.first))
        val part = m.value
        spans += when {
            part.startsWith("**") && part.length > 4 -> MdSpan.Bold(spansOf(part.substring(2, part.length - 2)))
            part.startsWith("++") && part.length > 4 -> MdSpan.Underline(spansOf(part.substring(2, part.length - 2)))
            part.startsWith("*") && part.length > 2 && part.endsWith("*") -> MdSpan.Italic(spansOf(part.substring(1, part.length - 1)))
            part.startsWith("`") && part.length > 2 -> MdSpan.Code(part.substring(1, part.length - 1))
            part.startsWith("[[") -> MdSpan.Link(part.substring(2, part.length - 2))
            else -> MdSpan.Text(part)
        }
        from = m.range.last + 1
    }
    if (from < source.length) spans += MdSpan.Text(source.substring(from))
    return spans
}

/** Text ohne Auszeichnung, für Vorschauen. */
fun plain(source: String): String = source
    .replace(Regex("(?m)^#{1,3}\\s+"), "")
    .replace(Regex("(?m)^[-*+]\\s+"), "")
    .replace(Regex("\\[\\[([^\\]]+)\\]\\]"), "$1")
    .replace(Regex("\\+\\+|[*`]"), "")

/** Text mit Auswahl [start] bis [end]. */
data class Edit(val value: String, val start: Int, val end: Int)

/** Die Auswahl in [mark] einfassen; steht sie schon darin, fällt die Auszeichnung weg. Ohne Auswahl bleibt der Cursor dazwischen. */
fun wrapSelection(value: String, start: Int, end: Int, mark: String): Edit {
    val before = value.substring(0, start)
    val picked = value.substring(start, end)
    val after = value.substring(end)
    if (before.endsWith(mark) && after.startsWith(mark)) {
        return Edit(before.dropLast(mark.length) + picked + after.drop(mark.length), start - mark.length, end - mark.length)
    }
    return Edit(before + mark + picked + mark + after, start + mark.length, end + mark.length)
}

private val LINE_MARK = Regex("^(#{1,3}\\s+|[-*+]\\s+|\\d+\\.\\s+)")
private val NUMBER = Regex("^\\d+\\.\\s")

/** Vor jede Zeile der Auswahl [prefix] setzen; trägt schon jede Zeile ihn, wird er entfernt. `1. ` zählt hoch. */
fun prefixLines(value: String, start: Int, end: Int, prefix: String): Edit {
    val from = value.lastIndexOf('\n', start - 1) + 1
    val stop = value.indexOf('\n', end)
    val to = if (stop < 0) value.length else stop
    val lines = value.substring(from, to).split('\n')
    val numbered = prefix == "1. "
    fun has(l: String) = if (numbered) NUMBER.containsMatchIn(l) else l.startsWith(prefix)
    fun strip(l: String) = if (numbered) l.replace(NUMBER, "") else l.drop(prefix.length)
    val off = lines.all(::has)
    val next = lines.mapIndexed { i, l -> if (off) strip(l) else (if (numbered) "${i + 1}. " else prefix) + l.replace(LINE_MARK, "") }
    val text = next.joinToString("\n")
    return Edit(value.substring(0, from) + text + value.substring(to), from, from + text.length)
}
