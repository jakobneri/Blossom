package com.n3ri.blossom

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.mutableStateOf
import androidx.lifecycle.lifecycleScope
import com.n3ri.blossom.neu.Warteschlange
import com.n3ri.blossom.ui.BlossomRoot
import com.n3ri.blossom.ui.theme.BlossomTheme
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    /** Fehlermeldung aus dem OAuth-Rückweg für den Login-Screen. */
    private val loginError = mutableStateOf<String?>(null)
    private val loginBusy = mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        handle(intent)
        setContent {
            BlossomTheme {
                BlossomRoot(loginError = loginError, loginBusy = loginBusy)
            }
        }
    }

    override fun onResume() {
        super.onResume()
        // Farben aus der Einstellungs-Datei (ADR 0012): Agenten oder die Webapp können sie geändert haben.
        if (container.auth.tokens.value != null) lifecycleScope.launch { container.userSettings.refresh() }
        // Was ohne Netz oder vor einer Abmeldung liegen blieb, geht beim Start und nach der Anmeldung hinaus.
        if (container.auth.tokens.value != null && com.n3ri.blossom.neu.waitingCount(this) > 0) Warteschlange.schedule(this)
        // Notizen der alten App, die vor dem Update noch warteten (Datenbank bleibt beim Update erhalten).
        if (container.auth.tokens.value != null) lifecycleScope.launch { if (container.outbox.dao.all().isNotEmpty()) container.outbox.schedule() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    private fun handle(intent: Intent?) {
        val uri = intent?.data ?: return
        if (uri.scheme != BuildConfig.APPLICATION_ID) return
        setIntent(Intent(intent).setData(null))
        loginBusy.value = true
        lifecycleScope.launch {
            runCatching { container.auth.handleRedirect(uri) }
                .onSuccess {
                    loginError.value = null
                    container.outbox.schedule()
                    container.userSettings.refresh()
                }
                .onFailure { loginError.value = it.message ?: "Anmeldung fehlgeschlagen" }
            loginBusy.value = false
        }
    }
}
