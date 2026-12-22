package com.n3ri.blossom.neu

import java.io.File
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNamingStrategy
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.double
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Die Beispiele aus docs/neu/beispiele müssen ohne Verlust durch die Datenklassen laufen. */
@OptIn(ExperimentalSerializationApi::class)
class VertragTest {
    /** Wie `BlossomJson`, nur streng: unbekannte Schlüssel fallen auf. */
    private val json = Json {
        explicitNulls = false
        encodeDefaults = true
        namingStrategy = JsonNamingStrategy.SnakeCase
    }
    private val folder = File("../../docs/neu/beispiele")

    private fun example(name: String) = File(folder, "$name.json").readText()

    /** Alles aus [raw] steht noch in [back]. Dort dürfen Standardwerte dazukommen, 1 und 1.0 sind gleich. */
    private fun assertKept(path: String, raw: JsonElement, back: JsonElement?) {
        when (raw) {
            is JsonNull -> assertTrue(path, back == null || back is JsonNull)
            is JsonObject -> raw.forEach { (key, value) -> assertKept("$path.$key", value, (back as? JsonObject)?.get(key)) }
            is JsonArray -> {
                val list = back as? JsonArray ?: JsonArray(emptyList())
                assertEquals("$path: length", raw.size, list.size)
                raw.forEachIndexed { i, value -> assertKept("$path[$i]", value, list[i]) }
            }
            is JsonPrimitive -> {
                val number = raw.takeUnless { it.isString }?.doubleOrNull
                if (number != null) assertEquals(path, number, (back as JsonPrimitive).double, 1e-9)
                else assertEquals(path, raw, back)
            }
        }
    }

    private fun <T> roundTrip(name: String, type: KSerializer<T>) {
        val raw = example(name)
        assertKept(name, json.parseToJsonElement(raw), json.encodeToJsonElement(type, json.decodeFromString(type, raw)))
    }

    @Test
    fun examplesSurviveTheDataClasses() {
        val types = mapOf(
            "fields" to FieldsResponse.serializer(),
            "entries" to EntryPage.serializer(),
            "entries-unassigned" to EntryPage.serializer(),
            "entry" to EntryDetail.serializer(),
            "entry-new" to NewEntry.serializer(),
            "entry-saved" to SavedEntry.serializer(),
            "entries-read" to ReadRequest.serializer(),
            "suggest" to SuggestResponse.serializer(),
            "assign-request" to AssignRequest.serializer(),
            "assign-response" to AssignResponse.serializer(),
            "search" to FieldSearch.serializer(),
            "topic" to Topic.serializer(),
            "rule-saved" to SavedRule.serializer(),
            "rules" to RulePage.serializer(),
            "client-rights" to ClientRights.serializer(),
            "client-rights-default" to ClientRights.serializer(),
            "client-rights-put" to ClientRights.serializer(),
            "settings-history" to SettingsHistoryPage.serializer(),
            "server-config" to ServerConfigResponse.serializer(),
            "server-config-patch" to ServerConfigPatch.serializer(),
            "fonts" to FontPage.serializer(),
            "code-symbol" to CodeSymbolHit.serializer(),
            "unlock" to UnlockRequest.serializer(),
            "lock-many" to UnlockManyRequest.serializer(),
            "error-locked" to ApiErrorBody.serializer(),
            "error-right-missing" to ApiErrorBody.serializer(),
            "error-too-large" to ApiErrorBody.serializer(),
            "error-undo-conflict" to ApiErrorBody.serializer(),
            "error-unsupported-type" to ApiErrorBody.serializer(),
            "error-ambiguous" to ApiErrorBody.serializer(),
            "error-conflicts" to ApiErrorBody.serializer(),
            "error-topic-exists" to ApiErrorBody.serializer(),
            "error-field-not-empty" to ApiErrorBody.serializer(),
        )
        types.forEach { (name, type) -> roundTrip(name, type) }
        // Neue Beispiele fallen auf, bis sie hier stehen.
        val files = folder.listFiles().orEmpty().map { it.nameWithoutExtension }.toSet()
        assertEquals(types.keys + "settings", files)
    }

    @Test
    fun settingsMatchTheDefaults() {
        val values = json.parseToJsonElement(example("settings")).jsonObject.getValue("values").jsonObject
        val ui = json.decodeFromJsonElement(UiConfig.serializer(), values.getValue("ui"))
        assertEquals(UiConfig(neuEnabled = true, fields = ui.fields), ui)
    }

    @Test
    fun removingATargetIsSentAsNull() {
        val request = AssignRequest(listOf(AssignItem(EntryKind.Note, "x", 2, JsonNull)))
        val sent = json.encodeToString(AssignRequest.serializer(), request)
        assertTrue(sent, sent.contains("\"target\":null"))
    }
}
