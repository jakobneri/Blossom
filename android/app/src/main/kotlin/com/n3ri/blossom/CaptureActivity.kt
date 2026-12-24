package com.n3ri.blossom

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.data.UuidV7
import com.n3ri.blossom.neu.NewEntry
import com.n3ri.blossom.neu.Warteschlange
import com.n3ri.blossom.neu.Eingabe
import com.n3ri.blossom.neu.HeadingFamily
import com.n3ri.blossom.neu.Knopf
import com.n3ri.blossom.neu.WithNeuText
import com.n3ri.blossom.neu.basePaint
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

/**
 * Schnellnotiz: aus dem Teilen-Menü (Text/Link) oder per App-Shortcut. Landet immer in der Warteschlange der
 * neuen Oberfläche und geht von dort zum Server, auch wenn gerade kein Netz da ist. Der Server ordnet zu.
 */
class CaptureActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val shared = sharedContent(intent)
        setContent { WithNeuText { CaptureSheet(shared.first, shared.second) } }
    }

    @androidx.compose.runtime.Composable
    private fun CaptureSheet(initialTitle: String, initialBody: String) {
        val scope = rememberCoroutineScope()
        var title by rememberSaveable { mutableStateOf(initialTitle) }
        var body by rememberSaveable { mutableStateOf(initialBody) }
        var saving by remember { mutableStateOf(false) }
        // Gäste schreiben nicht ins Team: Die Schnellnotiz geht dann in „Persönlich“.
        val bereich = container.bereich
        val workspace = if (bereich.readOnly) null else bereich.current
        val where = if (workspace == null) "Persönlich" else bereich.name("Persönlich") ?: "Team"
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }

        val paint = basePaint()
        Box(
            Modifier.fillMaxSize().background(Color(0x99000000))
                .clickable(remember { MutableInteractionSource() }, null) { finish() },
            contentAlignment = Alignment.BottomCenter,
        ) {
            Column(
                Modifier.fillMaxWidth()
                    .background(paint.ground, RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                    .clickable(remember { MutableInteractionSource() }, null) {}
                    .navigationBarsPadding()
                    .imePadding()
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text("Schnellnotiz", color = paint.ink, fontFamily = HeadingFamily, fontWeight = FontWeight.Bold, fontSize = 28.sp, letterSpacing = (-0.9).sp)
                Text("Landet in $where, wird einem Feld zugeordnet und gesendet, sobald Netz da ist.", color = paint.ink.copy(alpha = 0.75f), fontSize = 15.sp, modifier = Modifier.padding(bottom = 12.dp))
                Eingabe(title, { title = it }, "Titel (optional)", paint)
                Eingabe(body, { body = it }, "Notiz", paint, singleLine = false, minHeight = 140.dp, modifier = Modifier.focusRequester(focus))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End)) {
                    Knopf("Abbrechen", paint) { finish() }
                    Knopf("Speichern", paint, primary = true) {
                        if (saving || (title.isBlank() && body.isBlank())) return@Knopf
                        saving = true
                        scope.launch {
                            val t = title.trim().ifEmpty { titleFrom(body) }
                            Warteschlange.of(this@CaptureActivity).add(NewEntry(id = UuidV7.generate(), text = body.ifBlank { t }, title = t, workspace = workspace))
                            Warteschlange.schedule(this@CaptureActivity)
                            Toast.makeText(this@CaptureActivity, "Gespeichert", Toast.LENGTH_SHORT).show()
                            finish()
                        }
                    }
                }
            }
        }
    }

    companion object {
        fun titleFrom(body: String): String {
            val first = body.lineSequence().map { it.trim().trimStart('#', ' ') }.firstOrNull { it.isNotEmpty() } ?: return "Notiz"
            val url = Regex("^https?://([^/\\s]+)").find(first)
            return (url?.groupValues?.get(1)?.removePrefix("www.") ?: first).take(60)
        }

        /** Titel und Text aus einem ACTION_SEND-Intent. */
        fun sharedContent(intent: Intent?): Pair<String, String> {
            if (intent?.action != Intent.ACTION_SEND) return "" to ""
            val subject = intent.getStringExtra(Intent.EXTRA_SUBJECT).orEmpty().trim()
            val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString().orEmpty().trim()
            return subject to text
        }
    }
}
