package com.n3ri.blossom.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.R
import com.n3ri.blossom.container
import com.n3ri.blossom.neu.Bars
import com.n3ri.blossom.neu.Eingabe
import com.n3ri.blossom.neu.HeadingFamily
import com.n3ri.blossom.neu.Knopf
import com.n3ri.blossom.neu.WithNeuText
import com.n3ri.blossom.neu.basePaint
import kotlinx.coroutines.launch

/** Anmeldung im Design der neuen Oberfläche: Creme oder Schwarzbraun, Blüte, Heros, Knopf als Pille. */
@Composable
fun LoginScreen(error: MutableState<String?>, busy: MutableState<Boolean>) {
    val ctx = LocalContext.current
    val c = ctx.container
    val scope = rememberCoroutineScope()
    var server by rememberSaveable { mutableStateOf(c.settings.server) }
    val paint = basePaint()
    Bars(paint.ink)

    WithNeuText {
        Column(
            Modifier.fillMaxSize().background(paint.ground).systemBarsPadding().imePadding()
                .verticalScroll(rememberScrollState()).padding(32.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Image(painterResource(R.drawable.logo_bluete), contentDescription = null, modifier = Modifier.size(132.dp))
            Spacer(Modifier.height(20.dp))
            Text("Blossom", color = paint.ink, fontFamily = HeadingFamily, fontWeight = FontWeight.Bold, fontSize = 48.sp, letterSpacing = (-1.7).sp)
            Text("Dein Gedächtnis", color = paint.ink.copy(alpha = 0.75f), fontSize = 17.sp)
            Spacer(Modifier.height(40.dp))
            Eingabe(server, { server = it }, "Server", paint, keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri))
            Spacer(Modifier.height(4.dp))
            Knopf(
                if (busy.value) "Anmeldung läuft …" else "Mit Google anmelden",
                paint,
                primary = true,
                modifier = Modifier.fillMaxWidth().height(56.dp),
            ) {
                if (busy.value || server.isBlank()) return@Knopf
                error.value = null
                busy.value = true
                scope.launch {
                    runCatching { c.auth.startLogin(ctx, server) }
                        .onFailure { error.value = it.userMessage() }
                    busy.value = false
                }
            }
            if (BuildConfig.DEBUG) {
                Spacer(Modifier.height(12.dp))
                Knopf(stringResource(R.string.neu_debug_open), paint) { c.openNeu(true) }
            }
            error.value?.let {
                Spacer(Modifier.height(16.dp))
                Text(it, color = paint.ink, fontSize = 17.sp, textAlign = TextAlign.Center)
            }
        }
    }
}
