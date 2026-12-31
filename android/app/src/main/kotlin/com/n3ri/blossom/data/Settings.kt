package com.n3ri.blossom.data

import android.content.Context
import com.n3ri.blossom.BuildConfig

/** Einfache Einstellungen (nicht geheim). Tokens liegen im [com.n3ri.blossom.auth.TokenStore]. */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    var server: String
        get() = prefs.getString("server", null) ?: BuildConfig.DEFAULT_SERVER  // leer, außer ein Build setzt blossom.defaultServer
        set(v) = prefs.edit().putString("server", normalizeServer(v)).apply()

    /** OAuth-Client-ID aus der dynamischen Registrierung, je Server. */
    fun clientId(server: String): String? = prefs.getString("client_id:$server", null)
    fun setClientId(server: String, id: String?) =
        prefs.edit().apply { if (id == null) remove("client_id:$server") else putString("client_id:$server", id) }.apply()

    fun getString(key: String): String? = prefs.getString(key, null)
    fun putString(key: String, value: String?) =
        prefs.edit().apply { if (value == null) remove(key) else putString(key, value) }.apply()

    /**
     * Bis 0.9.5 war `https://blossom.n3ri.com` vorbelegt. Wer angemeldet ist, ohne dass eine Adresse gespeichert wäre,
     * hat sich auf diese Vorbelegung verlassen und behält sie.
     */
    fun keepLegacyServer(loggedIn: Boolean) {
        if (legacyServerToKeep(prefs.getString("server", null), loggedIn)) prefs.edit().putString("server", LEGACY_SERVER).apply()
    }

    companion object {
        const val LEGACY_SERVER = "https://blossom.n3ri.com"

        internal fun legacyServerToKeep(stored: String?, loggedIn: Boolean) = stored == null && loggedIn

        fun normalizeServer(raw: String): String {
            var s = raw.trim().trimEnd('/')
            if (s.isNotEmpty() && !s.contains("://")) s = "https://$s"
            return s
        }
    }
}
