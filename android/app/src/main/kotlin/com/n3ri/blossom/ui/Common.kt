package com.n3ri.blossom.ui

import android.text.format.DateUtils
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.data.ApiException
import com.n3ri.blossom.data.NotLoggedInException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import java.io.IOException

fun Throwable.userMessage(): String = when (this) {
    is ApiException -> when (status) {
        403 -> "Keine Berechtigung"
        404 -> "Nicht gefunden"
        409 -> "Konflikt: inzwischen geändert"
        429 -> "Zu viele Anfragen, kurz warten"
        else -> message ?: "Fehler $status"
    }
    is NotLoggedInException -> "Bitte neu anmelden"
    is IOException -> "Keine Verbindung zum Server"
    else -> message ?: javaClass.simpleName
}

/** Lädt Daten und hält Ergebnis, Fehler und Ladezustand für Compose. */
class Loader<T>(private val scope: CoroutineScope, private val load: suspend () -> T) {
    var data by mutableStateOf<T?>(null)
    var error by mutableStateOf<String?>(null)
    var loading by mutableStateOf(false)

    fun reload() {
        scope.launch {
            loading = true
            try {
                data = load()
                error = null
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = e.userMessage()
            } finally {
                loading = false
            }
        }
    }
}

@Composable
fun <T> rememberLoader(vararg keys: Any?, load: suspend () -> T): Loader<T> {
    val scope = rememberCoroutineScope()
    val loader = remember(*keys) { Loader(scope, load) }
    LaunchedEffect(loader) { loader.reload() }
    return loader
}

/** Zeigt Laden/Fehler, solange keine Daten da sind; sonst den Inhalt. */
@Composable
fun <T> LoadBox(loader: Loader<T>, modifier: Modifier = Modifier, content: @Composable (T) -> Unit) {
    val data = loader.data
    when {
        data != null -> content(data)
        loader.error != null -> Column(
            modifier.fillMaxSize().padding(32.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(loader.error!!, color = MaterialTheme.colorScheme.error, textAlign = TextAlign.Center)
            TextButton(onClick = loader::reload) { Text("Nochmal versuchen") }
        }
        else -> Box(modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
    }
}

fun relativeTime(ms: Long): String =
    if (ms <= 0) "" else DateUtils.getRelativeTimeSpanString(ms, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString()

private fun icon(name: String, path: String): ImageVector =
    ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
        .addPath(addPathNodes(path), fill = SolidColor(Color.Black))
        .build()

/** Material-Symbole, die nicht in material-icons-core stecken (Pfade aus Material Icons, Apache 2.0). */
object BlossomIcons {
    val Folder = icon("Folder", "M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z")
    val Note = icon(
        "Note",
        "M14 2H6c-1.1 0-1.99.9-1.99 2L4 20c0 1.1.89 2 1.99 2H18c1.1 0 2-.9 2-2V8l-6-6zm2 16H8v-2h8v2zm0-4H8v-2h8v2zm-3-5V3.5L18.5 9H13z",
    )
    val Bulb = icon(
        "Bulb",
        "M9 21c0 .55.45 1 1 1h4c.55 0 1-.45 1-1v-1H9v1zm3-19C8.14 2 5 5.14 5 9c0 2.38 1.19 4.47 3 5.74V17c0 .55.45 1 1 1h6c.55 0 1-.45 1-1v-2.26c1.81-1.27 3-3.36 3-5.74 0-3.86-3.14-7-7-7z",
    )
    val Graph = icon(
        "Graph",
        "M12 2a3 3 0 0 0-1 5.83V10.1a4 4 0 0 0-2.9 2.6l-2.2-.73A3 3 0 1 0 5.3 14l2.2.73a4 4 0 0 0 1.2 2.47l-1.4 1.76a3 3 0 1 0 1.56 1.25l1.4-1.76a4 4 0 0 0 3.48 0l1.4 1.76a3 3 0 1 0 1.56-1.25l-1.4-1.76a4 4 0 0 0 1.2-2.47l2.2-.73a3 3 0 1 0-.6-1.9l-2.2.73A4 4 0 0 0 13 10.1V7.83A3 3 0 0 0 12 2z",
    )
    val Code = icon("Code", "M9.4 16.6 4.8 12l4.6-4.6L8 6l-6 6 6 6 1.4-1.4zm5.2 0 4.6-4.6-4.6-4.6L16 6l6 6-6 6-1.4-1.4z")
    val Chart = icon("Chart", "M5 9.2h3V19H5zM10.6 5h2.8v14h-2.8zm5.6 8H19v6h-2.8z")
}
