import Foundation

@MainActor
final class BlossomAPI {
    private let auth: AuthManager
    private let urlSession: URLSession

    init(auth: AuthManager, urlSession: URLSession = .shared) {
        self.auth = auth
        self.urlSession = urlSession
    }

    func folder(path: String) async throws -> FolderListing {
        try await get("/folders/list", query: [URLQueryItem(name: "path", value: path)])
    }

    func note(id: String) async throws -> Note {
        try await get("/notes/\(encodePathSegment(id))")
    }

    func createNote(_ newNote: NewNote) async throws -> Note {
        try await send(method: "POST", path: "/notes", body: newNote)
    }

    func updateNote(id: String, patch: NotePatch) async throws -> Note {
        try await send(method: "PATCH", path: "/notes/\(encodePathSegment(id))", body: patch)
    }

    func deleteNote(id: String, version: Int64) async throws {
        _ = try await call(
            method: "DELETE",
            path: "/notes/\(encodePathSegment(id))",
            bodyData: nil,
            query: [URLQueryItem(name: "version", value: String(version))]
        )
    }

    func notesByTag(_ tag: String) async throws -> [NoteSummary] {
        try await get("/notes", query: [
            URLQueryItem(name: "tag", value: tag),
            URLQueryItem(name: "limit", value: "100"),
        ])
    }

    func search(query: String, scope: String) async throws -> [SearchHit] {
        try await get("/search", query: [
            URLQueryItem(name: "q", value: query),
            URLQueryItem(name: "scope", value: scope),
            URLQueryItem(name: "limit", value: "30"),
        ])
    }

    func knowledge(offset: Int = 0, limit: Int = 100) async throws -> [Knowledge] {
        try await get("/knowledge", query: [
            URLQueryItem(name: "limit", value: String(limit)),
            URLQueryItem(name: "offset", value: String(offset)),
        ])
    }

    func knowledgeItem(id: String) async throws -> Knowledge {
        try await get("/knowledge/\(encodePathSegment(id))")
    }

    func forgetKnowledge(id: String, version: Int64) async throws {
        _ = try await call(
            method: "DELETE",
            path: "/knowledge/\(encodePathSegment(id))",
            bodyData: nil,
            query: [URLQueryItem(name: "version", value: String(version))]
        )
    }

    func codeGraphs() async throws -> [CodeGraphSummary] {
        try await get("/code-graphs")
    }

    func graph(layers: String = "notes,knowledge,entities,code", limit: Int = 5000) async throws -> BlossomGraphData {
        try await get("/graph", query: [
            URLQueryItem(name: "layers", value: layers),
            URLQueryItem(name: "limit", value: String(limit)),
        ])
    }

    func codeGraphView(id: String, limit: Int = 5000, focus: String? = nil) async throws -> CodeGraphViewData {
        var query = [URLQueryItem(name: "limit", value: String(limit))]
        if let focus, !focus.isEmpty {
            query.append(URLQueryItem(name: "focus", value: focus))
        }
        return try await get("/code-graphs/\(encodePathSegment(id))/graph", query: query)
    }

    func codeSymbols(query: String, graphId: String? = nil, limit: Int = 20) async throws -> [CodeSymbolHit] {
        var items = [
            URLQueryItem(name: "q", value: query),
            URLQueryItem(name: "limit", value: String(limit)),
        ]
        if let graphId, !graphId.isEmpty {
            items.append(URLQueryItem(name: "graph", value: graphId))
        }
        return try await get("/code-graphs/symbols", query: items)
    }

    func settingsRawData() async throws -> Data {
        try await call(method: "GET", path: "/settings", bodyData: nil, query: [])
    }

    // MARK: - Request Mechanics

    private func get<T: Decodable>(_ path: String, query: [URLQueryItem] = []) async throws -> T {
        let data = try await call(method: "GET", path: path, bodyData: nil, query: query)
        return try BlossomJSON.decoder.decode(T.self, from: data)
    }

    private func send<Body: Encodable, T: Decodable>(method: String, path: String, body: Body) async throws -> T {
        let encoded = try BlossomJSON.encoder.encode(body)
        let data = try await call(method: method, path: path, bodyData: encoded, query: [])
        return try BlossomJSON.decoder.decode(T.self, from: data)
    }

    private func call(method: String, path: String, bodyData: Data?, query: [URLQueryItem]) async throws -> Data {
        guard let token = try await auth.accessToken(forceRefresh: false) else {
            throw BlossomError.notLoggedIn
        }
        var (data, http) = try await attempt(method: method, path: path, bodyData: bodyData, query: query, token: token)

        if http.statusCode == 401 {
            guard let refreshed = try await auth.accessToken(forceRefresh: true) else {
                await auth.logout(revoke: false)
                throw BlossomError.notLoggedIn
            }
            (data, http) = try await attempt(method: method, path: path, bodyData: bodyData, query: query, token: refreshed)
            if http.statusCode == 401 {
                await auth.logout(revoke: false)
                throw BlossomError.notLoggedIn
            }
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
        return data
    }

    private func attempt(
        method: String,
        path: String,
        bodyData: Data?,
        query: [URLQueryItem],
        token: String
    ) async throws -> (Data, HTTPURLResponse) {
        let base = auth.serverURL
        guard var components = URLComponents(string: "\(base)/api/v1\(path)") else {
            throw BlossomError.invalidURL
        }
        if !query.isEmpty {
            components.queryItems = query
        }
        guard let url = components.url else {
            throw BlossomError.invalidURL
        }

        var request = URLRequest(url: url)
        request.httpMethod = method
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        if let bodyData {
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = bodyData
        }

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

    private func encodePathSegment(_ raw: String) -> String {
        raw.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? raw
    }
}
