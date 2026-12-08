package com.n3ri.blossom.data

import androidx.compose.ui.graphics.Color
import com.n3ri.blossom.ui.theme.UiColors
import com.n3ri.blossom.ui.theme.parseHexColor
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/**
 * Einstellungs-Datei des Nutzers (`GET /settings`, ADR 0012). Die App übernimmt `ui.colors.*`
 * für ihre nativen Screens; Graph und Statistik folgen über die WebView der Webapp.
 * Die letzte Antwort liegt im Cache, damit die Farben schon beim Start stimmen.
 */
class UserSettings(private val settings: Settings, private val api: BlossomApi) {
    init {
        settings.getString(CACHE_KEY)?.let { UiColors.overrides = runCatching { uiColors(it) }.getOrDefault(emptyMap()) }
    }

    /** Beim Start und bei Rückkehr in die App; Fehler (offline, alter Server) ignorieren. */
    suspend fun refresh() {
        val json = runCatching { api.settingsJson() }.getOrNull() ?: return
        val colors = runCatching { uiColors(json) }.getOrNull() ?: return
        settings.putString(CACHE_KEY, json)
        if (colors != UiColors.overrides) UiColors.overrides = colors
    }

    fun clear() {
        settings.putString(CACHE_KEY, null)
        UiColors.overrides = emptyMap()
    }

    companion object {
        private const val CACHE_KEY = "user_settings_json"

        /** Nur ausdrücklich gesetzte `ui.colors.*` (Liste `changed`), Werte aus `values`. */
        fun uiColors(json: String): Map<String, Color> {
            val root = Json.parseToJsonElement(json) as JsonObject
            val changed = (root["changed"] as? JsonArray).orEmpty()
                .mapNotNull { (it as? JsonPrimitive)?.contentOrNull }
                .filter { it.startsWith("ui.colors.") }
            val colors = ((root["values"] as? JsonObject)?.get("ui") as? JsonObject)?.get("colors") as? JsonObject
                ?: return emptyMap()
            return changed.mapNotNull { key ->
                val hex = (colors[key.removePrefix("ui.colors.")] as? JsonPrimitive)?.contentOrNull
                hex?.let(::parseHexColor)?.let { key to it }
            }.toMap()
        }
    }
}
