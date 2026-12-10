import Foundation

enum BlossomJSON {
    static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()

    static let encoder: JSONEncoder = {
        let e = JSONEncoder()
        e.keyEncodingStrategy = .convertToSnakeCase
        return e
    }()
}

struct NoteSummary: Codable, Identifiable, Hashable, Sendable {
    let id: String
    let path: String
    let title: String
    let tags: [String]
    let source: String?
    let updatedAt: Int64
    let version: Int64

    init(
        id: String,
        path: String,
        title: String,
        tags: [String] = [],
        source: String? = nil,
        updatedAt: Int64 = 0,
        version: Int64 = 0
    ) {
        self.id = id
        self.path = path
        self.title = title
        self.tags = tags
        self.source = source
        self.updatedAt = updatedAt
        self.version = version
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        path = try c.decode(String.self, forKey: .path)
        title = try c.decode(String.self, forKey: .title)
        tags = try c.decodeIfPresent([String].self, forKey: .tags) ?? []
        source = try c.decodeIfPresent(String.self, forKey: .source)
        updatedAt = try c.decodeIfPresent(Int64.self, forKey: .updatedAt) ?? 0
        version = try c.decodeIfPresent(Int64.self, forKey: .version) ?? 0
    }
}

struct Note: Codable, Identifiable, Hashable, Sendable {
    let id: String
    let path: String
    let title: String
    let bodyMd: String
    let tags: [String]
    let source: String?
    let createdAt: Int64
    let updatedAt: Int64
    let version: Int64

    init(
        id: String,
        path: String,
        title: String,
        bodyMd: String = "",
        tags: [String] = [],
        source: String? = nil,
        createdAt: Int64 = 0,
        updatedAt: Int64 = 0,
        version: Int64 = 0
    ) {
        self.id = id
        self.path = path
        self.title = title
        self.bodyMd = bodyMd
        self.tags = tags
        self.source = source
        self.createdAt = createdAt
        self.updatedAt = updatedAt
        self.version = version
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        path = try c.decode(String.self, forKey: .path)
        title = try c.decode(String.self, forKey: .title)
        bodyMd = try c.decodeIfPresent(String.self, forKey: .bodyMd) ?? ""
        tags = try c.decodeIfPresent([String].self, forKey: .tags) ?? []
        source = try c.decodeIfPresent(String.self, forKey: .source)
        createdAt = try c.decodeIfPresent(Int64.self, forKey: .createdAt) ?? 0
        updatedAt = try c.decodeIfPresent(Int64.self, forKey: .updatedAt) ?? 0
        version = try c.decodeIfPresent(Int64.self, forKey: .version) ?? 0
    }
}

struct FolderEntry: Codable, Hashable, Identifiable, Sendable {
    var id: String { path }
    let path: String
    let notes: Int
    let notesTotal: Int

    init(path: String, notes: Int = 0, notesTotal: Int = 0) {
        self.path = path
        self.notes = notes
        self.notesTotal = notesTotal
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = try c.decode(String.self, forKey: .path)
        notes = try c.decodeIfPresent(Int.self, forKey: .notes) ?? 0
        notesTotal = try c.decodeIfPresent(Int.self, forKey: .notesTotal) ?? 0
    }
}

struct FolderListing: Codable, Sendable {
    let path: String
    let folders: [FolderEntry]
    let notes: [NoteSummary]

    init(path: String, folders: [FolderEntry] = [], notes: [NoteSummary] = []) {
        self.path = path
        self.folders = folders
        self.notes = notes
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = try c.decode(String.self, forKey: .path)
        folders = try c.decodeIfPresent([FolderEntry].self, forKey: .folders) ?? []
        notes = try c.decodeIfPresent([NoteSummary].self, forKey: .notes) ?? []
    }
}

struct SearchHit: Codable, Identifiable, Hashable, Sendable {
    let kind: String
    let id: String
    let title: String
    let path: String?
    let snippet: String
    let score: Double
    let source: String?

    init(
        kind: String,
        id: String,
        title: String,
        path: String? = nil,
        snippet: String = "",
        score: Double = 0,
        source: String? = nil
    ) {
        self.kind = kind
        self.id = id
        self.title = title
        self.path = path
        self.snippet = snippet
        self.score = score
        self.source = source
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = try c.decode(String.self, forKey: .kind)
        id = try c.decode(String.self, forKey: .id)
        title = try c.decode(String.self, forKey: .title)
        path = try c.decodeIfPresent(String.self, forKey: .path)
        snippet = try c.decodeIfPresent(String.self, forKey: .snippet) ?? ""
        score = try c.decodeIfPresent(Double.self, forKey: .score) ?? 0
        source = try c.decodeIfPresent(String.self, forKey: .source)
    }
}

struct Knowledge: Codable, Identifiable, Hashable, Sendable {
    let id: String
    let content: String
    let kind: String
    let scope: String?
    let confidence: Double?
    let sourceRef: String?
    let updatedAt: Int64
    let version: Int64

    init(
        id: String,
        content: String,
        kind: String = "fact",
        scope: String? = nil,
        confidence: Double? = nil,
        sourceRef: String? = nil,
        updatedAt: Int64 = 0,
        version: Int64 = 0
    ) {
        self.id = id
        self.content = content
        self.kind = kind
        self.scope = scope
        self.confidence = confidence
        self.sourceRef = sourceRef
        self.updatedAt = updatedAt
        self.version = version
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        content = try c.decode(String.self, forKey: .content)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "fact"
        scope = try c.decodeIfPresent(String.self, forKey: .scope)
        confidence = try c.decodeIfPresent(Double.self, forKey: .confidence)
        sourceRef = try c.decodeIfPresent(String.self, forKey: .sourceRef)
        updatedAt = try c.decodeIfPresent(Int64.self, forKey: .updatedAt) ?? 0
        version = try c.decodeIfPresent(Int64.self, forKey: .version) ?? 0
    }
}

struct CodeGraphSummary: Codable, Identifiable, Hashable, Sendable {
    let id: String
    let name: String
    let repoUrl: String?
    let builtAtCommit: String?
    let nodeCount: Int64
    let edgeCount: Int64
    let updatedAt: Int64

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        repoUrl = try c.decodeIfPresent(String.self, forKey: .repoUrl)
        builtAtCommit = try c.decodeIfPresent(String.self, forKey: .builtAtCommit)
        nodeCount = try c.decodeIfPresent(Int64.self, forKey: .nodeCount) ?? 0
        edgeCount = try c.decodeIfPresent(Int64.self, forKey: .edgeCount) ?? 0
        updatedAt = try c.decodeIfPresent(Int64.self, forKey: .updatedAt) ?? 0
    }
}

struct CodeSymbolHit: Codable, Hashable, Sendable {
    let graphId: String
    let graphName: String
    let key: String
    let label: String
    let kind: String
    let sourceFile: String?
    let sourceLocation: String?
    let degree: Int64

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        graphId = try c.decode(String.self, forKey: .graphId)
        graphName = try c.decode(String.self, forKey: .graphName)
        key = try c.decode(String.self, forKey: .key)
        label = try c.decode(String.self, forKey: .label)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "other"
        sourceFile = try c.decodeIfPresent(String.self, forKey: .sourceFile)
        sourceLocation = try c.decodeIfPresent(String.self, forKey: .sourceLocation)
        degree = try c.decodeIfPresent(Int64.self, forKey: .degree) ?? 0
    }
}

struct NewNote: Codable, Sendable {
    let title: String
    let bodyMd: String
    let path: String?
    let tags: [String]
    let id: String?

    init(title: String, bodyMd: String = "", path: String? = nil, tags: [String] = [], id: String? = nil) {
        self.title = title
        self.bodyMd = bodyMd
        self.path = path
        self.tags = tags
        self.id = id
    }
}

struct NotePatch: Codable, Sendable {
    let title: String?
    let bodyMd: String?
    let path: String?
    let tags: [String]?
    let version: Int64?

    init(title: String? = nil, bodyMd: String? = nil, path: String? = nil, tags: [String]? = nil, version: Int64? = nil) {
        self.title = title
        self.bodyMd = bodyMd
        self.path = path
        self.tags = tags
        self.version = version
    }
}

struct APIErrorBody: Codable, Sendable {
    let error: String
    let message: String
    let currentVersion: Int64?

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        error = try c.decodeIfPresent(String.self, forKey: .error) ?? "error"
        message = try c.decodeIfPresent(String.self, forKey: .message) ?? ""
        currentVersion = try c.decodeIfPresent(Int64.self, forKey: .currentVersion)
    }
}

struct ServerMetadata: Codable, Sendable {
    let issuer: String
    let authorizationEndpoint: String
    let tokenEndpoint: String
    let registrationEndpoint: String?
    let revocationEndpoint: String?
    let scopesSupported: [String]?
}

struct OAuthRegistration: Codable, Sendable {
    let clientName: String
    let redirectUris: [String]
    let tokenEndpointAuthMethod: String
    let grantTypes: [String]
    let responseTypes: [String]
    let softwareId: String
}

struct OAuthRegistrationResponse: Codable, Sendable {
    let clientId: String
}

struct TokenResponse: Codable, Sendable {
    let accessToken: String
    let refreshToken: String
    let expiresIn: Int64
    let scope: String?
}

struct AuthSession: Codable, Equatable, Sendable {
    enum Mode: String, Codable, Sendable {
        case oauth
        case apiToken
    }

    let mode: Mode
    let server: String
    let accessToken: String
    let refreshToken: String?
    let expiresAtMs: Int64?
    let clientId: String?
    let tokenEndpoint: String?
    let revocationEndpoint: String?
    let scope: String
}

struct OutboxNote: Codable, Identifiable, Equatable, Sendable {
    let id: String
    let title: String
    let body: String
    let path: String?
    let tags: [String]
    let createdAtMs: Int64
    var attempts: Int
    var lastError: String?
}

enum BlossomError: LocalizedError, Sendable {
    case notLoggedIn
    case invalidURL
    case invalidToken
    case network(String)
    case http(status: Int, code: String, message: String, currentVersion: Int64?)
    case auth(String)

    var isConflict: Bool {
        if case .http(let status, _, _, _) = self { return status == 409 }
        return false
    }

    var conflictVersion: Int64? {
        if case .http(409, _, _, let v) = self { return v }
        return nil
    }

    var errorDescription: String? {
        switch self {
        case .notLoggedIn:
            return L10n.string("error.unauthorized")
        case .invalidURL:
            return L10n.string("error.invalid_url")
        case .invalidToken:
            return L10n.string("error.invalid_token")
        case .network(let msg):
            return msg.isEmpty ? L10n.string("error.network") : msg
        case .http(let status, _, let message, _):
            switch status {
            case 403: return L10n.string("error.forbidden")
            case 404: return L10n.string("error.not_found")
            case 409: return L10n.string("error.conflict")
            case 429: return L10n.string("error.rate_limited")
            default: return message.isEmpty ? "HTTP \(status)" : message
            }
        case .auth(let message):
            return message
        }
    }
}
