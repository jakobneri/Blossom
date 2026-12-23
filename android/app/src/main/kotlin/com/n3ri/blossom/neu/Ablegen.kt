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

/** Das Getippte wird ein Eintrag: ein Satz, oder ein Wort ohne Treffer. */
fun isDrafting(query: String, results: FieldSearch?): Boolean =
    query.isNotBlank() && (isNote(query) || (results != null && results.groups.none { it.hits.isNotEmpty() }))

/** Anteile der Felder und Lage des Felds, das groß liegt ([lead], -1 = keines), wenn ein Vorschlag da ist. */
class DraftShares(val weights: List<Double>, val lead: Int)

/**
 * Beim Tippen eines Eintrags: Felder so groß wie ihr Vorschlag, das vorgeschlagene Feld groß. Ohne Vorschlag
 * gelten die Anteile der Startseite ([base]).
 */
fun draftShares(ids: List<String>, suggest: SuggestResponse?, base: List<Double>): DraftShares {
    val all = suggest?.let { listOfNotNull(it.suggestion) + it.alternatives }.orEmpty()
    val strength = ids.map { id -> all.filter { it.field == id }.maxOfOrNull { it.confidence } ?: 0.0 }
    val total = strength.sum()
    val lead = suggest?.suggestion?.let { s -> ids.indexOf(s.field) } ?: -1
    return DraftShares(if (total > 0) strength.map { 0.1 + 0.62 * it / total } else base, lead)
}

/** `myFunction`, `Store::open`, `main.rs` oder `run()`: So schreibt man nur Code (wie im Web). */
fun looksLikeCode(query: String): Boolean = Regex("[a-z][A-Z]|_|\\(|::|^\\w+\\.\\w+$").containsMatchIn(query)

/** Der Suchbegriff für Code: ohne ein angehängtes `()`, mindestens zwei Zeichen. */
fun codeQuery(query: String): String? = query.trim().replace(Regex("\\(\\)?$"), "").takeIf { it.length in 2..100 }

/** Code zeigt sich, wenn die Eingabe danach aussieht, genau so heißt oder sonst nichts zu finden ist (wie im Web). */
fun showsCode(query: String, hits: List<CodeHit>, results: FieldSearch?): Boolean =
    hits.isNotEmpty() && (looksLikeCode(query) || results == null || results.groups.none { it.hits.isNotEmpty() } ||
        hits[0].label.equals(query, ignoreCase = true))

/**
 * Ziele je Feld in „Wohin mit …?“ auf der Bühne. Ohne [filter]: alle Themen und „nur in {Feld}“. Mit Filter: die
 * passenden Themen; passt nichts, bietet jedes Feld ein neues Thema mit dem Namen an. Das Thema [first] steht oben.
 */
fun pickAims(
    fields: List<Field>,
    filter: String,
    first: String?,
    only: (String) -> String,
    created: (String, String) -> String,
): List<List<Aim>> {
    val q = filter.trim()
    val found = matchingTopics(fields, q)
    val unknown = q.isNotEmpty() && found.all { it.isEmpty() }
    return fields.mapIndexed { i, f ->
        when {
            unknown -> listOf(Aim(Target(field = f.id, newTopic = q), created(q, f.name)))
            q.isEmpty() -> found[i].map { Aim(Target(topic = it.id), it.name) }.sortedBy { it.target.topic != first } + Aim(Target(field = f.id), only(f.name))
            else -> found[i].map { Aim(Target(topic = it.id), it.name) }.sortedBy { it.target.topic != first }
        }
    }
}

/** Das Ziel, in dem der Eintrag schon liegt: Thema gleich, oder nur das Feld, wenn er dort ohne Thema liegt. */
fun isCurrent(target: Target, placement: Placement?): Boolean = placement != null && when {
    target.topic != null -> target.topic == placement.topic?.id
    target.newTopic != null -> false
    else -> target.field == placement.field && placement.topic == null
}

/** Ein Tipp auf den Kopf eines Felds klappt es auf oder zu; die Auswahl bleibt davon unberührt. */
fun toggled(open: Set<String>, field: String): Set<String> = if (field in open) open - field else open + field
