package com.n3ri.blossom.neu

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.n3ri.blossom.data.BlossomJson
import kotlinx.serialization.builtins.ListSerializer

/** Gäste lesen nur. Ist der Workspace unbekannt, gilt vorsichtshalber „nur lesen“. */
fun isReadOnly(current: String?, known: List<WorkspaceInfo>): Boolean =
    current != null && (known.find { it.id == current }?.role ?: "guest") == "guest"

/** Der Workspace, in dem die Oberfläche gerade arbeitet: `null` ist der persönliche, sonst die ID eines Teams. */
class Bereich(private val read: (String) -> String?, private val write: (String, String?) -> Unit) {
    var current by mutableStateOf(read(CURRENT))
        private set

    /** Die Workspaces beim letzten erfolgreichen Laden. Sie liegen auch ohne Netz vor, damit Name und Rolle stimmen. */
    var known by mutableStateOf(decode(read(KNOWN)))
        private set

    val info: WorkspaceInfo? get() = known.find { it.id == current }

    val readOnly: Boolean get() = isReadOnly(current, known)

    /** Name zur Anzeige; ohne Wissen über das Team wenigstens ein Platzhalter. */
    fun name(personal: String): String? = if (current == null) personal else info?.name

    fun choose(id: String?) {
        current = id
        write(CURRENT, id)
    }

    /** Merkt die Liste. Gibt es das gewählte Team nicht mehr (ausgetreten, entfernt), geht es zurück zu „Persönlich“. */
    fun learn(list: List<WorkspaceInfo>) {
        known = list
        write(KNOWN, BlossomJson.encodeToString(ListSerializer(WorkspaceInfo.serializer()), list))
        if (current != null && list.none { it.id == current }) choose(null)
    }

    private fun decode(text: String?): List<WorkspaceInfo> =
        text?.let { runCatching { BlossomJson.decodeFromString(ListSerializer(WorkspaceInfo.serializer()), it) }.getOrNull() }.orEmpty()

    private companion object {
        const val CURRENT = "neu_workspace"
        const val KNOWN = "neu_workspaces"
    }
}

/** Was die Anzeige oben links sagt: wo man arbeitet und ob man dort nur lesen darf. */
internal class BereichZeile(val id: String?, val name: String, val team: Boolean, val readOnly: Boolean, val open: () -> Unit)

internal val LocalBereich = staticCompositionLocalOf<BereichZeile?> { null }

/** Gäste lesen nur: Wo das gilt, fehlen Speichern, Ändern, Verschieben, Löschen und Sperren. */
internal val LocalReadOnly = staticCompositionLocalOf { false }

/** Höhe, die die Anzeige oben beansprucht. */
internal const val BANNER_DP = 40.0

/**
 * Immer sichtbar: im Team gefüllt, in „Persönlich“ nur mit Rand, bei Gästen mit „nur lesen“. Antippen öffnet die Wahl.
 */
@Composable
internal fun BereichBanner(area: BereichZeile, ink: Color, ground: Color, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(50)
    val label = if (area.readOnly) androidx.compose.ui.res.stringResource(com.n3ri.blossom.R.string.neu_area_read_only, area.name) else area.name
    val description = androidx.compose.ui.res.stringResource(com.n3ri.blossom.R.string.neu_area_change, label)
    Row(
        modifier.heightIn(min = 32.dp)
            .background(if (area.team) ink else Color.Transparent, shape)
            .border(BorderStroke(2.dp, ink), shape)
            .clickable(role = Role.Button, onClick = area.open)
            .semantics { contentDescription = description }
            .padding(horizontal = 14.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label + " ▾", color = if (area.team) ground else ink, fontSize = 15.sp, fontWeight = FontWeight.Bold, maxLines = 1)
    }
}
