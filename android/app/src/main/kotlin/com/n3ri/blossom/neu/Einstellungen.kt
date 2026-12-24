package com.n3ri.blossom.neu

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.platform.LocalContext
import androidx.compose.runtime.produceState
import com.n3ri.blossom.data.ServerVersion
import com.n3ri.blossom.container
import com.n3ri.blossom.BuildConfig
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

/** Eine Einstellung mit festen Werten. [current] ist der Wert aus den Einstellungen. */
internal class Choice2(val key: String, val label: Int, val hint: Int?, val current: JsonElement, val options: List<Pair<JsonElement, Int>>)

/** Einstellungen, die am Handy Sinn ergeben und aus festen Werten bestehen. Weitere Bereiche folgen. */
internal fun settingsOf(ui: UiConfig): List<Choice2> {
    fun text(vararg pairs: Pair<String, Int>) = pairs.map { (value, label) -> JsonPrimitive(value) to label }
    return listOf(
        Choice2("ui.filing.mode", R.string.neu_set_filing, R.string.neu_set_filing_hint, JsonPrimitive(ui.filing.mode),
            text("auto" to R.string.neu_set_filing_auto, "unsure" to R.string.neu_set_filing_unsure, "ask" to R.string.neu_set_filing_ask)),
        Choice2("ui.filing.learn", R.string.neu_set_learn, R.string.neu_set_learn_hint, JsonPrimitive(ui.filing.learn),
            listOf(JsonPrimitive(true) to R.string.neu_set_on, JsonPrimitive(false) to R.string.neu_set_off)),
        Choice2("ui.time.dark", R.string.neu_set_light, R.string.neu_set_light_hint, JsonPrimitive(ui.time.dark),
            text("evening" to R.string.neu_set_light_evening, "system" to R.string.neu_set_light_system, "always" to R.string.neu_set_light_always, "never" to R.string.neu_set_light_never)),
        Choice2("ui.side", R.string.neu_set_side, R.string.neu_set_side_hint, JsonPrimitive(ui.side),
            text("right" to R.string.neu_set_right, "left" to R.string.neu_set_left)),
        Choice2("ui.motion.reduce", R.string.neu_set_reduce, null, JsonPrimitive(ui.motion.reduce),
            text("system" to R.string.neu_set_reduce_system, "on" to R.string.neu_set_yes, "off" to R.string.neu_set_no)),
        Choice2("ui.fonts.heading", R.string.neu_set_heading, R.string.neu_set_heading_hint, JsonPrimitive(ui.fonts.heading),
            text("heros" to R.string.neu_set_heading_heros, "atkinson" to R.string.neu_set_heading_atkinson)),
        Choice2("ui.motion.speed", R.string.neu_set_speed, R.string.neu_set_speed_hint, JsonPrimitive(ui.motion.speed),
            listOf(50, 75, 100, 150, 200).map { JsonPrimitive(it) to 0 }),
        Choice2("ui.fonts.size", R.string.neu_set_size, null, JsonPrimitive(ui.fonts.size),
            listOf(16, 18, 20, 22, 24).map { JsonPrimitive(it) to 0 }),
        Choice2("ui.colors.calm", R.string.neu_set_calm, R.string.neu_set_calm_hint, JsonPrimitive(ui.colors.calm),
            listOf(0, 25, 50, 75, 100).map { JsonPrimitive(it) to 0 }),
    )
}

/** Eine Kurve zum Auswählen: vier Zahlen wie bei `cubic-bezier`. */
internal class CurvePreset(val label: Int, val points: List<Float>)

internal val CURVES = listOf(
    CurvePreset(R.string.neu_curve_brake, listOf(0.25f, 1f, 0.5f, 1f)),
    CurvePreset(R.string.neu_curve_ease, listOf(0.45f, 0f, 0.55f, 1f)),
    CurvePreset(R.string.neu_curve_spring, listOf(0.34f, 1.56f, 0.64f, 1f)),
    CurvePreset(R.string.neu_curve_linear, listOf(0f, 0f, 1f, 1f)),
    CurvePreset(R.string.neu_curve_text, listOf(0.25f, 0.1f, 0.25f, 1f)),
)

/** Die Auswahl, die zu [curve] passt; `null` bei einem eigenen Wert aus dem Web. */
internal fun presetOf(curve: List<Float>): CurvePreset? =
    CURVES.firstOrNull { p -> p.points.size == curve.size && p.points.zip(curve).all { (a, b) -> kotlin.math.abs(a - b) < 0.001f } }

/** Eine Bewegung und ihre Kurve. [key] ist der Schlüssel in den Einstellungen. */
internal class CurveRow(val key: String, val label: Int, val current: List<Float>)

internal fun curvesOf(ui: UiConfig): List<CurveRow> = ui.motion.let { m ->
    listOf(
        CurveRow("ui.motion.open.curve", R.string.neu_curve_open, m.open.curve),
        CurveRow("ui.motion.close.curve", R.string.neu_curve_close, m.close.curve),
        CurveRow("ui.motion.search_morph.curve", R.string.neu_curve_search, m.searchMorph.curve),
        CurveRow("ui.motion.release.curve", R.string.neu_curve_release, m.release.curve),
        CurveRow("ui.motion.drag_follow.curve", R.string.neu_curve_drag, m.dragFollow.curve),
        CurveRow("ui.motion.grow.curve", R.string.neu_curve_grow, m.grow.curve),
        CurveRow("ui.motion.text.curve", R.string.neu_curve_fade, m.text.curve),
    )
}

/** Farbe oder `auto` (Schwarz oder Weiß nach Lesbarkeit); sonst `null`. */
internal fun validColorOrAuto(text: String): String? =
    if (text.trim().equals("auto", ignoreCase = true)) "auto" else validColor(text)

/** Eine Farbe als `#rrggbb`. [key] ist der Schlüssel in den Einstellungen. */
internal class ColorRow(val key: String, val label: Int, val current: String)

/** Farben, die am Handy wirken: Punkt, Leiste und Markierung für Neues, je hell und dunkel. */
internal fun colorsOf(ui: UiConfig): List<ColorRow> = listOf(
    ColorRow("ui.colors.dot", R.string.neu_set_color_dot, ui.colors.dot),
    ColorRow("ui.colors.dot_dark", R.string.neu_set_color_dot_dark, ui.colors.dotDark),
    ColorRow("ui.colors.new", R.string.neu_set_color_new, ui.colors.new),
    ColorRow("ui.colors.new_dark", R.string.neu_set_color_new_dark, ui.colors.newDark),
)

/** `#rrggbb`, Groß- und Kleinschreibung egal; andere Schreibweisen (etwa `oklch`) stellt das Web ein. */
internal fun validColor(text: String): String? = text.trim().takeIf { Regex("#[0-9a-fA-F]{6}").matches(it) }?.lowercase()

@Composable
private fun ColorSetting(row: ColorRow, ground: Paint, busy: Boolean, set: (String, JsonElement?) -> Unit) {
    var typed by remember(row.key, row.current) { mutableStateOf(row.current) }
    val valid = validColor(typed)
    Column(Modifier.padding(bottom = 18.dp)) {
        SettingName(stringResource(row.label), ground)
        TextInput(typed, { typed = it }, stringResource(row.label), ground, bold = false, singleLine = true)
        if (typed.isNotBlank() && valid == null) Text(stringResource(R.string.neu_set_color_invalid), color = ground.ink, fontSize = 15.sp)
        if (valid != null && valid != row.current.lowercase()) Knopf(stringResource(R.string.neu_set_apply), ground, primary = true) { if (!busy) set(row.key, JsonPrimitive(valid)) }
        Knopf(stringResource(R.string.neu_set_reset), ground) { if (!busy) set(row.key, null) }
    }
}

@Composable
private fun CurveSettings(ui: UiConfig, ground: Paint, busy: Boolean, set: (String, JsonElement?) -> Unit) {
    var shown by remember { mutableStateOf(false) }
    Column(Modifier.padding(bottom = 18.dp)) {
        SettingName(stringResource(R.string.neu_curves_title), ground)
        Text(stringResource(R.string.neu_curves_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        Box(Modifier.padding(top = 8.dp)) {
            Knopf(stringResource(if (shown) R.string.neu_curves_hide else R.string.neu_curves_show), ground) { shown = !shown }
        }
        if (shown) for (row in curvesOf(ui)) {
            val chosen = presetOf(row.current)
            Column(Modifier.padding(top = 12.dp)) {
                Text(stringResource(row.label), color = ground.ink, fontSize = 17.sp, fontWeight = FontWeight.Bold)
                for (preset in CURVES) Option(stringResource(preset.label), preset == chosen, ground) {
                    if (!busy && preset != chosen) set(row.key, JsonArray(preset.points.map { JsonPrimitive(it) }))
                }
                if (chosen == null) Option(stringResource(R.string.neu_curves_custom), true, ground) {}
            }
        }
    }
}

@Composable
internal fun Einstellungen(api: NeuApi, store: Vorrat, ui: UiConfig, ground: Paint, go: (Ziel) -> Unit = {}) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    fun store(key: String, value: JsonElement?) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try {
                api.setSetting(key, value)
                // Aussehen und Verhalten kommen aus den Einstellungen: neu laden.
                store.stamp++
            } catch (e: ApiError) {
                error = resources.failure(R.string.neu_set_action, e)
            } finally {
                busy = false
            }
        }
    }

    fun set(setting: Choice2, value: JsonElement) {
        if (value != setting.current) store(setting.key, value)
    }

    Page(ground, bar = {
        Knoepfe(cols = 4) {
            Knopf(stringResource(R.string.neu_fields_title), ground) { go(Ziel.Felder) }
            Knopf(stringResource(R.string.neu_agents_title), ground) { go(Ziel.Agenten) }
            Knopf(stringResource(R.string.neu_backup_title), ground) { go(Ziel.Sichern) }
            Knopf(stringResource(R.string.neu_team_title), ground) { go(Ziel.Team) }
        }
    }) {
        Title(stringResource(R.string.neu_settings_title), ground)
        if (!BuildConfig.DEBUG) {
            val appContext = LocalContext.current
            val oldServer by produceState<String?>(null) {
                value = appContext.container.api.serverVersion()?.takeIf { ServerVersion.isTooOld(it) }
            }
            oldServer?.let { Text(stringResource(R.string.neu_server_old, it, ServerVersion.MIN), Modifier.padding(bottom = 12.dp), color = ground.ink, fontSize = 17.sp, fontWeight = FontWeight.Bold) }
        }
        error?.let { Text(it, Modifier.padding(bottom = 8.dp), color = ground.ink, fontSize = 17.sp) }
        for (setting in settingsOf(ui)) {
            Column(Modifier.padding(bottom = 18.dp)) {
                SettingName(stringResource(setting.label), ground)
                setting.hint?.let { Text(stringResource(it), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp) }
                for ((value, label) in setting.options) {
                    val chosen = value == setting.current
                    val name = if (label == 0) (value as JsonPrimitive).content else stringResource(label)
                    Option(name, chosen, ground) { set(setting, value) }
                }
            }
        }
        for (row in colorsOf(ui)) ColorSetting(row, ground, busy, ::store)
        CurveSettings(ui, ground, busy, ::store)
        if (!BuildConfig.DEBUG) {
            AppUpdate(ground)
            Abmelden(ground)
        }
        LocalOldInterface.current?.let { old ->
            Column(Modifier.padding(bottom = 18.dp)) {
                SettingName(stringResource(R.string.neu_old_title), ground)
                Text(stringResource(R.string.neu_old_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
                Box(Modifier.padding(top = 8.dp)) { Knopf(stringResource(R.string.neu_old_open), ground, onClick = old) }
            }
        }
    }
}

/** Abmelden; wartet noch etwas auf das Hochladen, fragt es vorher nach. */
@Composable
private fun Abmelden(ground: Paint) {
    val context = LocalContext.current
    val container = context.container
    val scope = rememberCoroutineScope()
    var asking by remember { mutableStateOf<Int?>(null) }
    Column(Modifier.padding(bottom = 18.dp)) {
        SettingName(stringResource(R.string.neu_logout), ground)
        asking?.let { waiting ->
            Text(stringResource(R.string.neu_logout_ask, waiting), color = ground.ink, fontSize = 17.sp, modifier = Modifier.padding(bottom = 8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Knopf(stringResource(R.string.neu_logout), ground, primary = true) { scope.launch { container.auth.logout() } }
                Knopf(stringResource(R.string.neu_cancel_button), ground) { asking = null }
            }
        } ?: Box(Modifier.padding(top = 8.dp)) {
            Knopf(stringResource(R.string.neu_logout), ground) {
                scope.launch {
                    val waiting = Warteschlange.of(context).size() + container.outbox.dao.all().size
                    if (waiting > 0) asking = waiting else container.auth.logout()
                }
            }
        }
    }
}
