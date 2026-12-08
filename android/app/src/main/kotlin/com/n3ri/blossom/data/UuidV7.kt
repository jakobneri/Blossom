package com.n3ri.blossom.data

import java.security.SecureRandom

/** UUIDv7 (RFC 9562): 48 Bit Millisekunden, Version 7, Variante 10, Rest zufällig. */
object UuidV7 {
    private val rng = SecureRandom()

    fun generate(nowMs: Long = System.currentTimeMillis()): String {
        val b = ByteArray(16).also(rng::nextBytes)
        for (i in 0 until 6) b[i] = (nowMs ushr (40 - 8 * i)).toByte()
        b[6] = ((b[6].toInt() and 0x0F) or 0x70).toByte()
        b[8] = ((b[8].toInt() and 0x3F) or 0x80).toByte()
        val hex = b.joinToString("") { "%02x".format(it) }
        return "${hex.substring(0, 8)}-${hex.substring(8, 12)}-${hex.substring(12, 16)}-${hex.substring(16, 20)}-${hex.substring(20)}"
    }
}
