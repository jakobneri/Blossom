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
    /** Neue Oberfläche statt der alten, nur im Debug-Build einschaltbar. */
    val neuOpen = MutableStateFlow(BuildConfig.DEBUG && settings.getString(NEU) != null)

    fun openNeu(open: Boolean) {
        settings.putString(NEU, if (open) "1" else null)
        neuOpen.value = open
    }

    private companion object {
        const val NEU = "neue_oberflaeche"
    }
}

val Context.container: AppContainer get() = (applicationContext as BlossomApp).container
