package com.n3ri.blossom.data

import kotlinx.serialization.Serializable

// Feldnamen in snake_case kommen über JsonNamingStrategy.SnakeCase (siehe Api.kt).

@Serializable
data class NoteSummary(
    val id: String,
    val path: String,
    val title: String,
    val tags: List<String> = emptyList(),
    val source: String? = null,
    val updatedAt: Long = 0,
    val version: Long = 0,
)

@Serializable
data class CodeGraphSummary(
    val id: String,
    val name: String,
    val repoUrl: String? = null,
    val builtAtCommit: String? = null,
    val nodeCount: Long = 0,
    val edgeCount: Long = 0,
    val updatedAt: Long = 0,
)

@Serializable
data class CodeSymbolHit(
    val graphId: String,
    val graphName: String,
    val key: String,
    val label: String,
    val kind: String = "other",
    val sourceFile: String? = null,
    val sourceLocation: String? = null,
    val degree: Long = 0,
)

@Serializable
data class Note(
    val id: String,
    val path: String,
    val title: String,
    val bodyMd: String = "",
    val tags: List<String> = emptyList(),
    val source: String? = null,
    val createdAt: Long = 0,
    val updatedAt: Long = 0,
    val version: Long = 0,
)

@Serializable
data class FolderEntry(val path: String, val notes: Int = 0, val notesTotal: Int = 0)

@Serializable
data class FolderListing(
    val path: String,
    val folders: List<FolderEntry> = emptyList(),
    val notes: List<NoteSummary> = emptyList(),
)

@Serializable
data class SearchHit(
    val kind: String,
    val id: String,
    val title: String,
    val path: String? = null,
    val snippet: String = "",
    val score: Double = 0.0,
    val source: String? = null,
)

@Serializable
data class Knowledge(
    val id: String,
    val content: String,
    val kind: String = "fact",
    val scope: String? = null,
    val confidence: Double? = null,
    val sourceRef: String? = null,
    val updatedAt: Long = 0,
    val version: Long = 0,
)

@Serializable
data class NewNote(
    val title: String,
    val bodyMd: String = "",
    val path: String? = null,
    val tags: List<String> = emptyList(),
    val id: String? = null,
)

@Serializable
data class NotePatch(
    val title: String? = null,
    val bodyMd: String? = null,
    val path: String? = null,
    val tags: List<String>? = null,
    val version: Long? = null,
)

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

class ApiException(
    val status: Int,
    val error: String,
    message: String,
    val currentVersion: Long? = null,
) : Exception(message) {
    val isConflict get() = status == 409
}

class NotLoggedInException : Exception("Nicht angemeldet")

@Serializable
data class PathReq(val path: String)

@Serializable
data class FolderMoveReq(val from: String, val to: String)

@Serializable
data class NotesMoveReq(val ids: List<String>, val folder: String)

@Serializable
data class RenameReq(val title: String, val version: Long? = null)
