package com.n3ri.blossom.ui

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewFeature
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceResponse
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Slate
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
    // Was beim Laden schiefging (Netz, HTTP, JS-Fehler); wird unten eingeblendet.
    val problems = remember { mutableStateListOf<String>() }
    var loaded by remember { mutableStateOf(false) }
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
            // Die Webapp ist schon dunkel; kein automatisches Abdunkeln durch die WebView.
            if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) {
                WebSettingsCompat.setAlgorithmicDarkeningAllowed(settings, false)
            }
            webChromeClient = object : WebChromeClient() {
                override fun onConsoleMessage(m: ConsoleMessage): Boolean {
                    Log.d("BlossomWeb", "${m.messageLevel()} ${m.message()} (${m.sourceId()}:${m.lineNumber()})")
                    // Cloudflare Web Analytics fügt ein fremdes Skript ein, das die CSP blockt: harmlos.
                    if (m.messageLevel() == ConsoleMessage.MessageLevel.ERROR && !m.message().contains("cloudflareinsights")) {
                        problems += "JS: ${m.message()}".take(300)
                    }
                    return true
                }
            }
            webViewClient = object : WebViewClient() {
                override fun onPageFinished(view: WebView, url: String) {
                    loaded = true
                    // Diagnose: nach kurzer Zeit prüfen, ob die Webapp wirklich etwas gezeichnet hat.
                    view.postDelayed({
                        view.evaluateJavascript(PROBE) { r ->
                            val v = r.trim('"').replace("\\\"", "\"")
                            Log.i("BlossomWeb", "probe $v")
                            if (!v.contains("\"ok\":true")) problems += "Zustand: $v"
                        }
                    }, 4000)
                }

                override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                    problems += "Laden: ${error.description} (${request.url.path})"
                }

                override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
                    problems += "HTTP ${response.statusCode}: ${request.url.path}"
                }

                override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                    problems += "Darstellung abgestürzt" + if (detail.didCrash()) "" else " (zu wenig Speicher)"
                    return true
                }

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
            if (ready && !loaded && problems.isEmpty()) CircularProgressIndicator()
            if (problems.isNotEmpty()) {
                Column(
                    Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(12.dp)
                        .background(Slate, RoundedCornerShape(12.dp)).padding(12.dp),
                ) {
                    Text("Seite lädt nicht richtig:", color = MaterialTheme.colorScheme.error)
                    problems.takeLast(4).forEach { Text(it, style = MaterialTheme.typography.bodySmall, color = Muted) }
                    Row {
                        TextButton(onClick = { problems.clear(); loaded = false; webView.reload() }) { Text("Neu laden") }
                        TextButton(onClick = {
                            runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("$server/$page"))) }
                        }) { Text("Im Browser öffnen") }
                    }
                }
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

/** Liest den Zustand der Seite aus (nur für die Fehlermeldung). */
private const val PROBE = """(function(){var r=document.getElementById('root');var c=document.querySelectorAll('canvas');
var o={bridge:typeof window.BlossomApp,root:r?r.innerHTML.length:-1,css:document.styleSheets.length,
vh:innerHeight,vw:innerWidth,canvas:c.length,cw:c.length?c[0].width+'x'+c[0].height:'',
first:r&&r.firstElementChild?r.firstElementChild.className:'',text:document.body.innerText.slice(0,60)};
o.ok=o.root>200&&o.vh>0&&(o.canvas>0||o.text.length>20);return JSON.stringify(o)})()"""
