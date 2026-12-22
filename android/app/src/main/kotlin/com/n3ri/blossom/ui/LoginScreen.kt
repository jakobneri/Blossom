package com.n3ri.blossom.ui

import androidx.compose.foundation.Image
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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.R
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.RoseBrush
import kotlinx.coroutines.launch

@Composable
fun LoginScreen(error: MutableState<String?>, busy: MutableState<Boolean>) {
    val ctx = LocalContext.current
    val c = ctx.container
    val scope = rememberCoroutineScope()
    var server by rememberSaveable { mutableStateOf(c.settings.server) }

    Column(
        Modifier.fillMaxSize().systemBarsPadding().imePadding().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Image(painterResource(R.drawable.logo), contentDescription = null, modifier = Modifier.size(140.dp))
        Spacer(Modifier.height(16.dp))
        Text(
            "Blossom",
            style = TextStyle(brush = RoseBrush, fontSize = 40.sp, fontWeight = FontWeight.Light, letterSpacing = 2.sp),
        )
        Text("Dein Gedächtnis", color = Muted)
        Spacer(Modifier.height(40.dp))
        OutlinedTextField(
            value = server,
            onValueChange = { server = it },
            label = { Text("Server") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(16.dp))
        Button(
            onClick = {
                error.value = null
                busy.value = true
                scope.launch {
                    runCatching { c.auth.startLogin(ctx, server) }
                        .onFailure { error.value = it.userMessage() }
                    busy.value = false
                }
            },
            enabled = !busy.value && server.isNotBlank(),
            modifier = Modifier.fillMaxWidth().height(52.dp),
        ) {
            if (busy.value) CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
            else Text("Mit Google anmelden")
        }
        if (BuildConfig.DEBUG) {
            TextButton(onClick = { c.openNeu(true) }) { Text(stringResource(R.string.neu_debug_open)) }
        }
        error.value?.let {
            Spacer(Modifier.height(16.dp))
            Text(it, color = MaterialTheme.colorScheme.error, textAlign = TextAlign.Center)
        }
    }
}
