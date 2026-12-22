package com.n3ri.blossom.neu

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
import java.util.Calendar
import java.util.Date
import java.util.TimeZone
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive

private fun JsonObject.slot(): JsonObject? = this["backup"] as? JsonObject

/** Stand der Sicherung, Jetzt sichern und der Zeitplan. Drive, Passwort und Wiederherstellen bleiben im Web. */
@Composable
internal fun Sichern(api: NeuApi, store: Vorrat, ground: Paint) =
    Load(store, "backup", ground, { api.backup() to api.schedule() }) { (status, plan) ->
        val resources = LocalResources.current
        val scope = rememberCoroutineScope()
        var error by remember { mutableStateOf<String?>(null) }
        var busy by remember { mutableStateOf(false) }
        var typed by remember(plan) { mutableStateOf(plan.slot()?.get("minute")?.jsonPrimitive?.int?.let(::clockOf) ?: "04:00") }

        fun act(work: suspend () -> Unit) {
            if (busy) return
            busy = true
            error = null
            scope.launch {
                try {
                    work()
                } catch (e: ApiError) {
                    error = resources.failure(R.string.neu_backup_saving, e)
                } finally {
                    store.stamp++
                    busy = false
                }
            }
        }

        fun change(enabled: Boolean? = null, every: String? = null, weekday: Int? = null, minute: Int? = null) = act {
            val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000
            api.putSchedule(scheduleWith(plan, offset, enabled, every, weekday, minute))
        }

        val slot = plan.slot()
        val enabled = slot?.get("enabled")?.jsonPrimitive?.boolean == true
        val every = slot?.get("every")?.jsonPrimitive?.content ?: "daily"
        val weekday = slot?.get("weekday")?.jsonPrimitive?.int ?: 0
        val missing = listOfNotNull("restic".takeIf { !status.restic }, "rclone".takeIf { !status.rclone })
        val ready = status.driveConnected && status.passwordSet && missing.isEmpty()
        val day = remember { java.text.DateFormat.getDateTimeInstance(java.text.DateFormat.MEDIUM, java.text.DateFormat.SHORT) }
        fun at(ms: Long) = day.format(Date(ms))
        fun mark(on: Boolean, name: String) = if (on) resources.getString(R.string.neu_set_chosen, name) else name

        Page(ground) {
            Title(stringResource(R.string.neu_backup_title), ground)
            Text(
                when {
                    status.running -> stringResource(R.string.neu_backup_running)
                    status.last == null -> stringResource(R.string.neu_backup_never)
                    status.last.ok -> stringResource(R.string.neu_backup_ok, at(status.last.at))
                    status.last.reconnect -> stringResource(R.string.neu_backup_failed_access, at(status.last.at))
                    else -> stringResource(R.string.neu_backup_failed, at(status.last.at), status.last.message)
                },
                color = ground.ink, fontSize = 17.sp,
            )
            status.last?.takeIf { !it.ok && it.lastOkAt != null }?.let {
                Text(stringResource(R.string.neu_backup_last_ok, at(it.lastOkAt!!)), color = ground.ink, fontSize = 17.sp)
            }
            if (missing.isNotEmpty()) Text(stringResource(R.string.neu_backup_tools, missing.joinToString(", ")), color = ground.ink, fontSize = 17.sp)
            else if (!ready) Text(stringResource(R.string.neu_backup_not_ready), color = ground.ink, fontSize = 17.sp)
            error?.let { Text(it, Modifier.padding(top = 6.dp), color = ground.ink, fontSize = 17.sp) }
            if (!status.running && ready) Line(stringResource(R.string.neu_backup_now), ground) { act { api.runBackup() } }

            Text(stringResource(R.string.neu_backup_schedule), Modifier.padding(top = 18.dp), color = ground.ink, fontSize = 15.sp, fontWeight = FontWeight.Bold)
            Text(stringResource(R.string.neu_backup_schedule_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
            Line(mark(!enabled, stringResource(R.string.neu_set_off)), ground) { change(enabled = false) }
            Line(mark(enabled && every == "daily", stringResource(R.string.neu_backup_daily)), ground) { change(enabled = true, every = "daily") }
            Line(mark(enabled && every == "weekly", stringResource(R.string.neu_backup_weekly)), ground) { change(enabled = true, every = "weekly") }
            if (enabled) {
                TextInput(typed, { typed = it }, stringResource(R.string.neu_backup_time), ground, bold = false, singleLine = true)
                val minute = parseClock(typed)
                if (minute == null) Text(stringResource(R.string.neu_backup_time_invalid), color = ground.ink, fontSize = 15.sp)
                else if (minute != slot?.get("minute")?.jsonPrimitive?.int) Line(stringResource(R.string.neu_set_apply), ground) { change(minute = minute) }
                if (every == "weekly") {
                    val names = remember { (0..6).map { d -> Calendar.getInstance().apply { set(2026, Calendar.JANUARY, 5 + d) }.getDisplayName(Calendar.DAY_OF_WEEK, Calendar.LONG, java.util.Locale.getDefault()) ?: "" } }
                    names.forEachIndexed { d, name -> Line(mark(d == weekday, name), ground) { change(weekday = d) } }
                }
            }
            Text(stringResource(R.string.neu_backup_web), Modifier.padding(top = 18.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        }
    }
