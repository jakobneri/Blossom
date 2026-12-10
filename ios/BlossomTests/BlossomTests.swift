import XCTest
import SwiftUI
@testable import Blossom

final class BlossomTests: XCTestCase {
    func testUUIDv7FormatAndVersion() {
        let id1 = UUIDv7.generate(nowMs: 1_700_000_000_000)
        let id2 = UUIDv7.generate(nowMs: 1_700_000_000_050)

        let parts = id1.split(separator: "-")
        XCTAssertEqual(parts.count, 5)
        XCTAssertEqual(parts.map(\.count), [8, 4, 4, 4, 12])
        XCTAssertTrue(parts[2].hasPrefix("7"), "Expected version 7 in \(id1)")

        let variantChar = parts[3].first!
        XCTAssertTrue(["8", "9", "a", "b"].contains(String(variantChar)), "Expected RFC 4122 variant in \(id1)")
        XCTAssertLessThan(id1, id2, "UUIDv7 strings should sort chronologically")
    }

    func testPKCEChallengeMatchesRFC7636Vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        XCTAssertEqual(PKCE.challenge(for: verifier), expected)

        let random = PKCE.randomBase64URL()
        XCTAssertEqual(random.count, 43)
        XCTAssertFalse(random.contains("+"))
        XCTAssertFalse(random.contains("/"))
        XCTAssertFalse(random.contains("="))
    }

    func testServerURLNormalizer() throws {
        XCTAssertEqual(try ServerURLNormalizer.normalize("http://127.0.0.1:8081/"), "http://127.0.0.1:8081")
        XCTAssertEqual(try ServerURLNormalizer.normalize("127.0.0.1:8081"), "http://127.0.0.1:8081")
        XCTAssertEqual(try ServerURLNormalizer.normalize("localhost:8081/"), "http://localhost:8081")
        XCTAssertEqual(try ServerURLNormalizer.normalize("192.168.1.42:8081"), "http://192.168.1.42:8081")
        XCTAssertEqual(try ServerURLNormalizer.normalize("macbook.local:8081"), "http://macbook.local:8081")
        XCTAssertEqual(try ServerURLNormalizer.normalize("blossom.example.com/"), "https://blossom.example.com")

        XCTAssertThrowsError(try ServerURLNormalizer.normalize("   "))
        XCTAssertThrowsError(try ServerURLNormalizer.normalize("ftp://example.com"))
    }

    func testSnakeCaseModelDecodingAndEncoding() throws {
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
              "tags": ["ios", "test"],
              "source": "android",
              "updated_at": 1733760000000,
              "version": 2
            }
          ]
        }
        """
        let listing = try BlossomJSON.decoder.decode(FolderListing.self, from: Data(json.utf8))
        XCTAssertEqual(listing.path, "Inbox/")
        XCTAssertEqual(listing.folders.first?.notesTotal, 3)
        XCTAssertEqual(listing.notes.first?.updatedAt, 1_733_760_000_000)
        XCTAssertEqual(listing.notes.first?.tags, ["ios", "test"])

        let newNote = NewNote(title: "Test", bodyMd: "# Hi", path: "Inbox/", tags: ["ios"], id: nil)
        let encoded = try BlossomJSON.encoder.encode(newNote)
        let obj = try JSONSerialization.jsonObject(with: encoded) as? [String: Any]
        XCTAssertEqual(obj?["body_md"] as? String, "# Hi")
        XCTAssertEqual(obj?["title"] as? String, "Test")
    }

    @MainActor
    func testParseUIColorsFromSettings() throws {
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
        XCTAssertEqual(colors.count, 1)
        XCTAssertNotNil(colors["ui.colors.accent"])
        XCTAssertNil(colors["ui.colors.background"], "Unchanged keys must not override theme")
        XCTAssertNotNil(Color(hexString: "#F28DB2"))
        XCTAssertNotNil(Color(hexString: "#F28DB2CC"))
        XCTAssertNil(Color(hexString: "invalid"))
    }

    func testTagAndTitleHelpers() {
        XCTAssertEqual(BlossomFormatters.parseTags("#ios, swiftui  #ios\nblossom"), ["ios", "swiftui", "blossom"])
        XCTAssertEqual(BlossomFormatters.titleFromBody("# My Heading\nBody"), "My Heading")
        XCTAssertEqual(BlossomFormatters.titleFromBody("https://www.example.com/some/path"), "example.com")
    }

    func testMarkdownParserExtractsBlocksAndFrontmatter() {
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
        XCTAssertEqual(blocks.count, 6)
        XCTAssertEqual(blocks[0], .heading(level: 1, text: "Heading One"))
        XCTAssertEqual(blocks[1], .item(indent: 0, marker: "☑", text: "Done item"))
        XCTAssertEqual(blocks[2], .item(indent: 0, marker: "☐", text: "Open item"))
        XCTAssertEqual(blocks[3], .quote("Quote line"))
        XCTAssertEqual(blocks[4], .code("let x = 1"))
        XCTAssertEqual(blocks[5], .rule)
    }

    @MainActor
    func testOutboxStorePersistsLocally() {
        let tempFile = FileManager.default.temporaryDirectory
            .appendingPathComponent("blossom-outbox-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: tempFile) }

        let auth = AuthManager()
        let api = BlossomAPI(auth: auth)
        let store1 = OutboxStore(api: api, fileURL: tempFile)
        let id = store1.add(title: "Queued", body: "Offline body", folder: "/Inbox/", tags: ["ios"])
        XCTAssertEqual(store1.items.count, 1)
        XCTAssertEqual(store1.items.first?.id, id)
        XCTAssertEqual(store1.items.first?.path, "Inbox/")

        let store2 = OutboxStore(api: api, fileURL: tempFile)
        XCTAssertEqual(store2.items.count, 1)
        XCTAssertEqual(store2.items.first?.title, "Queued")
        store2.remove(id: id)
        XCTAssertTrue(store2.items.isEmpty)
    }

    @MainActor
    func testLiveLocalhostIntegrationIfConfigured() async throws {
        guard let token = ProcessInfo.processInfo.environment["BLOSSOM_LOCAL_TOKEN"], !token.isEmpty else {
            return
        }
        let auth = AuthManager()
        let api = BlossomAPI(auth: auth)
        try await auth.loginWithToken(server: "http://127.0.0.1:8081", token: token)

        let root = try await api.folder(path: "")
        let folderPaths = Set(root.folders.map(\.path))
        XCTAssertTrue(folderPaths.contains("Inbox"))

        let created = try await api.createNote(
            NewNote(title: "iOS Integration Test", bodyMd: "Hello from XCTest", path: "Inbox/", tags: ["xctest"])
        )
        XCTAssertEqual(created.title, "iOS Integration Test")

        let fetched = try await api.note(id: created.id)
        XCTAssertEqual(fetched.bodyMd, "Hello from XCTest")

        let updated = try await api.updateNote(
            id: created.id,
            patch: NotePatch(title: "iOS Integration Updated", bodyMd: "Updated body", path: fetched.path, tags: ["xctest"], version: fetched.version)
        )
        XCTAssertEqual(updated.title, "iOS Integration Updated")
        XCTAssertGreaterThan(updated.version, fetched.version)

        let hits = try await api.search(query: "Integration", scope: "notes")
        XCTAssertTrue(hits.contains { $0.id == created.id })

        let knowledge = try await api.knowledge()
        XCTAssertFalse(knowledge.isEmpty)

        _ = try await api.settingsRawData()

        try await api.deleteNote(id: updated.id, version: updated.version)
        await auth.logout(revoke: false)
    }
}
