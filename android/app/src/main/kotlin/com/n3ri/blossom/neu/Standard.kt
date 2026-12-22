package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement

/** Standardwerte aus docs/neu/konfiguration.md, wie `DEFAULT_UI` im Web. Der Rest steht an den Datenklassen. */
val DEFAULT_UI = UiConfig(
    fields = listOf(
        FieldConfig("privat", "Privat", "#f7bccb", weightDay = 0.75, weightEvening = 0.9),
        FieldConfig("gaming", "Gaming", "#b79fff", weightDay = 0.65, weightEvening = 1.35),
        FieldConfig("netzwerk", "Netzwerk", "#1fa97c", weightDay = 0.95, weightEvening = 0.85),
        FieldConfig("projekte", "Projekte", "#ff5a36", weightDay = 1.1, weightEvening = 1.25),
        FieldConfig("arbeit", "Arbeit", "#b4c3d0", weightDay = 1.55, weightEvening = 0.65),
    ),
)

/** Liest `values.ui` aus der Antwort von `GET /settings`. Was fehlt oder nicht lesbar ist, kommt aus [DEFAULT_UI]. */
fun readUi(settings: JsonElement): UiConfig {
    val values = (settings as? JsonObject)?.get("values") as? JsonObject
    val ui = values?.get("ui") as? JsonObject ?: return DEFAULT_UI
    var tree = BlossomJson.encodeToJsonElement(DEFAULT_UI) as JsonObject
    // Bereich für Bereich, damit ein unlesbarer Wert nicht alle anderen mitreißt.
    for ((key, value) in ui) {
        val next = JsonObject(tree + (key to merge(tree[key], value)))
        if (runCatching { BlossomJson.decodeFromJsonElement<UiConfig>(next) }.isSuccess) tree = next
    }
    return BlossomJson.decodeFromJsonElement(tree)
}

private fun merge(base: JsonElement?, over: JsonElement): JsonElement = when {
    over is JsonNull && base != null -> base
    base is JsonObject && over is JsonObject -> JsonObject(base + over.mapValues { (key, value) -> merge(base[key], value) })
    else -> over
}
