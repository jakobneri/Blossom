package com.n3ri.blossom.auth

import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

/** PKCE S256 (RFC 7636). */
object Pkce {
    private val rng = SecureRandom()
    private val b64 = Base64.getUrlEncoder().withoutPadding()

    fun random(bytes: Int = 32): String = ByteArray(bytes).also(rng::nextBytes).let(b64::encodeToString)

    fun challenge(verifier: String): String =
        b64.encodeToString(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.US_ASCII)))
}
