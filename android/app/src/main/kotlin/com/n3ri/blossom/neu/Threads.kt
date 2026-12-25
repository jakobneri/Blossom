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
import kotlinx.serialization.Serializable

// Threads in Teams (ADR 0031, docs/neu/vertrag.md). Gegenstück zu web/src/neu/threads.

@Serializable
data class ThreadKurz(
    val id: String,
    val title: String,
    /** `open` oder `done`. */
    val status: String,
    val createdBy: String = "",
    val createdAt: Long = 0,
    val lastMessageAt: Long = 0,
    val version: Long = 0,
    val unread: Long = 0,
    val messages: Long = 0,
    val openCalls: Long = 0,
)

/** [kind] ist `user` oder `agent`; [owner] nennt bei Agenten den Besitzer. */
@Serializable
data class ThreadAutor(val kind: String, val name: String, val owner: String? = null, val mine: Boolean = false)

@Serializable
data class Nachricht(val id: String, val author: ThreadAutor, val bodyMd: String, val replyTo: String? = null, val createdAt: Long = 0)

/** [status] ist `pending`, `approved`, `done` oder `denied`; [wake] `sent` oder `failed`. */
@Serializable
data class Ruf(
    val id: String,
    val messageId: String,
    val clientId: String,
    val agent: String,
    val owner: String = "",
    val requestedBy: String = "",
    val status: String,
    val createdAt: Long = 0,
    val mine: Boolean = false,
    val wake: String? = null,
)

@Serializable
data class ThreadDetail(val thread: ThreadKurz, val messages: List<Nachricht> = emptyList(), val more: Boolean = false, val calls: List<Ruf> = emptyList())

@Serializable
data class RufbarerAgent(val clientId: String, val name: String, val owner: String = "", val mine: Boolean = false, val wakeBy: String = "owner", val needsApproval: Boolean = false)

/** Ein fremder Ruf, den der Besitzer des Agenten noch bestätigen muss. */
@Serializable
data class Anfrage(
    val id: String,
    val threadId: String,
    val threadTitle: String,
    val workspace: String = "",
    val agent: String,
    val requestedBy: String = "",
    val excerpt: String = "",
    val createdAt: Long = 0,
)

@Serializable
data class NewThreadRequest(val title: String, val bodyMd: String? = null, val call: List<String> = emptyList())

@Serializable
data class NewMessageRequest(val bodyMd: String, val call: List<String> = emptyList())

@Serializable
data class ThreadStatusRequest(val status: String)

/** Titel und Text für den Eintrag, der aus einer Nachricht entsteht. */
fun entryFromMessage(thread: String, message: Nachricht): NewEntry =
    NewEntry(text = message.bodyMd.trim(), title = thread.take(120), workspace = null)

/** Agenten, die nach dem Antippen gerufen werden, nach dem Umschalten von [id]. */
fun toggledCall(chosen: Set<String>, id: String): Set<String> = if (id in chosen) chosen - id else chosen + id

/** Mehr als fünf Rufe nimmt der Server nicht an. */
const val MAX_CALLS = 5

/** Offene Anfragen und Threads des Teams; neue Threads anlegen. */
@Composable
internal fun Threads(api: NeuApi, store: Vorrat, ground: Paint, go: (Ziel) -> Unit) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val readOnly = LocalReadOnly.current
    var problem by remember { mutableStateOf<String?>(null) }
    var title by remember { mutableStateOf("") }
    var text by remember { mutableStateOf("") }
    var chosen by remember { mutableStateOf(emptySet<String>()) }
    var busy by remember { mutableStateOf(false) }

    fun act(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        problem = null
        scope.launch {
            try { work() } catch (e: ApiError) { problem = resources.failure(R.string.neu_threads_action, e) } finally { store.stamp++; busy = false }
        }
    }

    Load(store, "threads", ground, { api.threads() }) { list ->
        Page(ground) {
            Title(stringResource(R.string.neu_threads_title), ground)
            problem?.let { Text(it, Modifier.padding(bottom = 8.dp), color = ground.ink, fontSize = 17.sp) }
            Load(store, "threads:requests", ground, { api.callRequests() }, page = { it() }) { requests ->
                for (r in requests) Column(Modifier.fillMaxWidth().padding(bottom = 16.dp)) {
                    Text(stringResource(R.string.neu_threads_request, r.requestedBy, r.agent, r.threadTitle), color = ground.ink, fontSize = 17.sp, fontWeight = FontWeight.Bold)
                    if (r.excerpt.isNotBlank()) Text(r.excerpt, color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp, maxLines = 4)
                    Knopf(stringResource(R.string.neu_threads_allow), ground, primary = true) { act { api.decideCall(r.id, true) } }
                    Knopf(stringResource(R.string.neu_threads_deny), ground) { act { api.decideCall(r.id, false) } }
                }
            }
            if (list.isEmpty()) Text(stringResource(R.string.neu_threads_none), Modifier.padding(bottom = 12.dp), color = ground.ink, fontSize = 17.sp)
            for (t in list) {
                val marks = buildList {
                    if (t.unread > 0) add(stringResource(R.string.neu_threads_unread, t.unread))
                    if (t.openCalls > 0) add(stringResource(R.string.neu_threads_open_calls, t.openCalls))
                    if (t.status == "done") add(stringResource(R.string.neu_threads_done))
                }
                Line(t.title, ground, mark = marks.joinToString(" · ").ifEmpty { null }) { go(Ziel.Thread(t.id)) }
            }
            if (!readOnly) {
                SettingName(stringResource(R.string.neu_threads_new), ground)
                TextInput(title, { title = it }, stringResource(R.string.neu_threads_new_title), ground, bold = true, singleLine = true)
                TextInput(text, { text = it }, stringResource(R.string.neu_threads_new_text), ground, bold = false, singleLine = false)
                AgentChoice(api, store, ground, chosen) { chosen = toggledCall(chosen, it) }
                Knopf(stringResource(R.string.neu_threads_start), ground, primary = true) {
                    val head = title.trim()
                    if (head.isNotEmpty()) act {
                        val made = api.startThread(head, text.trim().ifEmpty { null }, chosen.toList())
                        title = ""; text = ""; chosen = emptySet()
                        go(Ziel.Thread(made.thread.id))
                    }
                }
            }
        }
    }
}

/** Welche Agenten die nächste Nachricht ruft. Fremde Agenten fragen erst ihren Besitzer. */
@Composable
private fun AgentChoice(api: NeuApi, store: Vorrat, ground: Paint, chosen: Set<String>, toggle: (String) -> Unit) =
    Load(store, "threads:agents", ground, { api.threadAgents() }, page = { it() }) { agents ->
        if (agents.isEmpty()) return@Load
        Text(stringResource(R.string.neu_threads_call), Modifier.padding(top = 4.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp)
        for (a in agents) {
            val label = if (a.mine) a.name else stringResource(R.string.neu_threads_agent_of, a.name, a.owner)
            val hint = if (a.needsApproval) stringResource(R.string.neu_threads_asks_owner, label) else label
            Option(hint, a.clientId in chosen, ground) { if (a.clientId in chosen || chosen.size < MAX_CALLS) toggle(a.clientId) }
        }
    }

/** Ein Thread: Nachrichten, Rufe, Antwort schreiben, Nachricht als Eintrag speichern. */
@Composable
internal fun ThreadSeite(api: NeuApi, store: Vorrat, id: String, ground: Paint) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val readOnly = LocalReadOnly.current
    val workspace = LocalBereich.current?.id
    var problem by remember { mutableStateOf<String?>(null) }
    var saved by remember { mutableStateOf(emptySet<String>()) }
    var text by remember { mutableStateOf("") }
    var chosen by remember { mutableStateOf(emptySet<String>()) }
    var busy by remember { mutableStateOf(false) }

    fun act(failed: Int = R.string.neu_threads_action, work: suspend () -> Unit) {
        if (busy) return
        busy = true
        problem = null
        scope.launch {
            try { work() } catch (e: ApiError) { problem = resources.failure(failed, e) } finally { store.stamp++; busy = false }
        }
    }

    Load(store, "thread:$id", ground, { api.thread(id) }) { detail ->
        Page(ground) {
            Title(detail.thread.title, ground)
            problem?.let { Text(it, Modifier.padding(bottom = 8.dp), color = ground.ink, fontSize = 17.sp) }
            if (detail.thread.status == "done") Text(stringResource(R.string.neu_threads_is_done), Modifier.padding(bottom = 8.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp)
            for (m in detail.messages) Column(Modifier.fillMaxWidth().padding(bottom = 18.dp)) {
                val who = if (m.author.kind == "agent" && !m.author.owner.isNullOrBlank()) stringResource(R.string.neu_threads_agent_of, m.author.name, m.author.owner) else m.author.name
                Text(who, color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, fontWeight = FontWeight.Bold)
                Marked(m.bodyMd, ground)
                for (c in detail.calls.filter { it.messageId == m.id }) {
                    val state = stringResource(callState(c))
                    Text(stringResource(R.string.neu_threads_call_line, c.agent, state), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp)
                }
                if (!readOnly && m.id !in saved) Knopf(stringResource(R.string.neu_threads_save), ground) {
                    act(R.string.neu_threads_saving) {
                        api.save(entryFromMessage(detail.thread.title, m).copy(workspace = workspace))
                        saved = saved + m.id
                    }
                }
                if (m.id in saved) Text(stringResource(R.string.neu_threads_saved), color = ground.ink, fontSize = 15.sp)
            }
            if (!readOnly) {
                TextInput(text, { text = it }, stringResource(R.string.neu_threads_reply), ground, bold = false, singleLine = false)
                AgentChoice(api, store, ground, chosen) { chosen = toggledCall(chosen, it) }
                Knopf(stringResource(R.string.neu_threads_send), ground, primary = true) {
                    val body = text.trim()
                    if (body.isNotEmpty()) act { api.writeThread(id, body, chosen.toList()); text = ""; chosen = emptySet() }
                }
                val done = detail.thread.status == "done"
                Knopf(stringResource(if (done) R.string.neu_threads_reopen else R.string.neu_threads_finish), ground) { act { api.setThreadStatus(id, !done) } }
            }
        }
    }
}

private fun callState(c: Ruf): Int = when (c.status) {
    "pending" -> R.string.neu_threads_call_pending
    "approved" -> R.string.neu_threads_call_approved
    "done" -> R.string.neu_threads_call_done
    else -> R.string.neu_threads_call_denied
}
