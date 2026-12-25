package com.n3ri.blossom.neu

/** Ziele der neuen Oberfläche, siehe docs/neu/android.md. [key] übersteht Drehen und Neustart. */
sealed interface Ziel {
    val key: String

    data object Start : Ziel { override val key = "start" }
    data class Feld(val id: String) : Ziel { override val key = "feld:$id" }
    data class Eintrag(val kind: EntryKind, val id: String) : Ziel { override val key = "eintrag:${kind.name}:$id" }
    data object Leiste : Ziel { override val key = "leiste" }
    data object NichtZugeordnet : Ziel { override val key = "nicht-zugeordnet" }
    data object Einstellungen : Ziel { override val key = "einstellungen" }
    data object Papierkorb : Ziel { override val key = "papierkorb" }
    data object Agenten : Ziel { override val key = "agenten" }
    data object Sichern : Ziel { override val key = "sichern" }
    data object Felder : Ziel { override val key = "felder" }
    /** Threads des Teams; mit [Thread] einer davon. */
    data object Threads : Ziel { override val key = "threads" }
    data class Thread(val id: String) : Ziel { override val key = "thread:$id" }
    data object Team : Ziel { override val key = "team" }
    /** Wahl zwischen „Persönlich“ und den Teams. */
    data object Bereiche : Ziel { override val key = "bereiche" }
    /** Treffer aus den Code-Graphen für [query]. */
    data class Code(val query: String) : Ziel { override val key = "code:$query" }
    /** Die Abläufe im Code; mit [id] ein einzelner Ablauf. */
    data class Wege(val id: String? = null) : Ziel { override val key = if (id == null) "wege" else "wege:$id" }
    /** „Wohin mit …?“ für einen Text oder Einträge; der Zustand liegt in der Oberfläche und übersteht keinen Neustart. */
    data object Wohin : Ziel { override val key = "wohin" }

    companion object {
        fun parse(key: String): Ziel? {
            val parts = key.split(":", limit = 3)
            return when (parts[0]) {
                "start" -> Start
                "feld" -> parts.getOrNull(1)?.let(::Feld)
                "eintrag" -> EntryKind.entries.find { it.name == parts.getOrNull(1) }?.let { kind -> parts.getOrNull(2)?.let { Eintrag(kind, it) } }
                "leiste" -> Leiste
                "nicht-zugeordnet" -> NichtZugeordnet
                "einstellungen" -> Einstellungen
                "papierkorb" -> Papierkorb
                "wohin" -> Wohin
                "team" -> Team
                "threads" -> Threads
                "thread" -> parts.getOrNull(1)?.let(::Thread)
                "bereiche" -> Bereiche
                "felder" -> Felder
                "sichern" -> Sichern
                "agenten" -> Agenten
                "wege" -> Wege(parts.getOrNull(1))
                "code" -> key.substringAfter(':').takeIf { it.isNotBlank() }?.let(::Code)
                else -> null
            }
        }

        /** Gespeicherter Stapel. Unbekannte Ziele fallen weg, unten liegt immer der Start. */
        fun restore(keys: List<String>): List<Ziel> = listOf(Start) + keys.mapNotNull(::parse).filter { it != Start && it != Wohin }
    }
}

/** Stapel nach [target]. Ein Eintrag und die Leiste führen zurück, wo man herkam, alles andere zum Start. */
fun open(stack: List<Ziel>, target: Ziel): List<Ziel> = when (target) {
    stack.last() -> stack
    is Ziel.Eintrag, Ziel.Leiste, Ziel.Wohin, is Ziel.Thread -> stack + target
    is Ziel.Wege -> if (target.id != null) stack + target else listOf(Ziel.Start, target)
    Ziel.Start -> listOf(Ziel.Start)
    else -> listOf(Ziel.Start, target)
}

/** Einen Schritt zurück. `null` heißt: aus der App. */
fun back(stack: List<Ziel>): List<Ziel>? = if (stack.size > 1) stack.dropLast(1) else null
