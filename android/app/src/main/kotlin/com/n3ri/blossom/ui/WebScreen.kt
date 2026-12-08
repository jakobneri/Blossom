package com.n3ri.blossom.ui

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.net.toUri
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Night
import kotlinx.coroutines.launch

/**
 * Seite der Webapp im Einbettungsmodus (ADR 0007): Graph oder Statistik. Die Webapp holt
 * das Token über `window.BlossomApp`; geladen werden nur Seiten des eigenen Servers.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebScreen(title: String, page: String, nav: Nav) {
    val ctx = LocalContext.current
    val c = ctx.container
    val scope = rememberCoroutineScope()
    var ready by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var knowledgeId by remember { mutableStateOf<String?>(null) }
    val server = c.settings.server
    val origin = remember(server) { server.toUri().let { "${it.scheme}://${it.authority}" } }

    // Frisches Token holen, bevor die Seite lädt.
    LaunchedEffect(page) {
        runCatching { c.auth.accessToken() }
            .onSuccess { if (it != null) ready = true else error = "Bitte neu anmelden" }
            .onFailure { error = it.userMessage() }
    }

    val webView = remember {
        WebView(ctx).apply {
            setBackgroundColor(Night.toArgb())
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.allowFileAccess = false
            settings.allowContentAccess = false
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    val u = request.url
                    if ("${u.scheme}://${u.authority}" == origin) return false
                    runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, u)) }
                    return true
                }
            }
        }
    }
    val main = remember { Handler(Looper.getMainLooper()) }
    DisposableEffect(webView) {
        webView.addJavascriptInterface(
            object {
                @JavascriptInterface
                fun token(): String = c.auth.tokens.value?.access.orEmpty()

                @JavascriptInterface
                fun open(kind: String, id: String) {
                    main.post {
                        when (kind) {
                            "note" -> nav.push(Screen.Note(id))
                            "knowledge" -> knowledgeId = id
                            else -> runCatching {
                                ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("$server/e/$id")))
                            }
                        }
                    }
                }

                @JavascriptInterface
                fun expired() {
                    main.post {
                        scope.launch {
                            runCatching { c.auth.accessToken(forceRefresh = true) }
                                .onSuccess { if (it != null) webView.reload() }
                        }
                    }
                }
            },
            "BlossomApp",
        )
        onDispose {
            webView.removeJavascriptInterface("BlossomApp")
            webView.destroy()
        }
    }

    Column(Modifier.fillMaxSize()) {
        BlossomTopBar(title, nav)
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            when {
                error != null -> Text(error!!)
                !ready -> CircularProgressIndicator()
                else -> AndroidView(
                    factory = { webView.also { it.loadUrl("$server/$page") } },
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
    }

    knowledgeId?.let { id ->
        val item = rememberLoader(id) { c.api.knowledgeItem(id) }
        AlertDialog(
            onDismissRequest = { knowledgeId = null },
            title = { Text(kindLabel(item.data?.kind ?: "knowledge")) },
            text = { Text(item.data?.content ?: item.error ?: "…") },
            confirmButton = { TextButton(onClick = { knowledgeId = null }) { Text("Schließen") } },
        )
    }
}
