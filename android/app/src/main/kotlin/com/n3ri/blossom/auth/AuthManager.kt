package com.n3ri.blossom.auth

import android.content.Context
import android.net.Uri
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsIntent
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.data.BlossomJson
import com.n3ri.blossom.data.ErrorBody
import com.n3ri.blossom.data.Registration
import com.n3ri.blossom.data.RegistrationResponse
import com.n3ri.blossom.data.ServerMetadata
import com.n3ri.blossom.data.Settings
import com.n3ri.blossom.data.TokenResponse
import io.ktor.client.HttpClient
import io.ktor.client.request.forms.submitForm
import io.ktor.client.request.get
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.client.statement.HttpResponse
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.content.TextContent
import io.ktor.http.parameters
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * OAuth 2.1 gegen Blossom: dynamische Registrierung, Authorization Code + PKCE über
 * Custom Tabs (Google-Login passiert dort), Refresh-Rotation (Spec §11, ADR 0007).
 */
class AuthManager(
    private val settings: Settings,
    private val store: TokenStore,
    private val http: HttpClient,
) {
    val tokens = store.tokens
    private val lock = Mutex()

    class AuthException(message: String) : Exception(message)

    /** Startet den Login im Custom Tab. Das Ergebnis kommt über [handleRedirect]. */
    suspend fun startLogin(context: Context, server: String) {
        val base = Settings.normalizeServer(server)
        settings.server = base
        val meta = metadata(base)
        val clientId = settings.clientId(base) ?: register(base, meta)
        val verifier = Pkce.random()
        val state = Pkce.random(16)
        settings.putString(
            PENDING,
            BlossomJson.encodeToString(Pending(base, clientId, meta.tokenEndpoint, meta.revocationEndpoint, verifier, state)),
        )
        val url = Uri.parse(meta.authorizationEndpoint).buildUpon()
            .appendQueryParameter("response_type", "code")
            .appendQueryParameter("client_id", clientId)
            .appendQueryParameter("redirect_uri", REDIRECT)
            .appendQueryParameter("scope", scopesFor(meta.scopesSupported))
            .appendQueryParameter("state", state)
            .appendQueryParameter("code_challenge", Pkce.challenge(verifier))
            .appendQueryParameter("code_challenge_method", "S256")
            .build()
        val colors = CustomTabColorSchemeParams.Builder().setToolbarColor(0xFF232634.toInt()).build()
        CustomTabsIntent.Builder()
            .setDefaultColorSchemeParams(colors)
            .setShowTitle(true)
            .build()
            .launchUrl(context, url)
    }

    /** Verarbeitet `com.n3ri.blossom:/oauth/callback?code=…&state=…`. */
    suspend fun handleRedirect(uri: Uri) {
        val pending = settings.getString(PENDING)?.let { BlossomJson.decodeFromString<Pending>(it) }
            ?: throw AuthException("Keine laufende Anmeldung")
        settings.putString(PENDING, null)
        uri.getQueryParameter("error")?.let {
            if (it == "invalid_client" || it == "unauthorized_client") settings.setClientId(pending.server, null)
            throw AuthException(if (it == "access_denied") "Anmeldung abgelehnt" else "Anmeldung fehlgeschlagen: $it")
        }
        if (uri.getQueryParameter("state") != pending.state) throw AuthException("Ungültiger Rückruf (state)")
        val code = uri.getQueryParameter("code") ?: throw AuthException("Kein Code erhalten")
        val res = http.submitForm(
            pending.tokenEndpoint,
            parameters {
                append("grant_type", "authorization_code")
                append("code", code)
                append("redirect_uri", REDIRECT)
                append("code_verifier", pending.verifier)
                append("client_id", pending.clientId)
            },
        )
        val tok = parseToken(res) ?: throw AuthException("Token-Tausch fehlgeschlagen")
        store.save(
            Tokens(
                server = pending.server,
                clientId = pending.clientId,
                tokenEndpoint = pending.tokenEndpoint,
                revocationEndpoint = pending.revocationEndpoint,
                access = tok.accessToken,
                refresh = tok.refreshToken,
                expiresAt = System.currentTimeMillis() + tok.expiresIn * 1000,
                scope = tok.scope,
            ),
        )
    }

    /**
     * Gültiges Access-Token oder `null`, wenn niemand angemeldet ist. Erneuert es kurz vor
     * Ablauf; Netzfehler werden weitergereicht (dann bleibt die Anmeldung bestehen).
     */
    suspend fun accessToken(forceRefresh: Boolean = false): String? = lock.withLock {
        val t = store.tokens.value ?: return null
        if (!forceRefresh && t.expiresAt - 60_000 > System.currentTimeMillis()) return t.access
        val res = http.submitForm(
            t.tokenEndpoint,
            parameters {
                append("grant_type", "refresh_token")
                append("refresh_token", t.refresh)
                append("client_id", t.clientId)
            },
        )
        val tok = parseToken(res)
        if (tok == null) {
            if (res.status.value in 400..499) store.save(null) // Refresh-Token ungültig: neu anmelden
            return null
        }
        val next = t.copy(
            access = tok.accessToken,
            refresh = tok.refreshToken,
            expiresAt = System.currentTimeMillis() + tok.expiresIn * 1000,
            scope = tok.scope,
        )
        store.save(next)
        next.access
    }

    suspend fun logout(revoke: Boolean = true) {
        val t = store.tokens.value
        store.save(null)
        if (revoke && t?.revocationEndpoint != null) {
            runCatching {
                http.submitForm(
                    t.revocationEndpoint,
                    parameters {
                        append("token", t.refresh)
                        append("client_id", t.clientId)
                    },
                )
            }
        }
    }

    private suspend fun metadata(base: String): ServerMetadata {
        val res = runCatching { http.get("$base/.well-known/oauth-authorization-server") }
            .getOrElse { throw AuthException("Server nicht erreichbar: ${it.message}") }
        if (res.status.value != 200) throw AuthException("Kein Blossom-Server unter $base (${res.status.value})")
        return BlossomJson.decodeFromString(res.bodyAsText())
    }

    private suspend fun register(base: String, meta: ServerMetadata): String {
        val endpoint = meta.registrationEndpoint ?: throw AuthException("Server erlaubt keine Registrierung")
        val body = Registration(
            clientName = "Blossom Android",
            redirectUris = listOf(REDIRECT),
            softwareId = SOFTWARE_ID,
        )
        val res = http.post(endpoint) {
            setBody(TextContent(BlossomJson.encodeToString(body), ContentType.Application.Json))
        }
        if (res.status.value != 201) throw AuthException("Registrierung fehlgeschlagen (${res.status.value})")
        val id = BlossomJson.decodeFromString<RegistrationResponse>(res.bodyAsText()).clientId
        settings.setClientId(base, id)
        return id
    }

    private suspend fun parseToken(res: HttpResponse): TokenResponse? {
        val text = res.bodyAsText()
        if (res.status.value != 200) {
            val err = runCatching { BlossomJson.decodeFromString<ErrorBody>(text) }.getOrNull()
            android.util.Log.w("Blossom", "token endpoint ${res.status.value}: ${err?.error}")
            return null
        }
        return BlossomJson.decodeFromString(text)
    }

    @kotlinx.serialization.Serializable
    private data class Pending(
        val server: String,
        val clientId: String,
        val tokenEndpoint: String,
        val revocationEndpoint: String?,
        val verifier: String,
        val state: String,
    )

    companion object {
        /** Gewünschte Scopes, beschränkt auf das, was der Server anbietet (ältere Server kennen `stats:read` nicht). */
        fun scopesFor(supported: List<String>?): String =
            SCOPES.split(' ').filter { supported == null || it in supported }.joinToString(" ").ifEmpty { SCOPES }

        private const val PENDING = "pending_login"
        /** Schema ist die App-ID, damit Test-Apps den Rückweg der normalen App nicht abfangen. */
        const val REDIRECT = BuildConfig.APPLICATION_ID + ":/oauth/callback"
        const val SOFTWARE_ID = "blossom-android"
        const val SCOPES = "notes:read notes:write knowledge:read knowledge:write stats:read"
    }
}
