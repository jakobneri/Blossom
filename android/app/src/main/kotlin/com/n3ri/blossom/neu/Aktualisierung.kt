package com.n3ri.blossom.neu

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.R
import com.n3ri.blossom.container
import com.n3ri.blossom.update.UpdateState
import kotlinx.coroutines.launch

/** Text zum Stand der Update-Prüfung. */
@Composable
internal fun updateLine(state: UpdateState): String = when (state) {
    UpdateState.Idle -> stringResource(R.string.neu_update_idle)
    UpdateState.Checking -> stringResource(R.string.neu_update_checking)
    UpdateState.UpToDate -> stringResource(R.string.neu_update_current)
    is UpdateState.Available -> stringResource(R.string.neu_update_available, state.release.version)
    is UpdateState.Downloading -> stringResource(R.string.neu_update_downloading, state.release.version, state.percent)
    is UpdateState.NeedsPermission -> stringResource(R.string.neu_update_permission)
    is UpdateState.Installing -> stringResource(R.string.neu_update_installing, state.release.version)
    is UpdateState.Error -> state.message
}

/** Beim Start nach der gewählten Häufigkeit prüfen; bei einer neuen Version ein Hinweis, auf Wunsch gleich installieren. */
@Composable
internal fun UpdateHinweis() {
    if (BuildConfig.DEBUG) return
    val context = LocalContext.current
    val c = context.container
    val paint = basePaint()
    val scope = rememberCoroutineScope()
    val state by c.updater.state.collectAsState()
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!c.updatePrefs.due()) return@LaunchedEffect
        c.updater.check()
        c.updatePrefs.markChecked()
        val found = c.updater.state.value as? UpdateState.Available ?: return@LaunchedEffect
        if (c.updatePrefs.autoInstall) c.updater.install(found.release) else shown = true
    }
    if (!shown) return
    // Der Hinweis gilt nur, solange es etwas zu tun gibt; der Stand danach steht in den Einstellungen.
    val release = (state as? UpdateState.Available)?.release ?: (state as? UpdateState.NeedsPermission)?.release ?: return
    Dialog(onDismissRequest = { shown = false }) {
        WithNeuText {
            Column(Modifier.fillMaxWidth().background(paint.ground, RoundedCornerShape(28.dp)).padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(R.string.neu_update_title), color = paint.ink, fontFamily = HeadingFamily, fontSize = 26.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.Bold)
                Text(stringResource(R.string.neu_update_hint, release.version, BuildConfig.VERSION_NAME), color = paint.ink, fontSize = 17.sp, lineHeight = 24.sp)
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (state is UpdateState.NeedsPermission) {
                        Knopf(stringResource(R.string.neu_update_allow), paint, primary = true) { context.startActivity(c.updater.permissionIntent()) }
                    } else {
                        Knopf(stringResource(R.string.neu_update_install), paint, primary = true) { scope.launch { c.updater.install(release) } }
                    }
                    Knopf(stringResource(R.string.neu_update_later), paint) { shown = false }
                }
            }
        }
    }
}

/** Die App-Version, Prüfen und Installieren, Häufigkeit und Selbst-Installieren in den Einstellungen. */
@Composable
internal fun AppUpdate(ground: Paint) {
    val context = LocalContext.current
    val c = context.container
    val scope = rememberCoroutineScope()
    val state by c.updater.state.collectAsState()
    var every by remember { mutableStateOf(c.updatePrefs.every) }
    var auto by remember { mutableStateOf(c.updatePrefs.autoInstall) }
    Column(Modifier.padding(bottom = 18.dp)) {
        SettingName(stringResource(R.string.neu_update_name), ground)
        Text(stringResource(R.string.neu_update_version, BuildConfig.VERSION_NAME), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp)
        Text(updateLine(state), Modifier.padding(top = 4.dp, bottom = 8.dp), color = ground.ink, fontSize = 17.sp, lineHeight = 24.sp)
        when (val u = state) {
            is UpdateState.Available -> Knopf(stringResource(R.string.neu_update_install), ground, primary = true) { scope.launch { c.updater.install(u.release) } }
            is UpdateState.NeedsPermission -> Knopf(stringResource(R.string.neu_update_allow), ground, primary = true) { context.startActivity(c.updater.permissionIntent()) }
            is UpdateState.Error -> Knopf(stringResource(R.string.neu_update_again), ground) { scope.launch { u.release?.let { c.updater.install(it) } ?: c.updater.check() } }
            UpdateState.Checking, is UpdateState.Downloading, is UpdateState.Installing -> Unit
            else -> Knopf(stringResource(R.string.neu_update_check), ground) { scope.launch { c.updater.check() } }
        }
        SettingName(stringResource(R.string.neu_update_every), ground)
        for (option in com.n3ri.blossom.update.UpdatePrefs.Every.entries) {
            Option(option.label, option == every, ground) { c.updatePrefs.every = option; every = option }
        }
        SettingName(stringResource(R.string.neu_update_auto), ground)
        Text(stringResource(R.string.neu_update_auto_hint), color = ground.ink.copy(alpha = 0.75f), fontSize = 15.sp, lineHeight = 20.sp)
        Option(stringResource(R.string.neu_set_on), auto, ground) { c.updatePrefs.autoInstall = true; auto = true }
        Option(stringResource(R.string.neu_set_off), !auto, ground) { c.updatePrefs.autoInstall = false; auto = false }
    }
}
