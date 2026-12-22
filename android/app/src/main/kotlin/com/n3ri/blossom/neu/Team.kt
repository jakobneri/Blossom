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

/** Name der Rolle in der Oberfläche. */
internal fun roleLabel(role: String): Int = when (role) {
    "guest" -> R.string.neu_role_guest
    "admin" -> R.string.neu_role_admin
    "owner" -> R.string.neu_role_owner
    else -> R.string.neu_role_member
}

/** Rollen, die sich vergeben lassen: Inhaber nur, wer selbst Inhaber ist. */
internal fun grantable(own: String): List<String> = ROLES.filter { it != "owner" || own == "owner" }

/** Grund für einen abgelehnten Mitglieder-Wunsch in Worten. */
internal fun memberReason(error: Throwable): Int? = when ((error as? ApiError)?.status) {
    404 -> R.string.neu_team_no_account
    409 -> R.string.neu_team_last_owner
    else -> null
}

/** Teams, Mitglieder und Rollen; Einladen per E-Mail für Administratoren und Inhaber. */
@Composable
internal fun Team(api: NeuApi, store: Vorrat, ground: Paint, paint: (String?) -> Paint) =
    Load(store, "workspaces", ground, { api.workspaces() }) { all ->
        val teams = all.filter { it.kind == "team" }
        Page(ground) {
            Title(stringResource(R.string.neu_team_title), ground)
            if (teams.isEmpty()) Text(stringResource(R.string.neu_team_only_you), color = ground.ink, fontSize = 17.sp)
            for (team in teams) TeamBlock(api, team, ground)
        }
    }

@Composable
private fun TeamBlock(api: NeuApi, team: WorkspaceInfo, ground: Paint) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val store = remember(team.id) { Vorrat() }
    var problem by remember { mutableStateOf<String?>(null) }
    var email by remember { mutableStateOf("") }
    var role by remember { mutableStateOf("member") }
    var open by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val manage = canManage(team.role)

    fun act(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        problem = null
        scope.launch {
            try {
                work()
            } catch (e: ApiError) {
                val reason = memberReason(e)
                problem = if (reason != null) resources.getString(R.string.neu_failed, resources.getString(R.string.neu_team_changing), resources.getString(reason))
                else resources.failure(R.string.neu_team_changing, e)
            } finally {
                // Auch nach einem Fehler neu laden: die Liste zeigt dann den Stand des Servers.
                store.stamp++
                busy = false
            }
        }
    }

    Column(Modifier.fillMaxWidth().padding(bottom = 20.dp)) {
        Text(team.name, color = ground.ink, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        Text(stringResource(R.string.neu_team_your_role, stringResource(roleLabel(team.role))), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp)
        problem?.let { Text(it, Modifier.padding(top = 6.dp), color = ground.ink, fontSize = 17.sp) }
        Load(store, "members:${team.id}", ground, { api.members(team.id) }, page = { it() }) { members ->
            for (m in members) {
                val editable = manage && m.role != "owner"
                val name = m.name ?: m.email
                val label = stringResource(R.string.neu_team_member, name, stringResource(roleLabel(m.role)))
                if (editable) Line(label, ground) { open = if (open == m.userId) null else m.userId } else Text(label, Modifier.padding(vertical = 10.dp), color = ground.ink, fontSize = 17.sp)
                if (open == m.userId) {
                    for (r in grantable(team.role)) Line(if (r == m.role) stringResource(R.string.neu_set_chosen, stringResource(roleLabel(r))) else stringResource(roleLabel(r)), ground) {
                        if (r != m.role) act { api.setMember(team.id, m.email, r) }
                    }
                    Line(stringResource(R.string.neu_team_remove), ground) { act { api.removeMember(team.id, m.userId) } }
                }
            }
        }
        if (manage) {
            TextInput(email, { email = it }, stringResource(R.string.neu_team_email), ground, bold = false, singleLine = true)
            val roles = grantable(team.role).filter { it != "owner" }
            Line(stringResource(R.string.neu_team_invite_role, stringResource(roleLabel(role))), ground) { role = roles[(roles.indexOf(role) + 1) % roles.size] }
            Line(stringResource(R.string.neu_team_invite), ground) {
                val address = email.trim()
                if (address.isNotEmpty()) act { api.setMember(team.id, address, role); email = "" }
            }
            Text(stringResource(R.string.neu_team_invite_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        }
    }
}
