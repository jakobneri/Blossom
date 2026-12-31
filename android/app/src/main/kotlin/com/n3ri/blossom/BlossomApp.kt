package com.n3ri.blossom

import android.app.Application
import android.content.Context
import com.n3ri.blossom.auth.AuthManager
import com.n3ri.blossom.auth.TokenStore
import com.n3ri.blossom.data.BlossomApi
import com.n3ri.blossom.data.Settings
import com.n3ri.blossom.neu.createNeuApi
import com.n3ri.blossom.outbox.Outbox
import com.n3ri.blossom.update.AppUpdater
import com.n3ri.blossom.update.UpdatePrefs
import io.ktor.client.HttpClient
import io.ktor.client.engine.android.Android
import io.ktor.client.plugins.HttpTimeout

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
    private val tokenStore = TokenStore(context)
    init { settings.keepLegacyServer(loggedIn = tokenStore.tokens.value != null) }
    val auth = AuthManager(settings, tokenStore, http)
    val api = BlossomApi(http, settings)
    val outbox = Outbox(context)
    val updater = AppUpdater(context.applicationContext, http)
    val updatePrefs = UpdatePrefs(settings)
    val bereich = com.n3ri.blossom.neu.Bereich(settings::getString, settings::putString)
    val neuApi by lazy { createNeuApi(context.applicationContext) }
}

val Context.container: AppContainer get() = (applicationContext as BlossomApp).container
