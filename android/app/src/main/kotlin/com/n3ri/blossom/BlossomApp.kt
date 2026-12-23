package com.n3ri.blossom

import android.app.Application
import android.content.Context
import com.n3ri.blossom.auth.AuthManager
import com.n3ri.blossom.auth.TokenStore
import com.n3ri.blossom.data.BlossomApi
import com.n3ri.blossom.data.Settings
import com.n3ri.blossom.data.UserSettings
import com.n3ri.blossom.neu.createNeuApi
import com.n3ri.blossom.outbox.Outbox
import com.n3ri.blossom.update.AppUpdater
import com.n3ri.blossom.update.UpdatePrefs
import io.ktor.client.HttpClient
import io.ktor.client.engine.android.Android
import io.ktor.client.plugins.HttpTimeout
import kotlinx.coroutines.flow.MutableStateFlow

class BlossomApp : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
    }
}

/** Handverdrahtete Abhängigkeiten; kein DI-Framework nötig. */
class AppContainer(context: Context) {
    val settings = Settings(context)
    val http = HttpClient(Android) {
        expectSuccess = false
        install(HttpTimeout) {
            connectTimeoutMillis = 10_000
            requestTimeoutMillis = 30_000
        }
    }
    val auth = AuthManager(settings, TokenStore(context), http)
    val api = BlossomApi(http, settings, auth)
    val outbox = Outbox(context)
    val userSettings = UserSettings(settings, api)
    val updater = AppUpdater(context.applicationContext, http)
    val updatePrefs = UpdatePrefs(settings)
    val neuApi by lazy { createNeuApi(context.applicationContext) }
    /** Neue Oberfläche statt der alten. Im Release Standard, solange niemand zur alten zurückgewechselt ist; im Debug-Build nur auf Wunsch. */
    val neuOpen = MutableStateFlow(neuWanted(settings.getString(NEU), BuildConfig.DEBUG))

    fun openNeu(open: Boolean) {
        settings.putString(NEU, if (open) "1" else "0")
        neuOpen.value = open
    }

    private companion object {
        const val NEU = "neue_oberflaeche"
    }
}

/** Gespeicherte Wahl ("1" neu, "0" alt); ohne Wahl gilt im Release die neue, im Debug-Build die alte Oberfläche. */
internal fun neuWanted(saved: String?, debug: Boolean): Boolean = when (saved) {
    "1" -> true
    "0" -> false
    else -> !debug
}

val Context.container: AppContainer get() = (applicationContext as BlossomApp).container
