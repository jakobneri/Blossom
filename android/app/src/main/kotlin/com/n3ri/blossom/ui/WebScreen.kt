package com.n3ri.blossom.ui

import android.annotation.SuppressLint
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.net.toUri
import com.n3ri.blossom.auth.AuthManager
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Muted
import com.n3ri.blossom.ui.theme.Night
import com.n3ri.blossom.ui.theme.Slate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * JS-Schnittstelle `window.BlossomApp` für die eingebettete Webapp (web/src/embed.ts).
 * Bewusst eine öffentliche, benannte Klasse: Die WebView ruft die Methoden per Reflexion auf.
 */
class WebBridge(
    private val auth: AuthManager,
    private val scope: CoroutineScope,
    private val onOpen: (kind: String, id: String) -> Unit,
    private val onReload: () -> Unit,
) {
    private val main = Handler(Looper.getMainLooper())

    @JavascriptInterface
    fun token(): String = auth.tokens.value?.access.orEmpty()

    @JavascriptInterface
    fun open(kind: String, id: String) {
        main.post { onOpen(kind, id) }
    }

    @JavascriptInterface
    fun expired() {
        main.post {
            scope.launch {
                runCatching { auth.accessToken(forceRefresh = true) }.onSuccess { if (it != null) onReload() }
            }
        }
    }
}

/**
 * Graph oder Statistik der Webapp im Einbettungsmodus (ADR 0007). Klappt das nicht,
 * zeigt die Ansicht den Grund und bietet den Chrome-Tab an.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebScreen(title: String, page: String, nav: Nav) {
    val ctx = LocalContext.current
    val c = ctx.container
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    var ready by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var knowledgeId by remember { mutableStateOf<String?>(null) }
    val problems = remember { mutableStateListOf<String>() }
    var healthy by remember { mutableStateOf<Boolean?>(null) }
    var view by remember { mutableStateOf<WebView?>(null) }
    // Zurück innerhalb der Webapp (z. B. vom Graph zurück zur Übersicht), bevor die native Ansicht gewechselt wird.
    var canGoBack by remember { mutableStateOf(false) }
    BackHandler(enabled = canGoBack) { view?.goBack() }
    val server = c.settings.server
    val origin = remember(server) { server.toUri().let { "${it.scheme}://${it.authority}" } }

    LaunchedEffect(page) {
        runCatching { c.auth.accessToken() }
            .onSuccess { if (it != null) ready = true else error = "Bitte neu anmelden" }
            .onFailure { error = it.userMessage() }
    }
    // Spätestens nach 12 s muss die Seite gemeldet haben, dass sie etwas zeigt.
    LaunchedEffect(ready) {
        if (!ready) return@LaunchedEffect
        delay(12_000)
        if (healthy == null) problems += "Die Seite hat nach 12 s nichts angezeigt."
    }

    fun probe(v: WebView) {
        v.evaluateJavascript(PROBE) { r ->
            val s = r.trim('"').replace("\\\"", "\"")
            Log.i("BlossomWeb", "probe $s")
            if (s.contains("\"ok\":true")) {
                healthy = true
            } else {
                healthy = false
                problems += "Zustand: $s"
            }
        }
    }

    Column(Modifier.fillMaxSize()) {
        BlossomTopBar(title, nav) {
            IconButton(onClick = { openWebPage(ctx, page) }) { Icon(Icons.Default.Share, "Im Chrome-Tab öffnen") }
        }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            when {
                error != null -> Text(error!!)
                !ready -> CircularProgressIndicator()
                else -> AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { context ->
                        WebView(context).apply {
                            layoutParams = ViewGroup.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT,
                            )
                            setBackgroundColor(Night.toArgb())
                            settings.javaScriptEnabled = true
                            settings.domStorageEnabled = true
                            settings.allowFileAccess = false
                            settings.allowContentAccess = false
                            webChromeClient = object : WebChromeClient() {
                                override fun onConsoleMessage(m: ConsoleMessage): Boolean {
                                    Log.d("BlossomWeb", "${m.messageLevel()} ${m.message()}")
                                    if (m.messageLevel() == ConsoleMessage.MessageLevel.ERROR &&
                                        !m.message().contains("cloudflareinsights")
                                    ) {
                                        problems += "JS: ${m.message()}".take(300)
                                    }
                                    return true
                                }
                            }
                            webViewClient = object : WebViewClient() {
                                override fun doUpdateVisitedHistory(v: WebView, url: String?, isReload: Boolean) {
                                    super.doUpdateVisitedHistory(v, url, isReload)
                                    canGoBack = v.canGoBack()
                                }

                                override fun onPageFinished(v: WebView, url: String) {
                                    v.postDelayed({ probe(v) }, 3000)
                                }

                                override fun onReceivedError(v: WebView, r: WebResourceRequest, e: WebResourceError) {
                                    problems += "Laden: ${e.description} (${r.url.path})"
                                }

                                override fun onReceivedHttpError(v: WebView, r: WebResourceRequest, res: WebResourceResponse) {
                                    problems += "HTTP ${res.statusCode}: ${r.url.path}"
                                }

                                override fun onRenderProcessGone(v: WebView, d: RenderProcessGoneDetail): Boolean {
                                    problems += "Darstellung abgestürzt"
                                    return true
                                }

                                override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest): Boolean {
                                    val u = r.url
                                    if ("${u.scheme}://${u.authority}" == origin) return false
                                    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, u)) }
                                    return true
                                }
                            }
                            val self = this
                            addJavascriptInterface(
                                WebBridge(
                                    c.auth,
                                    scope,
                                    onOpen = { kind, id ->
                                        when (kind) {
                                            "note" -> nav.push(Screen.Note(id))
                                            "knowledge" -> knowledgeId = id
                                            else -> openWebPage(context, "e/$id")
                                        }
                                    },
                                    onReload = { self.reload() },
                                ),
                                "BlossomApp",
                            )
                            view = this
                            loadUrl("$server/$page")
                        }
                    },
                    onRelease = { it.destroy() },
                )
            }
            if (ready && healthy == null && problems.isEmpty()) CircularProgressIndicator()
            if (problems.isNotEmpty()) {
                Column(
                    Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(12.dp)
                        .background(Slate, RoundedCornerShape(12.dp)).padding(12.dp),
                ) {
                    Text("Ansicht lädt nicht richtig:", color = MaterialTheme.colorScheme.error)
                    problems.takeLast(4).forEach { Text(it, style = MaterialTheme.typography.bodySmall, color = Muted) }
                    Row {
                        TextButton(onClick = { problems.clear(); healthy = null; view?.reload() }) { Text("Neu laden") }
                        TextButton(onClick = { openWebPage(ctx, page) }) { Text("Im Chrome-Tab öffnen") }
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

/** Liest den Zustand der Seite aus (für die Fehlermeldung). */
private const val PROBE = """(function(){var r=document.getElementById('root');var c=document.querySelectorAll('canvas');
var o={bridge:typeof window.BlossomApp,root:r?r.innerHTML.length:-1,css:document.styleSheets.length,
vh:innerHeight,vw:innerWidth,canvas:c.length,cw:c.length?c[0].width+'x'+c[0].height:'',
first:r&&r.firstElementChild?r.firstElementChild.className:'',text:document.body.innerText.slice(0,60)};
o.ok=o.root>200&&o.vh>0&&(o.canvas>0||o.text.length>20);return JSON.stringify(o)})()"""
