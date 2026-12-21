package com.n3ri.blossom.update

import com.n3ri.blossom.data.Settings

/** Einstellungen der App-Updates: wie oft geprüft wird und ob die Installation selbst startet. */
class UpdatePrefs(private val settings: Settings) {
    enum class Every(val label: String, val millis: Long?) {
        Daily("täglich", 24 * 60 * 60 * 1000L),
        Weekly("wöchentlich", 7 * 24 * 60 * 60 * 1000L),
        Never("nie", null),
    }

    var every: Every
        get() = Every.entries.firstOrNull { it.name == settings.getString("update_every") } ?: Every.Daily
        set(v) = settings.putString("update_every", v.name)

    /** Neue Version selbst laden und die Installation anstoßen (Android fragt trotzdem nach). */
    var autoInstall: Boolean
        get() = settings.getString("update_auto") == "1"
        set(v) = settings.putString("update_auto", if (v) "1" else null)

    fun next(): Every = Every.entries[(every.ordinal + 1) % Every.entries.size]

    /** Beim App-Start fällig? Nie ohne Intervall, sonst nach Ablauf seit der letzten Prüfung. */
    fun due(now: Long = System.currentTimeMillis()): Boolean {
        val interval = every.millis ?: return false
        val last = settings.getString("update_checked")?.toLongOrNull() ?: 0L
        return now - last > interval
    }

    fun markChecked(now: Long = System.currentTimeMillis()) = settings.putString("update_checked", now.toString())
}
