// Speichern aus der Leiste: Suche oder Eintrag, Titel und Text, muss der Nutzer das Ziel wählen?
// Gegenstück zu felder/ziele.ts im Web, gleiche Regeln.
package com.n3ri.blossom.neu

/** Kurze Wörter suchen, Sätze sollen gespeichert werden. */
fun isNote(query: String): Boolean {
    val q = query.trim()
    return q.length > 30 || Regex("\\n|[:.,;]\\s|[:.]$").containsMatchIn(query) || q.split(Regex("\\s+")).size > 4
}

/** Titel und Text. [title] ist `null`, wenn der Server ihn ableiten soll. */
data class Split(val title: String?, val text: String)

/** „Titel: Rest“, „Titel. Rest“ oder eine erste Zeile werden Titel und Text. */
fun splitNote(value: String): Split {
    val text = value.trim()
    val at = Regex("[:.](\\s|$)|\\n").find(text)?.range?.first ?: -1
    // Unter drei Zeichen ist es eher eine Abkürzung als ein Titel.
    if (at < 3 || at > 59) return Split(null, text)
    val rest = text.substring(at + 1).trim()
    return if (rest.isEmpty()) Split(null, text) else Split(text.substring(0, at).trim(), rest)
}

/** Muss der Nutzer das Ziel selbst wählen? Schwellen: docs/neu/konfiguration.md, `[ui.filing]`. */
fun mustAsk(mode: String, suggestion: Suggestion?): Boolean {
    if (suggestion == null) return true
    if (suggestion.reason == "rule") return false
    if (mode == "ask") return true
    return mode == "unsure" && suggestion.reason == "embedding" && suggestion.confidence < 0.9
}

/** Themen eines Felds, die zum Getippten passen: Wortanfang, sonst genügt es, wenn es darin vorkommt. */
fun matchingTopics(fields: List<Field>, filter: String): List<List<Topic>> {
    val q = filter.trim().lowercase()
    if (q.isEmpty()) return fields.map { it.topics }
    fun starts(name: String) = name.lowercase().let { n -> n.startsWith(q) || n.split(Regex("[\\s-]+")).any { it.startsWith(q) } }
    val any = fields.any { f -> f.topics.any { starts(it.name) } }
    return fields.map { f -> f.topics.filter { if (any) starts(it.name) else it.name.lowercase().contains(q) } }
}
