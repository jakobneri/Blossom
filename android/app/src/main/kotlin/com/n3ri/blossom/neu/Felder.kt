package com.n3ri.blossom.neu

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.R
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

const val MAX_FIELDS = 12
const val RECOMMENDED_FIELDS = 8

/** Farben für neue Felder, in dieser Reihenfolge vergeben (wie im Web). */
val PALETTE = listOf("#b4c3d0", "#ff5a36", "#1fa97c", "#b79fff", "#f7bccb", "#ffc629", "#62b4ff", "#bfd941", "#d9c39b", "#53cbc8", "#cf8550", "#ff6fb0")

/** `id` aus dem Namen wie im Server: ä wird ae, Rest wird `-`, bei Gleichheit `-2`. */
fun makeId(name: String, taken: List<String>): String {
    val base = name.lowercase().replace("ä", "ae").replace("ö", "oe").replace("ü", "ue").replace("ß", "ss")
        .replace(Regex("[^a-z0-9]+"), "-").trim('-').take(28).ifEmpty { "feld" }
    var id = base
    var n = 2
    while (id in taken) id = "$base-${n++}"
    return id
}

fun newField(fields: List<FieldConfig>, name: String): FieldConfig {
    val used = fields.map { it.color.lowercase() }
    val color = PALETTE.firstOrNull { it !in used } ?: PALETTE[fields.size % PALETTE.size]
    return FieldConfig(makeId(name, fields.map { it.id }), name, color)
}

/** Die Liste für `ui.fields`, mit allen Schlüsseln; der Server ersetzt damit die ganze Liste. */
fun fieldsJson(fields: List<FieldConfig>): JsonElement = JsonArray(fields.map { f ->
    buildJsonObject {
        put("id", f.id)
        put("name", f.name)
        put("color", f.color)
        put("color_dark", f.colorDark)
        put("text", f.text)
        put("text_dark", f.textDark)
        put("weight_day", f.weightDay)
        put("weight_evening", f.weightEvening)
        if (f.auto) put("auto", true)
        if (f.lock) put("lock", true)
    }
})

/** Das Feld an [index] um [by] verschoben; außerhalb bleibt alles. */
fun <T> moved(list: List<T>, index: Int, by: Int): List<T> {
    val to = index + by
    if (index !in list.indices || to !in list.indices) return list
    return list.toMutableList().also { java.util.Collections.swap(it, index, to) }
}

private val WEIGHTS = listOf(0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0)

/** Anzahl, Namen, Farben, Reihenfolge und Gewichte der Felder (1 bis 12, empfohlen 8). */
@Composable
internal fun Felder(api: NeuApi, store: Vorrat, ui: UiConfig, ground: Paint) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var open by remember { mutableStateOf<String?>(null) }
    val fields = ui.fields

    fun act(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try {
                work()
            } catch (e: ApiError) {
                val blocked = e.body?.blockedBy
                error = if (e.status == 409 && blocked != null) resources.getString(R.string.neu_fields_not_empty, blocked.topics.toInt(), blocked.entries.toInt())
                else resources.failure(R.string.neu_set_action, e)
            } finally {
                store.stamp++
                busy = false
            }
        }
    }
    fun replace(list: List<FieldConfig>) = act { api.setSetting("ui.fields", fieldsJson(list)) }
    fun patch(id: String, key: String, value: JsonElement) = act { api.setSetting("ui.fields.$id.$key", value) }

    Page(ground, bar = if (fields.size < MAX_FIELDS) ({
        Knoepfe(cols = 1) {
            Rund(Icons.Filled.Add, stringResource(R.string.neu_fields_add), ground, primary = true) {
                val created = newField(fields, resources.getString(R.string.neu_fields_new_name, fields.size + 1))
                replace(fields + created)
                open = created.id
            }
        }
    }) else null) {
        Title(stringResource(R.string.neu_fields_title), ground)
        Text(stringResource(R.string.neu_fields_count, fields.size, MAX_FIELDS), color = ground.ink, fontSize = 17.sp)
        if (fields.size > RECOMMENDED_FIELDS) Text(stringResource(R.string.neu_fields_many, RECOMMENDED_FIELDS), color = ground.ink, fontSize = 15.sp)
        error?.let { Text(it, Modifier.padding(top = 6.dp), color = ground.ink, fontSize = 17.sp) }
        fields.forEachIndexed { i, f ->
            val own = Paint(colorOf(f.color, ground.ground), colorOf(if (f.text == "auto") "#0a0a0a" else f.text, ground.ink))
            Column(Modifier.padding(vertical = 4.dp)) {
                Line(f.name, own) { open = if (open == f.id) null else f.id }
                if (open == f.id) FieldEditor(f, i, fields.size, ground, ::patch, { replace(moved(fields, i, it)) }, { replace(fields.filter { x -> x.id != f.id }) })
            }
        }
        Text(stringResource(R.string.neu_fields_agents), Modifier.padding(top = 12.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
    }
}

private data class Quint(val label: Int, val typed: String, val current: String, val key: String, val change: (String) -> Unit)

@Composable
private fun FieldEditor(
    f: FieldConfig,
    index: Int,
    count: Int,
    ground: Paint,
    patch: (String, String, JsonElement) -> Unit,
    shift: (Int) -> Unit,
    remove: () -> Unit,
) {
    var name by remember(f.id, f.name) { mutableStateOf(f.name) }
    var color by remember(f.id, f.color) { mutableStateOf(f.color) }
    var dark by remember(f.id, f.colorDark) { mutableStateOf(f.colorDark) }
    var ink by remember(f.id, f.text) { mutableStateOf(f.text) }
    var inkDark by remember(f.id, f.textDark) { mutableStateOf(f.textDark) }
    val clean = name.trim()
    Column(Modifier.padding(start = 8.dp, bottom = 8.dp)) {
        TextInput(name, { name = it.take(14) }, stringResource(R.string.neu_fields_name), ground, bold = false, singleLine = true)
        if (clean.isNotEmpty() && clean != f.name) Knopf(stringResource(R.string.neu_set_apply), ground, primary = true) { patch(f.id, "name", JsonPrimitive(clean)) }
        SettingName(stringResource(R.string.neu_fields_color), ground)
        TextInput(color, { color = it }, stringResource(R.string.neu_fields_color), ground, bold = false, singleLine = true)
        validColor(color)?.takeIf { it != f.color.lowercase() }?.let { v -> Knopf(stringResource(R.string.neu_set_apply), ground, primary = true) { patch(f.id, "color", JsonPrimitive(v)) } }
        SettingName(stringResource(R.string.neu_fields_color_dark), ground)
        TextInput(dark, { dark = it }, stringResource(R.string.neu_fields_color_dark), ground, bold = false, singleLine = true)
        val darkValue = if (dark.trim().equals("auto", true)) "auto" else validColor(dark)
        if (darkValue != null && darkValue != f.colorDark.lowercase()) Knopf(stringResource(R.string.neu_set_apply), ground, primary = true) { patch(f.id, "color_dark", JsonPrimitive(darkValue)) }
        for ((label, typed, current, key, change) in listOf(
            Quint(R.string.neu_fields_text, ink, f.text, "text") { v: String -> ink = v },
            Quint(R.string.neu_fields_text_dark, inkDark, f.textDark, "text_dark") { v: String -> inkDark = v },
        )) {
            SettingName(stringResource(label), ground)
            TextInput(typed, change, stringResource(label), ground, bold = false, singleLine = true)
            val value = validColorOrAuto(typed)
            if (value != null && value != current.lowercase()) Knopf(stringResource(R.string.neu_set_apply), ground, primary = true) { patch(f.id, key, JsonPrimitive(value)) }
        }
        for ((key, label, current) in listOf(
            Triple("weight_day", R.string.neu_fields_weight_day, f.weightDay),
            Triple("weight_evening", R.string.neu_fields_weight_evening, f.weightEvening),
        )) {
            SettingName(stringResource(label), ground)
            for (w in WEIGHTS) Option(w.toString(), w == current, ground) { if (w != current) patch(f.id, key, JsonPrimitive(w)) }
        }
        Text(stringResource(R.string.neu_fields_weight_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        if (index > 0) Knopf(stringResource(R.string.neu_fields_up), ground) { shift(-1) }
        if (index < count - 1) Knopf(stringResource(R.string.neu_fields_down), ground) { shift(1) }
        if (count > 1) Knopf(stringResource(R.string.neu_fields_remove), ground, onClick = remove)
    }
}
