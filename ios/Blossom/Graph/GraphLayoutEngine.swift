import Foundation
import Observation
import simd

struct GraphSceneNode: Identifiable, Hashable, Sendable {
    let id: String
    let kind: String
    let label: String
    let detail: String?
    let degree: Int
    let cluster: Int?
    let expired: Bool
    let codeGraphId: String?
    let symbolKey: String?
}

struct GraphSceneEdge: Hashable, Sendable {
    let src: String
    let dst: String
    let relation: String
    let confidence: String?
    let weight: Float
}

struct GraphSceneCluster: Identifiable, Hashable, Sendable {
    let id: Int
    let size: Int
    let label: String
    let center: Bool
}

struct GraphSceneData: Sendable {
    let nodes: [GraphSceneNode]
    let edges: [GraphSceneEdge]
    let clusters: [GraphSceneCluster]
    let rootId: String?
    let truncated: Bool

    static func from(mainGraph: BlossomGraphData) -> GraphSceneData {
        GraphSceneData(
            nodes: mainGraph.nodes.map {
                GraphSceneNode(
                    id: $0.id,
                    kind: $0.kind,
                    label: $0.label,
                    detail: $0.detail,
                    degree: $0.degree,
                    cluster: $0.cluster,
                    expired: $0.expired ?? false,
                    codeGraphId: $0.kind == "code" ? $0.id : nil,
                    symbolKey: nil
                )
            },
            edges: mainGraph.edges.map {
                GraphSceneEdge(src: $0.src, dst: $0.dst, relation: $0.relation, confidence: nil, weight: Float($0.weight))
            },
            clusters: mainGraph.clusters.map {
                GraphSceneCluster(id: $0.id, size: $0.size, label: $0.label, center: $0.center ?? false)
            },
            rootId: mainGraph.root,
            truncated: mainGraph.truncated
        )
    }

    static func from(codeGraph: CodeGraphViewData) -> GraphSceneData {
        let gid = codeGraph.graph.id
        return GraphSceneData(
            nodes: codeGraph.nodes.map {
                let loc = [$0.sourceFile, $0.sourceLocation].compactMap { $0 }.joined(separator: ":")
                return GraphSceneNode(
                    id: $0.id,
                    kind: $0.kind,
                    label: $0.label,
                    detail: loc.isEmpty ? nil : loc,
                    degree: $0.degree,
                    cluster: $0.cluster,
                    expired: false,
                    codeGraphId: gid,
                    symbolKey: $0.id
                )
            },
            edges: codeGraph.edges.map {
                GraphSceneEdge(
                    src: $0.src,
                    dst: $0.dst,
                    relation: $0.relation,
                    confidence: $0.confidence,
                    weight: Float($0.weight)
                )
            },
            clusters: codeGraph.clusters.map {
                GraphSceneCluster(id: $0.id, size: $0.size, label: $0.label, center: $0.center ?? false)
            },
            rootId: nil,
            truncated: codeGraph.truncated
        )
    }
}

struct GraphPresetStyle: Sendable {
    let bgHex: UInt32
    let nodeHex: UInt32
    let selectedHex: UInt32
    let highlightEdgeHex: UInt32
    let labelTextHex: UInt32
    let labelBgHex: UInt32
    let labelBgAlpha: Double
    let glow: Float
    let sizeBase: Float
    let sizePerDegree: Float
    let puffOpacity: Float
    let topicHexes: [UInt32]
    let isLight: Bool

    func topicColor(forClusterId cid: Int?) -> UInt32 {
        guard let cid, !topicHexes.isEmpty else { return nodeHex }
        return topicHexes[abs(cid) % topicHexes.count]
    }
}

enum GraphVisualPresetID: String, CaseIterable, Codable, Identifiable, Sendable {
    case blossom_nebula
    case synth_constellation
    case solar_ring
    case dense_archive
    case drafting_light

    var id: String { rawValue }

    var title: String {
        switch self {
        case .blossom_nebula: return "BLOSSOM NEBULA"
        case .synth_constellation: return "SYNTH CONSTELLATION"
        case .solar_ring: return "SOLAR RING"
        case .dense_archive: return "DENSE ARCHIVE"
        case .drafting_light: return "DRAFTING LIGHT"
        }
    }

    var subtitleKey: String {
        "graph.preset.\(rawValue).sub"
    }

    /// Exact swatch hexes matching `web/src/graphPresets.ts`.
    var swatchHexes: [UInt32] {
        switch self {
        case .blossom_nebula: return [0x0D0F15, 0xFBD3E0, 0xF28DB2, 0x7FD6A4]
        case .synth_constellation: return [0x0C0E14, 0x818CF8, 0x38BDF8, 0x22D37E]
        case .solar_ring: return [0x0D0F15, 0xF2B880, 0x5EC8D8, 0xFFD9A8]
        case .dense_archive: return [0x10131C, 0x8FB8F2, 0x6F7387, 0x7FD6A4]
        case .drafting_light: return [0xF4F1EA, 0x1C2330, 0x3B5BDB, 0x1E8E5A]
        }
    }

    /// Exact visual styling parameters matching `web/src/graphPresets.ts`.
    var style: GraphPresetStyle {
        switch self {
        case .blossom_nebula:
            return GraphPresetStyle(
                bgHex: 0x0D0F15,
                nodeHex: 0xFBD3E0,
                selectedHex: 0xFFFFFF,
                highlightEdgeHex: 0xFFFFFF,
                labelTextHex: 0xF5F7FC,
                labelBgHex: 0x0D0F15,
                labelBgAlpha: 0.88,
                glow: 0.25,
                sizeBase: 1.6,
                sizePerDegree: 0.70,
                puffOpacity: 0.08,
                topicHexes: [0xF28DB2, 0x9D8CF2, 0x5EC8D8, 0xF2B880, 0x7FD6A4, 0xE86F8F, 0x8FB8F2, 0xD9A0E8],
                isLight: false
            )
        case .synth_constellation:
            return GraphPresetStyle(
                bgHex: 0x0C0E14,
                nodeHex: 0xEDF1F8,
                selectedHex: 0x38BDF8,
                highlightEdgeHex: 0x38BDF8,
                labelTextHex: 0xEDF1F8,
                labelBgHex: 0x0C0E14,
                labelBgAlpha: 0.90,
                glow: 0.55,
                sizeBase: 1.9,
                sizePerDegree: 0.75,
                puffOpacity: 0.0,
                topicHexes: [0x818CF8, 0x38BDF8, 0xC084FC, 0x22D37E, 0xF97316, 0xF5B731, 0xF45B69, 0xE2BC7A],
                isLight: false
            )
        case .solar_ring:
            return GraphPresetStyle(
                bgHex: 0x0D0F15,
                nodeHex: 0xFBD3E0,
                selectedHex: 0xFFFFFF,
                highlightEdgeHex: 0xFFFFFF,
                labelTextHex: 0xF5F7FC,
                labelBgHex: 0x0D0F15,
                labelBgAlpha: 0.88,
                glow: 0.22,
                sizeBase: 1.8,
                sizePerDegree: 0.70,
                puffOpacity: 0.09,
                topicHexes: [0xF28DB2, 0x9D8CF2, 0x5EC8D8, 0xF2B880, 0x7FD6A4, 0xE86F8F, 0x8FB8F2, 0xD9A0E8],
                isLight: false
            )
        case .dense_archive:
            return GraphPresetStyle(
                bgHex: 0x10131C,
                nodeHex: 0xD8DEEC,
                selectedHex: 0xFFFFFF,
                highlightEdgeHex: 0xFFFFFF,
                labelTextHex: 0xE8ECF6,
                labelBgHex: 0x10131C,
                labelBgAlpha: 0.88,
                glow: 0.14,
                sizeBase: 1.1,
                sizePerDegree: 0.45,
                puffOpacity: 0.05,
                topicHexes: [0x8FB8F2, 0x6F7387, 0x7FD6A4, 0x9D8CF2, 0x5EC8D8, 0xF2B880, 0xF28DB2, 0xD9A0E8],
                isLight: false
            )
        case .drafting_light:
            return GraphPresetStyle(
                bgHex: 0xF4F1EA,
                nodeHex: 0x1C2330,
                selectedHex: 0x3B5BDB,
                highlightEdgeHex: 0x3B5BDB,
                labelTextHex: 0x141820,
                labelBgHex: 0xF4F1EA,
                labelBgAlpha: 0.90,
                glow: 0.0,
                sizeBase: 1.7,
                sizePerDegree: 0.65,
                puffOpacity: 0.0,
                topicHexes: [0x3B5BDB, 0x1E8E5A, 0x7048E8, 0xC26B14, 0xC92A2A, 0x0C8599, 0x5C7CFA, 0x862E9C],
                isLight: true
            )
        }
    }

    var defaultConfig: GraphVisualConfig {
        switch self {
        case .blossom_nebula:
            return GraphVisualConfig(
                preset: self,
                showClouds: true,
                showThreads: true,
                showLabels: true,
                showEdges: true,
                ringLayout: false,
                nodeScale: 1.0,
                edgeOpacity: 0.18,
                clusterSpacing: 1.0
            )
        case .synth_constellation:
            return GraphVisualConfig(
                preset: self,
                showClouds: false,
                showThreads: true,
                showLabels: true,
                showEdges: true,
                ringLayout: false,
                nodeScale: 1.0,
                edgeOpacity: 0.34,
                clusterSpacing: 1.15
            )
        case .solar_ring:
            return GraphVisualConfig(
                preset: self,
                showClouds: true,
                showThreads: false,
                showLabels: true,
                showEdges: true,
                ringLayout: true,
                nodeScale: 1.0,
                edgeOpacity: 0.15,
                clusterSpacing: 1.35
            )
        case .dense_archive:
            return GraphVisualConfig(
                preset: self,
                showClouds: true,
                showThreads: false,
                showLabels: true,
                showEdges: true,
                ringLayout: false,
                nodeScale: 0.85,
                edgeOpacity: 0.10,
                clusterSpacing: 0.85
            )
        case .drafting_light:
            return GraphVisualConfig(
                preset: self,
                showClouds: false,
                showThreads: false,
                showLabels: true,
                showEdges: true,
                ringLayout: false,
                nodeScale: 1.0,
                edgeOpacity: 0.28,
                clusterSpacing: 1.05
            )
        }
    }
}

struct GraphVisualConfig: Codable, Equatable, Sendable {
    var preset: GraphVisualPresetID
    var showClouds: Bool
    var showThreads: Bool
    var showLabels: Bool
    var showEdges: Bool
    var ringLayout: Bool
    var nodeScale: Float
    var edgeOpacity: Float
    var clusterSpacing: Float

    static let defaultValue = GraphVisualPresetID.blossom_nebula.defaultConfig
}

@Observable
@MainActor
final class GraphVisualSettings {
    var config: GraphVisualConfig {
        didSet {
            save()
        }
    }

    private let defaults: UserDefaults
    private static let key = "blossom.graph_visual_config.v2"

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        if let data = defaults.data(forKey: Self.key),
           let decoded = try? JSONDecoder().decode(GraphVisualConfig.self, from: data) {
            self.config = decoded
        } else {
            self.config = .defaultValue
        }
    }

    func applyPreset(_ preset: GraphVisualPresetID) {
        config = preset.defaultConfig
    }

    func reset() {
        config = config.preset.defaultConfig
    }

    private func save() {
        if let data = try? JSONEncoder().encode(config) {
            defaults.set(data, forKey: Self.key)
        }
    }
}

struct ComputedGraphLayout: Sendable {
    struct Cloud: Sendable {
        let clusterId: Int
        let label: String
        let shortLabel: String
        let size: Int
        let center: SIMD3<Float>
        let radius: Float
    }

    struct Puff: Sendable {
        let position: SIMD3<Float>
        let radius: Float
        let clusterId: Int
        let isThread: Bool
        let secondaryClusterId: Int?
        let alphaScale: Float
    }

    let positions: [String: SIMD3<Float>]
    let clouds: [Cloud]
    let puffs: [Puff]
    let boundingRadius: Float
}

struct GraphHighlightSet: Sendable {
    let selectedId: String
    let nodes: Set<String>
    let edgeIndices: Set<Int>
}

enum GraphLayoutEngine {
    // Cluster placement constants matching web/src/graph/cloudLayout.ts
    private static let ringOverlapFactor: Float = 0.75
    private static let centerClearanceFactor: Float = 1.5

    /// Shortens deep filesystem / Java package paths into crisp readable pill labels.
    static func shortenClusterLabel(_ raw: String) -> String {
        var cleaned = raw.trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        let prefixes = [
            "src/main/java/", "main/java/", "src/test/java/", "test/java/",
            "src/main/", "src/", "java/",
        ]
        for prefix in prefixes where cleaned.hasPrefix(prefix) {
            cleaned = String(cleaned.dropFirst(prefix.count))
            break
        }
        var parts = cleaned.split(separator: "/").map(String.init)
        if parts.count > 2, let first = parts.first, ["dev", "com", "org", "net", "io"].contains(first) {
            parts.removeFirst(min(2, parts.count - 2))
        }
        if parts.count > 2 {
            parts = Array(parts.suffix(2))
        }
        var joined = parts.joined(separator: "/")
        if joined.isEmpty {
            joined = raw
        }
        if joined.count > 22 {
            joined = String(joined.prefix(21)) + "…"
        }
        return joined
    }

    /// Fast deterministic Fibonacci-cluster layout (< 10 ms even at 2,700+ nodes) for instant initial frame.
    static func computeInitialLayout(scene: GraphSceneData, config: GraphVisualConfig) -> ComputedGraphLayout {
        let state = buildInitialPositions(scene: scene, config: config)
        return finalizeLayout(scene: scene, pos: state.positions, config: config)
    }

    /// Full damped force-settled layout matching web cluster spacing, per-node nebula puffs, and gas threads.
    static func computeLayout(scene: GraphSceneData, config: GraphVisualConfig) -> ComputedGraphLayout {
        let n = scene.nodes.count
        guard n > 0 else {
            return ComputedGraphLayout(positions: [:], clouds: [], puffs: [], boundingRadius: 60)
        }

        let state = buildInitialPositions(scene: scene, config: config)
        var pos = state.positions
        var vel = [SIMD3<Float>](repeating: .zero, count: n)

        var idToIndex: [String: Int] = Dictionary(minimumCapacity: n)
        for (i, node) in scene.nodes.enumerated() {
            idToIndex[node.id] = i
        }

        var edgePairs: [(Int, Int, Float)] = []
        edgePairs.reserveCapacity(scene.edges.count)
        for e in scene.edges {
            if let a = idToIndex[e.src], let b = idToIndex[e.dst], a != b {
                edgePairs.append((a, b, max(0.2, e.weight)))
            }
        }

        let iterations = n > 1200 ? 22 : 44
        let targetLen: Float = 11.0 * config.clusterSpacing
        let cohesionStrength: Float = 0.11
        let springStrength: Float = 0.032
        let repulsionStrength: Float = n > 800 ? 70.0 : 125.0
        let sampleStride = max(1, n / 42)

        for iter in 0..<iterations {
            let cooling = 1.0 - Float(iter) / Float(iterations + 4)

            for (i, node) in scene.nodes.enumerated() {
                if let rootId = scene.rootId, node.id == rootId { continue }
                let anchor = state.clusterCenters[node.cluster ?? -1] ?? .zero
                vel[i] += (anchor - pos[i]) * cohesionStrength * cooling
            }

            for (a, b, w) in edgePairs {
                let delta = pos[b] - pos[a]
                let dist = max(0.01, simd_length(delta))
                let sameCluster = scene.nodes[a].cluster == scene.nodes[b].cluster
                let effSpring = sameCluster ? springStrength : springStrength * 0.18
                let force = (delta / dist) * ((dist - targetLen) * effSpring * min(w, 2.0) * cooling)
                vel[a] += force
                vel[b] -= force
            }

            for i in 0..<n {
                var rep = SIMD3<Float>.zero
                var j = (iter + i) % sampleStride
                while j < n {
                    if j != i {
                        let d = pos[i] - pos[j]
                        let distSq = max(4.0, simd_length_squared(d))
                        if distSq < 2200.0 {
                            rep += d * (repulsionStrength / (distSq * sqrt(distSq)))
                        }
                    }
                    j += sampleStride
                }
                vel[i] += rep * cooling * Float(sampleStride) * 0.10
            }

            for i in 0..<n {
                if let rootId = scene.rootId, scene.nodes[i].id == rootId {
                    pos[i] = .zero
                    continue
                }
                vel[i] *= 0.70
                let speed = simd_length(vel[i])
                if speed > 10.0 {
                    vel[i] *= (10.0 / speed)
                }
                pos[i] += vel[i]
            }
        }

        return finalizeLayout(scene: scene, pos: pos, config: config)
    }

    static func computeHighlight(scene: GraphSceneData, selectedId: String) -> GraphHighlightSet {
        var nodes: Set<String> = [selectedId]
        var edgeIndices: Set<Int> = []
        var hop1: Set<String> = []

        for (idx, e) in scene.edges.enumerated() {
            if e.src == selectedId {
                nodes.insert(e.dst)
                hop1.insert(e.dst)
                edgeIndices.insert(idx)
            } else if e.dst == selectedId {
                nodes.insert(e.src)
                hop1.insert(e.src)
                edgeIndices.insert(idx)
            }
        }

        var hop2Count = 0
        for (idx, e) in scene.edges.enumerated() where e.relation != "similar" {
            if hop1.contains(e.src) && !nodes.contains(e.dst) {
                nodes.insert(e.dst)
                edgeIndices.insert(idx)
                hop2Count += 1
            } else if hop1.contains(e.dst) && !nodes.contains(e.src) {
                nodes.insert(e.src)
                edgeIndices.insert(idx)
                hop2Count += 1
            }
            if hop2Count >= 24 { break }
        }

        return GraphHighlightSet(selectedId: selectedId, nodes: nodes, edgeIndices: edgeIndices)
    }

    // MARK: - Private Cluster Placement, Puffs & Gas Threads (web cloudLayout.ts + nebula.ts)

    private struct InitialState {
        let positions: [SIMD3<Float>]
        let clusterCenters: [Int: SIMD3<Float>]
    }

    private static func clusterCloudRadius(size: Int, spacing: Float) -> Float {
        (15.0 + 10.0 * Float(cbrt(Double(max(size, 1))))) * spacing
    }

    private static func buildInitialPositions(scene: GraphSceneData, config: GraphVisualConfig) -> InitialState {
        let n = scene.nodes.count
        guard n > 0 else {
            return InitialState(positions: [], clusterCenters: [:])
        }

        let sortedClusters = scene.clusters.sorted { $0.size > $1.size }
        let clusterSizeById = Dictionary(uniqueKeysWithValues: sortedClusters.map { ($0.id, $0.size) })

        var clusterCenters: [Int: SIMD3<Float>] = [:]
        let centerCluster = sortedClusters.first { $0.center }
        let centerRadius = centerCluster.map { clusterCloudRadius(size: $0.size, spacing: config.clusterSpacing) } ?? 0
        if let centerCluster {
            clusterCenters[centerCluster.id] = .zero
        }

        let nonCenter = sortedClusters.filter { !$0.center }
        let ringList = nonCenter.enumerated().map { (idx, cluster) -> (Int, Float) in
            let r = clusterCloudRadius(size: cluster.size, spacing: config.clusterSpacing)
            return (cluster.id, r)
        }

        // Circumference packing matching web/src/graph/cloudLayout.ts placeRingClusters()
        let ringRadiiSum = ringList.reduce(Float(0)) { $0 + 2.0 * $1.1 * ringOverlapFactor }
        let minCircumference = max(ringRadiiSum, Float(max(nonCenter.count, 1)) * 28.0 * config.clusterSpacing)
        let clearance = centerRadius > 0 ? centerRadius * centerClearanceFactor : 0
        let baseOrbitRadius = max(minCircumference / (2.0 * Float.pi), clearance, 42.0 * config.clusterSpacing)

        let m = ringList.count
        var angleCursor: Float = 0
        let totalSpan = max(ringList.reduce(Float(0)) { $0 + $1.1 }, 1.0)

        for (i, entry) in ringList.enumerated() {
            let (cid, r) = entry
            let theta: Float
            if config.ringLayout {
                theta = (Float(i) / Float(max(m, 1))) * 2.0 * Float.pi
            } else {
                let weight = max(r, 8.0) / totalSpan
                theta = angleCursor + weight * Float.pi
                angleCursor += weight * 2.0 * Float.pi
            }

            let radiusScale: Float = (!config.ringLayout && m > 7 && i % 2 == 1) ? 1.24 : 1.0
            let orbit = baseOrbitRadius * radiusScale
            let zJitter: Float = config.ringLayout
                ? sin(theta * 2.0) * orbit * 0.16
                : (hash01(UInt32(abs(cid) &+ 17)) - 0.5) * orbit * 0.65
            let yFactor: Float = config.ringLayout ? 0.85 : 1.12
            let xFactor: Float = config.ringLayout ? 1.0 : 0.88

            clusterCenters[cid] = SIMD3<Float>(
                cos(theta) * orbit * xFactor,
                sin(theta) * orbit * yFactor * 0.72,
                zJitter
            )
        }

        var pos = [SIMD3<Float>](repeating: .zero, count: n)
        var clusterLocalIndex: [Int: Int] = [:]
        let fallbackSize = max(4, n / max(sortedClusters.count, 1))

        for (i, node) in scene.nodes.enumerated() {
            if let rootId = scene.rootId, node.id == rootId {
                pos[i] = .zero
                continue
            }
            let cid = node.cluster ?? -1
            let anchor = clusterCenters[cid] ?? .zero
            let localIdx = clusterLocalIndex[cid, default: 0]
            clusterLocalIndex[cid] = localIdx + 1

            let cSize = max(1, clusterSizeById[cid] ?? fallbackSize)
            let spread = clusterCloudRadius(size: cSize, spacing: config.clusterSpacing) * 0.72
            let frac = (Float(localIdx % max(cSize, 1)) + 0.5) / Float(max(cSize, 1))
            let phi = acos(max(-1.0, min(1.0, 1.0 - 2.0 * frac)))
            let theta = 2.3999632 * Float(i + 1)
            let radial = spread * (0.30 + 0.70 * sqrt(frac))
            pos[i] = anchor + SIMD3<Float>(
                radial * sin(phi) * cos(theta),
                radial * cos(phi),
                radial * sin(phi) * sin(theta)
            )
        }

        return InitialState(positions: pos, clusterCenters: clusterCenters)
    }

    private static func finalizeLayout(
        scene: GraphSceneData,
        pos: [SIMD3<Float>],
        config: GraphVisualConfig
    ) -> ComputedGraphLayout {
        let n = scene.nodes.count
        var positions: [String: SIMD3<Float>] = Dictionary(minimumCapacity: n)
        var maxDist: Float = 25.0
        var clusterSum: [Int: SIMD3<Float>] = [:]
        var clusterNodeIndices: [Int: [Int]] = [:]

        for (i, node) in scene.nodes.enumerated() {
            let p = pos[i]
            positions[node.id] = p
            maxDist = max(maxDist, simd_length(p))
            if let cid = node.cluster {
                clusterSum[cid, default: .zero] += p
                clusterNodeIndices[cid, default: []].append(i)
            }
        }

        let sortedClusters = scene.clusters.sorted { $0.size > $1.size }
        var clouds: [ComputedGraphLayout.Cloud] = []
        var cloudCenters: [Int: SIMD3<Float>] = [:]
        var cloudSpreads: [Int: Float] = [:]

        for cluster in sortedClusters {
            guard let indices = clusterNodeIndices[cluster.id], !indices.isEmpty,
                  let sum = clusterSum[cluster.id] else { continue }
            let center = sum / Float(indices.count)
            var avgDist: Float = 0
            for idx in indices {
                avgDist += simd_distance(pos[idx], center)
            }
            avgDist /= Float(indices.count)
            let spread = max(14.0, avgDist * 1.15)
            cloudCenters[cluster.id] = center
            cloudSpreads[cluster.id] = spread
            clouds.append(
                ComputedGraphLayout.Cloud(
                    clusterId: cluster.id,
                    label: cluster.label,
                    shortLabel: shortenClusterLabel(cluster.label),
                    size: cluster.size,
                    center: center,
                    radius: spread
                )
            )
        }

        // Per-node nebula puffs matching web/src/graph/nebula.ts TopicOverlay
        var puffs: [ComputedGraphLayout.Puff] = []
        let activeClusterCount = max(clouds.count, 1)
        let perClusterMax = min(24, max(6, Int(round(200.0 / Double(activeClusterCount)))))

        for cloud in clouds {
            guard let indices = clusterNodeIndices[cloud.clusterId], !indices.isEmpty else { continue }
            let stride = max(1, indices.count / perClusterMax)
            let spread = cloudSpreads[cloud.clusterId] ?? cloud.radius
            var emitted = 0
            var cursor = 0
            while cursor < indices.count && emitted < perClusterMax {
                let nodeIdx = indices[cursor]
                let node = scene.nodes[nodeIdx]
                let h = hashString01(node.id)
                let puffRadius = spread * 1.25 * (0.72 + 0.45 * h)
                puffs.append(
                    ComputedGraphLayout.Puff(
                        position: pos[nodeIdx],
                        radius: puffRadius,
                        clusterId: cloud.clusterId,
                        isThread: false,
                        secondaryClusterId: nil,
                        alphaScale: 1.0
                    )
                )
                emitted += 1
                cursor += stride
            }
        }

        // Inter-cluster gas threads matching web/src/graph/nebula.ts TopicOverlay
        var nodeCluster: [String: Int] = Dictionary(minimumCapacity: n)
        for node in scene.nodes {
            if let cid = node.cluster {
                nodeCluster[node.id] = cid
            }
        }

        struct ClusterPair: Hashable {
            let a: Int
            let b: Int
        }
        var pairCounts: [ClusterPair: Int] = [:]
        for e in scene.edges {
            guard let ca = nodeCluster[e.src], let cb = nodeCluster[e.dst], ca != cb else { continue }
            let key = ca < cb ? ClusterPair(a: ca, b: cb) : ClusterPair(a: cb, b: ca)
            pairCounts[key, default: 0] += 1
        }

        let topPairs = pairCounts
            .filter { $0.value >= 2 }
            .sorted { $0.value > $1.value }
            .prefix(24)

        for (pair, count) in topPairs {
            guard let cA = cloudCenters[pair.a], let cB = cloudCenters[pair.b] else { continue }
            let dist = simd_distance(cA, cB)
            guard dist > 1.0 else { continue }
            let spreadA = cloudSpreads[pair.a] ?? 18.0
            let spreadB = cloudSpreads[pair.b] ?? 18.0
            let strength = min(1.0, Float(log2(Double(count) + 1.0) / 4.0))
            let steps = 5
            for s in 1...steps {
                let t = Float(s) / Float(steps + 1)
                let p = simd_mix(cA, cB, SIMD3<Float>(repeating: t))
                let midRadius = (spreadA * (1.0 - t) + spreadB * t) * 0.72
                puffs.append(
                    ComputedGraphLayout.Puff(
                        position: p,
                        radius: midRadius,
                        clusterId: t < 0.5 ? pair.a : pair.b,
                        isThread: true,
                        secondaryClusterId: t < 0.5 ? pair.b : pair.a,
                        alphaScale: strength
                    )
                )
            }
        }

        return ComputedGraphLayout(positions: positions, clouds: clouds, puffs: puffs, boundingRadius: maxDist)
    }

    private static func hashString01(_ s: String) -> Float {
        var h: UInt32 = 2_166_136_261
        for byte in s.utf8 {
            h ^= UInt32(byte)
            h = h &* 16_777_619
        }
        return Float(h % 1000) / 1000.0
    }

    private static func hash01(_ value: UInt32) -> Float {
        var h = value ^ 2_166_136_261
        h = (h ^ (h >> 15)) &* 2_246_822_519
        h = (h ^ (h >> 13)) &* 3_266_489_917
        h ^= h >> 16
        return Float(h % 1000) / 1000.0
    }
}
