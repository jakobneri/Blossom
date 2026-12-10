import Foundation
import Observation

/// In-memory stale-while-revalidate (SWR) cache and 1-hop subfolder prefetcher for instant navigation.
@Observable
@MainActor
final class BlossomCache {
    private(set) var folders: [String: FolderListing] = [:]
    private(set) var notes: [String: Note] = [:]
    private(set) var knowledge: [Knowledge]?
    private(set) var mainGraph: GraphSceneData?
    private(set) var codeGraphs: [CodeGraphSummary]?
    private(set) var codeGraphScenes: [String: GraphSceneData] = [:]
    private(set) var layouts: [String: ComputedGraphLayout] = [:]

    private var inFlightFolders: Set<String> = []
    private var warmTask: Task<Void, Never>?

    func folder(path: String) -> FolderListing? {
        folders[path]
    }

    func setFolder(_ listing: FolderListing, path: String) {
        folders[path] = listing
    }

    func invalidateFolder(path: String) {
        folders.removeValue(forKey: path)
    }

    func invalidateAllFolders() {
        folders.removeAll()
        mainGraph = nil
        layouts = layouts.filter { $0.key.hasPrefix("code:") }
    }

    func note(id: String) -> Note? {
        notes[id]
    }

    func setNote(_ note: Note) {
        notes[note.id] = note
    }

    func removeNote(id: String) {
        notes.removeValue(forKey: id)
    }

    func setKnowledge(_ items: [Knowledge]) {
        knowledge = items
    }

    func removeKnowledge(id: String) {
        knowledge?.removeAll { $0.id == id }
    }

    func setMainGraph(_ scene: GraphSceneData) {
        mainGraph = scene
    }

    func setCodeGraphs(_ graphs: [CodeGraphSummary]) {
        codeGraphs = graphs
    }

    func codeGraphScene(id: String) -> GraphSceneData? {
        codeGraphScenes[id]
    }

    func setCodeGraphScene(_ scene: GraphSceneData, id: String) {
        codeGraphScenes[id] = scene
    }

    func layout(key: String) -> ComputedGraphLayout? {
        layouts[key]
    }

    func setLayout(_ layout: ComputedGraphLayout, key: String) {
        layouts[key] = layout
    }

    func clear() {
        warmTask?.cancel()
        warmTask = nil
        folders.removeAll()
        notes.removeAll()
        knowledge = nil
        mainGraph = nil
        codeGraphs = nil
        codeGraphScenes.removeAll()
        layouts.removeAll()
        inFlightFolders.removeAll()
    }

    /// Lazily prefetches immediate child folders so clicking a subfolder renders on frame 1.
    func prefetchSubfolders(of listing: FolderListing, api: BlossomAPI) {
        let targets = listing.folders
            .map(\.path)
            .filter { folders[$0] == nil && !inFlightFolders.contains($0) }
            .prefix(12)
        guard !targets.isEmpty else { return }

        let targetList = Array(targets)
        for path in targetList {
            inFlightFolders.insert(path)
        }

        Task { [weak self] in
            await withTaskGroup(of: (String, FolderListing?).self) { group in
                for childPath in targetList {
                    group.addTask {
                        let fetched = try? await api.folder(path: childPath)
                        return (childPath, fetched)
                    }
                }
                for await (childPath, fetched) in group {
                    guard let self else { continue }
                    self.inFlightFolders.remove(childPath)
                    if let fetched {
                        self.folders[childPath] = fetched
                    }
                }
            }
        }
    }

    /// Warms root folder, immediate children, code graph list, and main graph right after login.
    func warmSession(api: BlossomAPI) {
        warmTask?.cancel()
        warmTask = Task { [weak self] in
            async let rootListing = try? api.folder(path: "")
            async let graphs = try? api.codeGraphs()
            async let rawMainGraph = try? api.graph()

            let (root, cg, gm) = await (rootListing, graphs, rawMainGraph)
            guard !Task.isCancelled, let self else { return }

            if let root {
                self.folders[""] = root
                self.prefetchSubfolders(of: root, api: api)
            }
            if let cg {
                self.codeGraphs = cg
            }
            if let gm {
                let scene = GraphSceneData.from(mainGraph: gm)
                self.mainGraph = scene
            }
        }
    }
}
