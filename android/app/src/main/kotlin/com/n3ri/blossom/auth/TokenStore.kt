package com.n3ri.blossom.auth

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

@Serializable
data class Tokens(
    val server: String,
    val clientId: String,
    val tokenEndpoint: String,
    val revocationEndpoint: String? = null,
    val access: String,
    val refresh: String,
    /** Ablauf des Access-Tokens, Millisekunden seit Epoche. */
    val expiresAt: Long,
    val scope: String,
)

/**
 * Tokens verschlüsselt mit einem AES-Schlüssel aus dem Android Keystore (Spec §11).
 * Der Schlüssel verlässt den Keystore nie; in den Prefs liegt nur IV + Chiffrat.
 */
class TokenStore(context: Context) {
    private val prefs = context.getSharedPreferences("tokens", Context.MODE_PRIVATE)
    private val _tokens = MutableStateFlow(load())
    val tokens: StateFlow<Tokens?> = _tokens

    fun save(t: Tokens?) {
        if (t == null) {
            prefs.edit().remove(KEY).commit()
        } else {
            prefs.edit().putString(KEY, encrypt(Json.encodeToString(t))).commit()
        }
        _tokens.value = t
    }

    private fun load(): Tokens? = runCatching {
        prefs.getString(KEY, null)?.let { Json.decodeFromString<Tokens>(decrypt(it)) }
    }.getOrNull()

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    private fun encrypt(plain: String): String {
        val c = Cipher.getInstance(TRANSFORM).apply { init(Cipher.ENCRYPT_MODE, key()) }
        val out = c.iv + c.doFinal(plain.toByteArray())
        return Base64.encodeToString(out, Base64.NO_WRAP)
    }

    private fun decrypt(enc: String): String {
        val raw = Base64.decode(enc, Base64.NO_WRAP)
        val c = Cipher.getInstance(TRANSFORM)
        c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, raw, 0, IV_LEN))
        return String(c.doFinal(raw, IV_LEN, raw.size - IV_LEN))
    }

    private companion object {
        const val KEY = "tokens"
        const val ALIAS = "blossom_tokens"
        const val TRANSFORM = "AES/GCM/NoPadding"
        const val IV_LEN = 12
    }
}
