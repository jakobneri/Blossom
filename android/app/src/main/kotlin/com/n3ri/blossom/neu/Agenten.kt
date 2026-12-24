package com.n3ri.blossom.neu

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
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
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull

/**
 * Sichtbare Felder nach dem Umschalten von [fieldId]. [visible] `null` heißt: alle. Sind danach wieder alle
 * sichtbar, entfällt der Eintrag (`null`), weil ein fehlender Workspace für „alle“ steht.
 */
fun toggledFields(all: List<String>, visible: List<String>?, fieldId: String): List<String>? {
    val now = visible ?: all
    val next = if (fieldId in now) now.filter { it != fieldId } else all.filter { it in now || it == fieldId }
    return next.takeIf { it.size != all.size }
}

/** Rechte nach dem Umschalten der Sichtbarkeit von [fieldId] im [workspace]. */
fun withToggledField(rights: ClientRights, workspace: String, all: List<String>, fieldId: String): ClientRights {
    val next = toggledFields(all, rights.fields[workspace], fieldId)
    return rights.copy(fields = if (next == null) rights.fields - workspace else rights.fields + (workspace to next))
}

/** Minuten, Stunden oder Tage seit [lastSeen] (Millisekunden); `null`, wenn unbekannt. */
fun agoOf(lastSeen: Long?, now: Long): Pair<Char, Long>? {
    if (lastSeen == null) return null
    val minutes = maxOf(0L, (now - lastSeen) / 60_000)
    return when {
        minutes < 60 -> 'm' to minutes
        minutes < 24 * 60 -> 'h' to minutes / 60
        else -> 'd' to minutes / (24 * 60)
    }
}

/** Was jeder Agent darf, und die Vorlage für neue Agenten. Nur der Nutzer ändert Rechte. */
@Composable
internal fun Agenten(api: NeuApi, store: Vorrat, ui: UiConfig, ground: Paint) =
    Load(store, "agents", ground, { api.clients().filter { it.kind == "agent" } to api.workspaces().find { it.kind == "personal" }?.id }) { (agents, workspace) ->
        Page(ground) {
            Title(stringResource(R.string.neu_agents_title), ground)
            Text(stringResource(R.string.neu_agents_only_you), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
            Text(stringResource(R.string.neu_agents_open), Modifier.padding(bottom = 12.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
            if (agents.isEmpty()) Text(stringResource(R.string.neu_agents_none), color = ground.ink, fontSize = 17.sp)
            for (agent in agents) RightsBlock(api, store, ui, ground, workspace, agent.id, agent.name, agent.lastSeen?.jsonPrimitive?.longOrNull)
            RightsBlock(api, store, ui, ground, workspace, null, stringResource(R.string.neu_agents_default), null)
        }
    }

@Composable
private fun RightsBlock(api: NeuApi, store: Vorrat, ui: UiConfig, ground: Paint, workspace: String?, client: String?, title: String, lastSeen: Long?) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(bottom = 20.dp)) {
        Text(title, color = ground.ink, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        if (client == null) Text(stringResource(R.string.neu_agents_default_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        else agoOf(lastSeen, System.currentTimeMillis())?.let { (unit, n) ->
            val ago = stringResource(when (unit) { 'm' -> R.string.neu_ago_minutes; 'h' -> R.string.neu_ago_hours; else -> R.string.neu_ago_days }, n)
            Text(stringResource(R.string.neu_agents_last_seen, ago), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp)
        }
        error?.let { Text(it, Modifier.padding(top = 6.dp), color = ground.ink, fontSize = 17.sp) }
        Load(store, "rights:${client ?: "default"}", ground, { api.rights(client) }, page = { it() }) { rights ->
            fun save(next: ClientRights) {
                if (busy) return
                busy = true
                error = null
                scope.launch {
                    try {
                        api.putRights(client, next)
                    } catch (e: ApiError) {
                        error = resources.failure(R.string.neu_agents_saving, e)
                    } finally {
                        // Bei einem Fehler, auch 409, zeigt der nächste Stand den des Servers.
                        store.stamp++
                        busy = false
                    }
                }
            }
            SettingName(stringResource(R.string.neu_agents_may), ground)
            Option(stringResource(R.string.neu_agents_read), rights.read, ground) { save(rights.copy(read = !rights.read)) }
            Option(stringResource(R.string.neu_agents_save), rights.save, ground) { save(rights.copy(save = !rights.save)) }
            Option(stringResource(R.string.neu_agents_delete), rights.delete, ground) { save(rights.copy(delete = !rights.delete)) }
            Option(stringResource(R.string.neu_agents_settings), rights.settings, ground) { save(rights.copy(settings = !rights.settings)) }
            SettingName(stringResource(R.string.neu_agents_sees), ground)
            val all = ui.fields.map { it.id }
            val visible = workspace?.let { rights.fields[it] }
            if (workspace != null) for (f in ui.fields) {
                Option(f.name, visible == null || f.id in visible, ground) { save(withToggledField(rights, workspace, all, f.id)) }
            }
            Option(stringResource(R.string.neu_agents_unassigned), rights.unassigned, ground) { save(rights.copy(unassigned = !rights.unassigned)) }
            Text(stringResource(R.string.neu_agents_hint_fields), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        }
        if (client != null) TeamGrants(api, store, ground, client)
    }
}

/** In welchen Teams eine Agent-Verbindung arbeiten darf. Nur der Nutzer gibt frei. */
@Composable
private fun TeamGrants(api: NeuApi, store: Vorrat, ground: Paint, client: String) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    Load(store, "teams:$client", ground, { writableTeams(api.workspaces()).let { teams -> teams to api.clientWorkspaces(client) } }, page = { it() }) { (teams, granted) ->
        if (teams.isEmpty()) return@Load
        SettingName(stringResource(R.string.neu_agents_teams), ground)
        error?.let { Text(it, color = ground.ink, fontSize = 17.sp) }
        for (team in teams) {
            val label = if (team.agentWrite == "off") stringResource(R.string.neu_agents_team_readonly, team.name) else team.name
            Option(label, team.id in granted, ground) {
                if (busy) return@Option
                busy = true
                error = null
                scope.launch {
                    try {
                        api.putClientWorkspaces(client, toggledTeam(granted.filter { id -> teams.any { it.id == id } }, team.id))
                    } catch (e: ApiError) {
                        error = resources.failure(R.string.neu_agents_saving, e)
                    } finally {
                        store.stamp++
                        busy = false
                    }
                }
            }
        }
        Text(stringResource(R.string.neu_agents_teams_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
    }
}
