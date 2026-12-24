package com.n3ri.blossom.data

import io.ktor.client.HttpClient
import io.ktor.client.request.request
import io.ktor.client.statement.bodyAsText
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNamingStrategy

@OptIn(ExperimentalSerializationApi::class)
val BlossomJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    encodeDefaults = true
    namingStrategy = JsonNamingStrategy.SnakeCase
}

/** Was die App außerhalb der neuen Oberfläche vom Server liest: die Version aus `/health`. */
class BlossomApi(private val http: HttpClient, private val settings: Settings) {
    /** Server-Version aus `/health` (öffentlich); null, wenn nicht lesbar. */
    suspend fun serverVersion(): String? = runCatching {
        val res = http.request(settings.server + "/health")
        Regex("\"version\"\\s*:\\s*\"([^\"]+)\"").find(res.bodyAsText())?.groupValues?.get(1)
    }.getOrNull()
}
