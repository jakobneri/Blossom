import Foundation
import Network
import Observation

@Observable
@MainActor
final class OutboxStore {
    private(set) var items: [OutboxNote] = []
    private(set) var isFlushing = false

    private let fileURL: URL
    private let api: BlossomAPI
    private var monitor: NWPathMonitor?

    init(api: BlossomAPI, fileURL: URL? = nil) {
        self.api = api
        if let fileURL {
            self.fileURL = fileURL
        } else {
            let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
                ?? FileManager.default.temporaryDirectory
            let dir = support.appendingPathComponent("Blossom", isDirectory: true)
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            self.fileURL = dir.appendingPathComponent("outbox.json")
        }
        load()
    }

    func startMonitoring() {
        guard monitor == nil else { return }
        let m = NWPathMonitor()
        m.pathUpdateHandler = { [weak self] path in
            guard path.status == .satisfied else { return }
            Task { @MainActor [weak self] in
                await self?.flush()
            }
        }
        m.start(queue: DispatchQueue(label: "com.n3ri.blossom.outbox.network"))
        monitor = m
    }

    func add(title: String, body: String, folder: String?, tags: [String]) -> String {
        let id = UUIDv7.generate()
        let cleanedFolder = folder?.trimmingCharacters(in: CharacterSet(charactersIn: "/ \n\t"))
        let path: String? = (cleanedFolder?.isEmpty == false) ? "\(cleanedFolder!)/" : nil
        let note = OutboxNote(
            id: id,
            title: title,
            body: body,
            path: path,
            tags: tags,
            createdAtMs: Int64(Date().timeIntervalSince1970 * 1000),
            attempts: 0,
            lastError: nil
        )
        items.append(note)
        save()
        Task { @MainActor in
            await flush()
        }
        return id
    }

    func remove(id: String) {
        items.removeAll { $0.id == id }
        save()
    }

    func flush() async {
        guard !isFlushing, !items.isEmpty else { return }
        isFlushing = true
        defer { isFlushing = false }

        let snapshot = items
        for item in snapshot {
            do {
                _ = try await api.createNote(
                    NewNote(
                        title: item.title,
                        bodyMd: item.body,
                        path: item.path,
                        tags: item.tags,
                        id: item.id
                    )
                )
                items.removeAll { $0.id == item.id }
                save()
            } catch let error as BlossomError {
                switch error {
                case .notLoggedIn:
                    markFailure(id: item.id, message: L10n.string("error.unauthorized"))
                    return
                case .network:
                    markFailure(id: item.id, message: L10n.string("error.network"))
                    return
                case .http(let status, _, _, _):
                    markFailure(id: item.id, message: error.localizedDescription)
                    if status >= 500 || status == 408 || status == 429 {
                        return
                    }
                default:
                    markFailure(id: item.id, message: error.localizedDescription)
                }
            } catch {
                markFailure(id: item.id, message: error.localizedDescription)
                return
            }
        }
    }

    private func markFailure(id: String, message: String) {
        guard let idx = items.firstIndex(where: { $0.id == id }) else { return }
        items[idx].attempts += 1
        items[idx].lastError = message
        save()
    }

    private func load() {
        guard let data = try? Data(contentsOf: fileURL),
              let decoded = try? JSONDecoder().decode([OutboxNote].self, from: data) else {
            items = []
            return
        }
        items = decoded
    }

    private func save() {
        guard let data = try? JSONEncoder().encode(items) else { return }
        try? data.write(to: fileURL, options: .atomic)
    }
}
