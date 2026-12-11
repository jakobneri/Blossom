package com.n3ri.blossom.data

/**
 * Server und App haben getrennte Versionen (Server: `Cargo.toml`, `/health`; App: `versionName`).
 * [MIN] hebt man an, sobald die App eine API braucht, die ältere Server nicht haben.
 */
object ServerVersion {
    const val MIN = "0.1.0"

    /** `1.2.3` oder `1.2.3-rc1` → [1, 2, 3]; sonst null. */
    fun parse(v: String): List<Int>? {
        val core = v.trim().removePrefix("v").substringBefore('-').substringBefore('+')
        val parts = core.split('.').map { it.toIntOrNull() ?: return null }
        return parts.takeIf { it.size in 1..3 }
    }

    /** True nur, wenn beide Versionen lesbar sind und [actual] kleiner als [min] ist. */
    fun isTooOld(actual: String, min: String = MIN): Boolean {
        val a = parse(actual) ?: return false
        val m = parse(min) ?: return false
        for (i in 0 until 3) {
            val x = a.getOrElse(i) { 0 }
            val y = m.getOrElse(i) { 0 }
            if (x != y) return x < y
        }
        return false
    }
}
