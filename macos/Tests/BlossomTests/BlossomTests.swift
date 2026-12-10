import Foundation
import SwiftUI
import Testing
@testable import Blossom

/// Isolated auth state, so tests never touch the real app session in the login keychain.
@MainActor
private func makeTestAuth() -> AuthManager {
    let suite = "com.n3ri.blossom.macos.tests.\(UUID().uuidString)"
    return AuthManager(
        keychain: KeychainStore(service: suite, account: "auth_session"),
        defaults: UserDefaults(suiteName: suite) ?? .standard
    )
}

@Suite("Core")
struct CoreTests {
    @Test func uuidV7FormatAndVersion() {
        let id1 = UUIDv7.generate(nowMs: 1_700_000_000_000)
        let id2 = UUIDv7.generate(nowMs: 1_700_000_000_050)

        let parts = id1.split(separator: "-")
        #expect(parts.count == 5)
        #expect(parts.map(\.count) == [8, 4, 4, 4, 12])
        #expect(parts[2].hasPrefix("7"), "Expected version 7 in \(id1)")
        #expect(["8", "9", "a", "b"].contains(String(parts[3].first!)), "Expected RFC 4122 variant in \(id1)")
        #expect(id1 < id2, "UUIDv7 strings should sort chronologically")
    }

    @Test func pkceChallengeMatchesRFC7636Vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
        #expect(PKCE.challenge(for: verifier) == "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM")

        let random = PKCE.randomBase64URL()
        #expect(random.count == 43)
        #expect(!random.contains("+"))
        #expect(!random.contains("/"))
        #expect(!random.contains("="))
    }

    @Test func serverURLNormalizer() throws {
        #expect(try ServerURLNormalizer.normalize("http://127.0.0.1:8081/") == "http://127.0.0.1:8081")
        #expect(try ServerURLNormalizer.normalize("127.0.0.1:8081") == "http://127.0.0.1:8081")
        #expect(try ServerURLNormalizer.normalize("localhost:8081/") == "http://localhost:8081")
        #expect(try ServerURLNormalizer.normalize("192.168.1.42:8081") == "http://192.168.1.42:8081")
        #expect(try ServerURLNormalizer.normalize("macbook.local:8081") == "http://macbook.local:8081")
        #expect(try ServerURLNormalizer.normalize("blossom.example.com/") == "https://blossom.example.com")

        #expect(throws: BlossomError.self) { try ServerURLNormalizer.normalize("   ") }
        #expect(throws: BlossomError.self) { try ServerURLNormalizer.normalize("ftp://example.com") }
    }

    @Test func snakeCaseModelDecodingAndEncoding() throws {
        let json = """
        {
          "path": "Inbox/",
          "folders": [
            {"path": "Inbox/Sub", "notes": 1, "notes_total": 3}
          ],
          "notes": [
            {
              "id": "01930000-0000-7000-8000-000000000001",
              "path": "Inbox/hello.md",
              "title": "Hello",
              "tags": ["macos", "test"],
              "source": "android",
              "updated_at": 1733760000000,
              "version": 2
            }
          ]
        }
        """
        let listing = try BlossomJSON.decoder.decode(FolderListing.self, from: Data(json.utf8))
        #expect(listing.path == "Inbox/")
        #expect(listing.folders.first?.notesTotal == 3)
        #expect(listing.notes.first?.updatedAt == 1_733_760_000_000)
        #expect(listing.notes.first?.tags == ["macos", "test"])

        let newNote = NewNote(title: "Test", bodyMd: "# Hi", path: "Inbox/", tags: ["macos"], id: nil)
        let encoded = try BlossomJSON.encoder.encode(newNote)
        let obj = try JSONSerialization.jsonObject(with: encoded) as? [String: Any]
        #expect(obj?["body_md"] as? String == "# Hi")
        #expect(obj?["title"] as? String == "Test")
    }

    @Test @MainActor func parseUIColorsFromSettings() throws {
        let json = """
        {
          "changed": ["ui.colors.accent", "graph.physics.gravity"],
          "values": {
            "ui": {
              "colors": {
                "accent": "#FF5588",
                "background": "#000000"
              }
            }
          }
        }
        """
        let colors = try UserSettingsSync.parseUIColors(from: Data(json.utf8))
        #expect(colors.count == 1)
        #expect(colors["ui.colors.accent"] != nil)
        #expect(colors["ui.colors.background"] == nil, "Unchanged keys must not override theme")
        #expect(Color(hexString: "#F28DB2") != nil)
        #expect(Color(hexString: "#F28DB2CC") != nil)
        #expect(Color(hexString: "invalid") == nil)
    }

    @Test func tagAndTitleHelpers() {
        #expect(BlossomFormatters.parseTags("#macos, swiftui  #macos\nblossom") == ["macos", "swiftui", "blossom"])
        #expect(BlossomFormatters.titleFromBody("# My Heading\nBody") == "My Heading")
        #expect(BlossomFormatters.titleFromBody("https://www.example.com/some/path") == "example.com")
    }

    @Test func markdownParserExtractsBlocksAndFrontmatter() {
        let md = """
        ---
        title: ignored
        ---
        # Heading One

        - [x] Done item
        - [ ] Open item

        > Quote line

        ```swift
        let x = 1
        ```

        ---
        """
        let blocks = MarkdownParser.parse(md)
        #expect(blocks == [
            .heading(level: 1, text: "Heading One"),
            .item(indent: 0, marker: "☑", text: "Done item"),
            .item(indent: 0, marker: "☐", text: "Open item"),
            .quote("Quote line"),
            .code("let x = 1"),
            .rule,
        ])
    }

    @Test func wikilinksStayLiteralInsideInlineCode() {
        let out = MarkdownParser.replaceWikilinks(in: "See `[[Code]]` and [[Real Note|alias]].")
        #expect(out.contains("`[[Code]]`"))
        #expect(out.contains("[alias](blossom-wiki://note?target=Real%20Note)"))
    }

    @Test func relativeTimeNeverShowsTheFuture() {
        let now = Date(timeIntervalSince1970: 1_700_000_000)
        let skewed = Int64((now.timeIntervalSince1970 + 2) * 1000)
        let text = BlossomFormatters.relativeTime(fromMs: skewed, now: now)
        #expect(!text.lowercased().hasPrefix("in "), "Got \(text)")
    }

    @Test @MainActor func oauthScopesIncludeStatsOnlyWhenSupported() {
        let auth = makeTestAuth()
        #expect(auth.scopesFor(["notes:read", "notes:write", "knowledge:read", "knowledge:write", "stats:read"])
            == "notes:read notes:write knowledge:read knowledge:write stats:read")
        #expect(auth.scopesFor(["notes:read", "notes:write", "knowledge:read", "knowledge:write"])
            == "notes:read notes:write knowledge:read knowledge:write")
        #expect(auth.scopesFor(nil) == "notes:read notes:write knowledge:read knowledge:write")
    }

    @Test @MainActor func outboxStorePersistsLocally() {
        let tempFile = FileManager.default.temporaryDirectory
            .appendingPathComponent("blossom-outbox-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: tempFile) }

        let api = BlossomAPI(auth: makeTestAuth())
        let store1 = OutboxStore(api: api, fileURL: tempFile)
        let id = store1.add(title: "Queued", body: "Offline body", folder: "/Inbox/", tags: ["macos"])
        #expect(store1.items.count == 1)
        #expect(store1.items.first?.id == id)
        #expect(store1.items.first?.path == "Inbox/")

        let store2 = OutboxStore(api: api, fileURL: tempFile)
        #expect(store2.items.count == 1)
        #expect(store2.items.first?.title == "Queued")
        store2.remove(id: id)
        #expect(store2.items.isEmpty)
    }
}

@Suite("Navigation")
@MainActor
struct NavigationTests {
    @Test func pushAndGoBackStayInActiveSection() {
        let nav = AppNavigation()
        nav.push(.note("a"))
        nav.push(.note("b"))
        #expect(nav.paths[.notes]?.count == 2)

        nav.goBack()
        #expect(nav.paths[.notes]?.count == 1)

        nav.select(.search)
        nav.push(.note("c"))
        #expect(nav.paths[.search]?.count == 1)
        #expect(nav.paths[.notes]?.count == 1, "Other sections keep their stack")
    }

    @Test func reselectingSectionPopsToRoot() {
        let nav = AppNavigation()
        nav.push(.folder("Inbox"))
        nav.select(.notes)
        #expect(nav.paths[.notes]?.isEmpty == true)
    }

    @Test func newNoteDefaultsToVisibleFolderOnlyInNotes() {
        let nav = AppNavigation()
        nav.currentFolder = "Projects/Blossom"
        nav.requestNewNote()
        #expect(nav.newNoteFolder == "Projects/Blossom")

        nav.newNoteFolder = nil
        nav.select(.knowledge)
        nav.requestNewNote()
        #expect(nav.newNoteFolder == "")

        nav.requestNewNote(folder: "Guides")
        #expect(nav.newNoteFolder == "Guides")
    }

    @Test func reloadAndResetState() {
        let nav = AppNavigation()
        let before = nav.reloadTick
        nav.reload()
        #expect(nav.reloadTick == before + 1)

        nav.select(.graph)
        nav.push(.entity("x"))
        nav.showQuickCapture = true
        nav.reset()
        #expect(nav.section == .notes)
        #expect(nav.paths.isEmpty)
        #expect(!nav.showQuickCapture)
    }
}

/// Runs against a local blossomd when BLOSSOM_LOCAL_TOKEN is set (see scripts/dev-local.sh).
@Suite("Live localhost", .enabled(if: ProcessInfo.processInfo.environment["BLOSSOM_LOCAL_TOKEN"]?.isEmpty == false))
@MainActor
struct LiveLocalhostTests {
    @Test func notesRoundTrip() async throws {
        let token = ProcessInfo.processInfo.environment["BLOSSOM_LOCAL_TOKEN"] ?? ""
        let server = ProcessInfo.processInfo.environment["BLOSSOM_LOCAL_URL"] ?? "http://127.0.0.1:8081"
        let auth = makeTestAuth()
        let api = BlossomAPI(auth: auth)
        try await auth.loginWithToken(server: server, token: token)

        let root = try await api.folder(path: "")
        #expect(root.folders.map(\.path).contains("Inbox"))

        let created = try await api.createNote(
            NewNote(title: "macOS Integration Test", bodyMd: "Hello from Swift Testing", path: "Inbox/", tags: ["swift-testing"])
        )
        #expect(created.title == "macOS Integration Test")

        let fetched = try await api.note(id: created.id)
        #expect(fetched.bodyMd == "Hello from Swift Testing")

        let updated = try await api.updateNote(
            id: created.id,
            patch: NotePatch(title: "macOS Integration Updated", bodyMd: "Updated body", path: fetched.path, tags: ["swift-testing"], version: fetched.version)
        )
        #expect(updated.title == "macOS Integration Updated")
        #expect(updated.version > fetched.version)

        // Stale version must be rejected with 409 (optimistic locking).
        await #expect(throws: BlossomError.self) {
            _ = try await api.updateNote(id: created.id, patch: NotePatch(bodyMd: "stale", version: fetched.version))
        }

        let hits = try await api.search(query: "Integration", scope: "notes")
        #expect(hits.contains { $0.id == created.id })

        #expect(try await !api.knowledge().isEmpty)
        _ = try await api.settingsRawData()

        try await api.deleteNote(id: updated.id, version: updated.version)
        await auth.logout(revoke: false)
    }
}
