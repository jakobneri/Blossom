package com.n3ri.blossom.data

import kotlinx.serialization.Serializable

// Feldnamen in snake_case kommen über JsonNamingStrategy.SnakeCase (siehe Api.kt).

@Serializable
data class ErrorBody(val error: String = "error", val message: String = "", val currentVersion: Long? = null)

@Serializable
data class TokenResponse(
    val accessToken: String,
    val refreshToken: String,
    val expiresIn: Long,
    val scope: String = "",
)

@Serializable
data class ServerMetadata(
    val issuer: String,
    val authorizationEndpoint: String,
    val tokenEndpoint: String,
    val registrationEndpoint: String? = null,
    val revocationEndpoint: String? = null,
    val scopesSupported: List<String>? = null,
)

@Serializable
data class Registration(
    val clientName: String,
    val redirectUris: List<String>,
    val tokenEndpointAuthMethod: String = "none",
    val grantTypes: List<String> = listOf("authorization_code", "refresh_token"),
    val responseTypes: List<String> = listOf("code"),
    val softwareId: String,
)

@Serializable
data class RegistrationResponse(val clientId: String)
