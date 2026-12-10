import AuthenticationServices
import Foundation
import Observation
import UIKit

enum ServerURLNormalizer {
    static func normalize(_ raw: String) throws -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { throw BlossomError.invalidURL }

        let withScheme: String
        if trimmed.contains("://") {
            withScheme = trimmed
        } else {
            let hostPart = trimmed.split(separator: "/").first.map(String.init) ?? trimmed
            let hostOnly = hostPart.split(separator: ":").first.map(String.init) ?? hostPart
            let isLocal = isLocalHost(hostOnly)
            withScheme = (isLocal ? "http://" : "https://") + trimmed
        }

        let cleaned = withScheme.replacingOccurrences(of: "/+$", with: "", options: .regularExpression)
        guard let url = URL(string: cleaned),
              let scheme = url.scheme?.lowercased(),
              (scheme == "http" || scheme == "https"),
              let host = url.host,
              !host.isEmpty else {
            throw BlossomError.invalidURL
        }
        return cleaned
    }

    static func isLocalHost(_ host: String) -> Bool {
        let h = host.lowercased()
        if h == "localhost" || h == "127.0.0.1" || h == "::1" || h == "[::1]" || h.hasSuffix(".local") {
            return true
        }
        if h.hasPrefix("10.") || h.hasPrefix("192.168.") {
            return true
        }
        if h.hasPrefix("172.") {
            let parts = h.split(separator: ".")
            if parts.count == 4, let second = Int(parts[1]), (16...31).contains(second) {
                return true
            }
        }
        return false
    }
}

@Observable
@MainActor
final class AuthManager {
    private(set) var session: AuthSession?

    private let keychain: KeychainStore
    private let defaults: UserDefaults
    private let urlSession: URLSession
    private var refreshTask: Task<String?, Error>?

    static let callbackScheme = "com.n3ri.blossom"
    static let redirectURI = "com.n3ri.blossom:/oauth/callback"

    init(
        keychain: KeychainStore = KeychainStore(),
        defaults: UserDefaults = .standard,
        urlSession: URLSession = .shared
    ) {
        self.keychain = keychain
        self.defaults = defaults
        self.urlSession = urlSession
        self.session = keychain.loadSession()
    }

    var savedServerURL: String {
        get {
            let stored = defaults.string(forKey: Keys.lastServer)
            if let stored, !stored.isEmpty { return stored }
            #if DEBUG
            return "http://127.0.0.1:8081"
            #else
            return ""
            #endif
        }
        set { defaults.set(newValue, forKey: Keys.lastServer) }
    }

    var serverURL: String {
        session?.server ?? savedServerURL
    }

    func loginWithToken(server rawServer: String, token rawToken: String) async throws {
        let base = try ServerURLNormalizer.normalize(rawServer)
        let token = rawToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !token.isEmpty else { throw BlossomError.invalidToken }

        savedServerURL = base

        guard let checkURL = URL(string: "\(base)/api/v1/folders/list?path=") else {
            throw BlossomError.invalidURL
        }
        var request = URLRequest(url: checkURL)
        request.httpMethod = "GET"
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.timeoutInterval = 15

        let (data, response): (Data, URLResponse)
        do {
            (data, response) = try await urlSession.data(for: request)
        } catch {
            throw BlossomError.network(error.localizedDescription)
        }

        guard let http = response as? HTTPURLResponse else {
            throw BlossomError.network("")
        }
        if http.statusCode == 401 {
            throw BlossomError.auth(L10n.string("error.unauthorized"))
        }
        if http.statusCode >= 400 {
            let err = try? BlossomJSON.decoder.decode(APIErrorBody.self, from: data)
            throw BlossomError.http(
                status: http.statusCode,
                code: err?.error ?? "http_\(http.statusCode)",
                message: err?.message ?? "",
                currentVersion: err?.currentVersion
            )
        }

        let newSession = AuthSession(
            mode: .apiToken,
            server: base,
            accessToken: token,
            refreshToken: nil,
            expiresAtMs: nil,
            clientId: nil,
            tokenEndpoint: nil,
            revocationEndpoint: nil,
            scope: "notes:read notes:write knowledge:read knowledge:write"
        )
        keychain.saveSession(newSession)
        session = newSession
    }

    func startOAuthLogin(server rawServer: String) async throws {
        let base = try ServerURLNormalizer.normalize(rawServer)
        savedServerURL = base

        let metadata = try await fetchMetadata(base: base)
        let clientId = try await existingOrRegisteredClientId(base: base, metadata: metadata)
        let verifier = PKCE.randomBase64URL()
        let state = PKCE.randomBase64URL(byteCount: 16)
        let scopes = scopesFor(metadata.scopesSupported)

        guard var components = URLComponents(string: metadata.authorizationEndpoint) else {
            throw BlossomError.invalidURL
        }
        components.queryItems = [
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "client_id", value: clientId),
            URLQueryItem(name: "redirect_uri", value: Self.redirectURI),
            URLQueryItem(name: "scope", value: scopes),
            URLQueryItem(name: "state", value: state),
            URLQueryItem(name: "code_challenge", value: PKCE.challenge(for: verifier)),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
        ]
        guard let authURL = components.url else {
            throw BlossomError.invalidURL
        }

        let callbackURL = try await WebAuthPresenter.authenticate(url: authURL, callbackScheme: Self.callbackScheme)
        let items = URLComponents(url: callbackURL, resolvingAgainstBaseURL: false)?.queryItems ?? []
        let params = Dictionary(uniqueKeysWithValues: items.compactMap { item in
            item.value.map { (item.name, $0) }
        })

        if let errorCode = params["error"] {
            if errorCode == "invalid_client" || errorCode == "unauthorized_client" {
                setCachedClientId(nil, for: base)
            }
            if errorCode == "access_denied" {
                throw BlossomError.auth(L10n.string("error.oauth_denied"))
            }
            throw BlossomError.auth("\(L10n.string("error.oauth_denied")) (\(errorCode))")
        }

        guard params["state"] == state else {
            throw BlossomError.auth(L10n.string("error.oauth_state"))
        }
        guard let code = params["code"], !code.isEmpty else {
            throw BlossomError.auth(L10n.string("error.oauth_exchange"))
        }

        let tokenResponse = try await exchangeCode(
            tokenEndpoint: metadata.tokenEndpoint,
            code: code,
            verifier: verifier,
            clientId: clientId
        )

        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let newSession = AuthSession(
            mode: .oauth,
            server: base,
            accessToken: tokenResponse.accessToken,
            refreshToken: tokenResponse.refreshToken,
            expiresAtMs: nowMs + tokenResponse.expiresIn * 1000,
            clientId: clientId,
            tokenEndpoint: metadata.tokenEndpoint,
            revocationEndpoint: metadata.revocationEndpoint,
            scope: tokenResponse.scope ?? scopes
        )
        keychain.saveSession(newSession)
        session = newSession
    }

    func accessToken(forceRefresh: Bool = false) async throws -> String? {
        guard let current = session else { return nil }
        if current.mode == .apiToken {
            if forceRefresh {
                return nil
            }
            return current.accessToken
        }

        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let expiresAt = current.expiresAtMs ?? 0
        if !forceRefresh, expiresAt - 60_000 > nowMs {
            return current.accessToken
        }

        if let inFlight = refreshTask {
            return try await inFlight.value
        }

        let task = Task<String?, Error> {
            defer { refreshTask = nil }
            return try await performRefresh(current)
        }
        refreshTask = task
        return try await task.value
    }

    func logout(revoke: Bool = true) async {
        let current = session
        session = nil
        keychain.deleteSession()

        guard revoke,
              let current,
              current.mode == .oauth,
              let endpoint = current.revocationEndpoint,
              let url = URL(string: endpoint),
              let refreshToken = current.refreshToken,
              let clientId = current.clientId else {
            return
        }

        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        req.httpBody = formBody([
            ("token", refreshToken),
            ("client_id", clientId),
        ])
        _ = try? await urlSession.data(for: req)
    }

    // MARK: - OAuth Helpers

    private func fetchMetadata(base: String) async throws -> ServerMetadata {
        guard let url = URL(string: "\(base)/.well-known/oauth-authorization-server") else {
            throw BlossomError.invalidURL
        }
        let (data, http) = try await send(URLRequest(url: url))
        if http.statusCode >= 400 {
            throw BlossomError.auth("OAuth discovery unavailable (HTTP \(http.statusCode))")
        }
        return try BlossomJSON.decoder.decode(ServerMetadata.self, from: data)
    }

    private func existingOrRegisteredClientId(base: String, metadata: ServerMetadata) async throws -> String {
        if let cached = cachedClientId(for: base) {
            return cached
        }
        guard let endpoint = metadata.registrationEndpoint, let url = URL(string: endpoint) else {
            throw BlossomError.auth("OAuth dynamic registration unavailable")
        }
        let payload = OAuthRegistration(
            clientName: "Blossom iOS",
            redirectUris: [Self.redirectURI],
            tokenEndpointAuthMethod: "none",
            grantTypes: ["authorization_code", "refresh_token"],
            responseTypes: ["code"],
            softwareId: "com.n3ri.blossom.ios"
        )
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try BlossomJSON.encoder.encode(payload)

        let (data, http) = try await send(req)
        if http.statusCode >= 400 {
            throw BlossomError.auth("OAuth client registration failed (HTTP \(http.statusCode))")
        }
        let res = try BlossomJSON.decoder.decode(OAuthRegistrationResponse.self, from: data)
        setCachedClientId(res.clientId, for: base)
        return res.clientId
    }

    private func exchangeCode(
        tokenEndpoint: String,
        code: String,
        verifier: String,
        clientId: String
    ) async throws -> TokenResponse {
        guard let url = URL(string: tokenEndpoint) else {
            throw BlossomError.invalidURL
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        req.httpBody = formBody([
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", Self.redirectURI),
            ("code_verifier", verifier),
            ("client_id", clientId),
        ])
        let (data, http) = try await send(req)
        guard http.statusCode < 400 else {
            throw BlossomError.auth(L10n.string("error.oauth_exchange"))
        }
        return try BlossomJSON.decoder.decode(TokenResponse.self, from: data)
    }

    private func performRefresh(_ current: AuthSession) async throws -> String? {
        guard let tokenEndpoint = current.tokenEndpoint,
              let url = URL(string: tokenEndpoint),
              let refreshToken = current.refreshToken,
              let clientId = current.clientId else {
            await logout(revoke: false)
            return nil
        }

        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        req.httpBody = formBody([
            ("grant_type", "refresh_token"),
            ("refresh_token", refreshToken),
            ("client_id", clientId),
        ])

        let (data, http) = try await send(req)
        if http.statusCode == 400 || http.statusCode == 401 {
            await logout(revoke: false)
            return nil
        }
        if http.statusCode >= 400 {
            throw BlossomError.http(status: http.statusCode, code: "refresh_failed", message: "", currentVersion: nil)
        }

        let tok = try BlossomJSON.decoder.decode(TokenResponse.self, from: data)
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let updated = AuthSession(
            mode: .oauth,
            server: current.server,
            accessToken: tok.accessToken,
            refreshToken: tok.refreshToken,
            expiresAtMs: nowMs + tok.expiresIn * 1000,
            clientId: current.clientId,
            tokenEndpoint: current.tokenEndpoint,
            revocationEndpoint: current.revocationEndpoint,
            scope: tok.scope ?? current.scope
        )
        keychain.saveSession(updated)
        session = updated
        return updated.accessToken
    }

    private func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) {
        let (data, response): (Data, URLResponse)
        do {
            (data, response) = try await urlSession.data(for: request)
        } catch {
            throw BlossomError.network(error.localizedDescription)
        }
        guard let http = response as? HTTPURLResponse else {
            throw BlossomError.network("")
        }
        return (data, http)
    }

    private func scopesFor(_ supported: [String]?) -> String {
        let desired = ["notes:read", "notes:write", "knowledge:read", "knowledge:write"]
        if let supported, !supported.isEmpty {
            let filtered = desired.filter { supported.contains($0) }
            if !filtered.isEmpty {
                return filtered.joined(separator: " ")
            }
        }
        return desired.joined(separator: " ")
    }

    private func formBody(_ pairs: [(String, String)]) -> Data? {
        var c = URLComponents()
        c.queryItems = pairs.map { URLQueryItem(name: $0.0, value: $0.1) }
        return c.percentEncodedQuery?.data(using: .utf8)
    }

    private func cachedClientId(for server: String) -> String? {
        defaults.string(forKey: "\(Keys.clientIdPrefix)\(server)")
    }

    private func setCachedClientId(_ id: String?, for server: String) {
        let key = "\(Keys.clientIdPrefix)\(server)"
        if let id {
            defaults.set(id, forKey: key)
        } else {
            defaults.removeObject(forKey: key)
        }
    }

    private enum Keys {
        static let lastServer = "blossom.last_server"
        static let clientIdPrefix = "blossom.client_id."
    }
}

@MainActor
private final class WebAuthPresenter: NSObject, ASWebAuthenticationPresentationContextProviding {
    private static var activePresenter: WebAuthPresenter?
    private var session: ASWebAuthenticationSession?

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        if let keyWindow = scenes.flatMap(\.windows).first(where: \.isKeyWindow) {
            return keyWindow
        }
        if let scene = scenes.first {
            return ASPresentationAnchor(windowScene: scene)
        }
        return ASPresentationAnchor()
    }

    static func authenticate(url: URL, callbackScheme: String) async throws -> URL {
        try await withCheckedThrowingContinuation { continuation in
            let presenter = WebAuthPresenter()
            activePresenter = presenter
            let authSession = ASWebAuthenticationSession(
                url: url,
                callbackURLScheme: callbackScheme
            ) { callbackURL, error in
                activePresenter = nil
                if let callbackURL {
                    continuation.resume(returning: callbackURL)
                    return
                }
                if let asError = error as? ASWebAuthenticationSessionError,
                   asError.code == .canceledLogin {
                    continuation.resume(throwing: BlossomError.auth(L10n.string("error.oauth_denied")))
                    return
                }
                continuation.resume(
                    throwing: BlossomError.auth(error?.localizedDescription ?? L10n.string("error.oauth_denied"))
                )
            }
            authSession.presentationContextProvider = presenter
            authSession.prefersEphemeralWebBrowserSession = false
            presenter.session = authSession
            if !authSession.start() {
                activePresenter = nil
                continuation.resume(throwing: BlossomError.auth("Unable to start authentication session"))
            }
        }
    }
}
