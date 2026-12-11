import Foundation
import MetalKit
import SwiftUI
import simd

struct ProjectedGraphLabel: Identifiable, Equatable, Sendable {
    let id: String
    let text: String
    let point: CGPoint
    let isSelected: Bool
    let accentHex: UInt32
    let clusterSize: Int
}

private struct MetalGraphUniforms {
    var viewProj: simd_float4x4
    var cameraRight: SIMD4<Float>
    var cameraUp: SIMD4<Float>
    var cameraForward: SIMD4<Float>
    var params: SIMD4<Float>
}

private struct MetalNodeInstance {
    var positionAndRadius: SIMD4<Float>
    var color: SIMD4<Float>
    var glowAndFlags: SIMD4<Float> // x = emissive, y = dimFactor
    var flags: SIMD4<UInt32>       // x = shapeKind, y = highlightState
}

private struct MetalCloudInstance {
    var positionAndRadius: SIMD4<Float>
    var color: SIMD4<Float>
}

private struct MetalEdgeVertex {
    var position: SIMD4<Float>
    var color: SIMD4<Float>
}

@MainActor
final class MetalGraphRenderer: NSObject, MTKViewDelegate {
    let device: MTLDevice?
    private let commandQueue: MTLCommandQueue?
    private let cloudPipeline: MTLRenderPipelineState?
    private let edgePipeline: MTLRenderPipelineState?
    private let nodePipeline: MTLRenderPipelineState?
    private let depthReadWriteState: MTLDepthStencilState?
    private let depthReadOnlyState: MTLDepthStencilState?

    private weak var mtkView: MTKView?
    private var isViewActive = false
    private var needsRedraw = true

    private var nodeBuffer: MTLBuffer?
    private var nodeCount: Int = 0
    private var cloudBuffer: MTLBuffer?
    private var cloudCount: Int = 0
    private var edgeBuffer: MTLBuffer?
    private var edgeVertexCount: Int = 0

    private var sceneData = GraphSceneData(nodes: [], edges: [], clusters: [], rootId: nil, truncated: false)
    private var layout = ComputedGraphLayout(positions: [:], clouds: [], puffs: [], boundingRadius: 80)
    private var highlight: GraphHighlightSet?
    private var visualConfig: GraphVisualConfig = .defaultValue
    private var palette: TerminalPalette = .synthTerminal

    // Orbit camera state
    private var yaw: Float = 0.6
    private var pitch: Float = 0.28
    private var distance: Float = 220.0
    private var center: SIMD3<Float> = .zero

    private var targetYaw: Float = 0.6
    private var targetPitch: Float = 0.28
    private var targetDistance: Float = 220.0
    private var targetCenter: SIMD3<Float> = .zero

    private(set) var hasUserInteracted = false
    private var lastViewportSize: CGSize = .zero
    private var lastEmittedLabels: [ProjectedGraphLabel] = []
    var onLabelsUpdated: (([ProjectedGraphLabel]) -> Void)?

    override init() {
        let dev = MTLCreateSystemDefaultDevice()
        self.device = dev
        self.commandQueue = dev?.makeCommandQueue()

        if let dev, let library = dev.makeDefaultLibrary() {
            let colorFormat: MTLPixelFormat = .bgra8Unorm
            let depthFormat: MTLPixelFormat = .depth32Float

            let cloudDesc = MTLRenderPipelineDescriptor()
            cloudDesc.vertexFunction = library.makeFunction(name: "cloudVertex")
            cloudDesc.fragmentFunction = library.makeFunction(name: "cloudFragment")
            cloudDesc.colorAttachments[0].pixelFormat = colorFormat
            cloudDesc.colorAttachments[0].isBlendingEnabled = true
            cloudDesc.colorAttachments[0].rgbBlendOperation = .add
            cloudDesc.colorAttachments[0].alphaBlendOperation = .add
            cloudDesc.colorAttachments[0].sourceRGBBlendFactor = .sourceAlpha
            cloudDesc.colorAttachments[0].destinationRGBBlendFactor = .oneMinusSourceAlpha
            cloudDesc.colorAttachments[0].sourceAlphaBlendFactor = .one
            cloudDesc.colorAttachments[0].destinationAlphaBlendFactor = .oneMinusSourceAlpha
            cloudDesc.depthAttachmentPixelFormat = depthFormat
            self.cloudPipeline = try? dev.makeRenderPipelineState(descriptor: cloudDesc)

            let edgeDesc = MTLRenderPipelineDescriptor()
            edgeDesc.vertexFunction = library.makeFunction(name: "edgeVertex")
            edgeDesc.fragmentFunction = library.makeFunction(name: "edgeFragment")
            edgeDesc.colorAttachments[0].pixelFormat = colorFormat
            edgeDesc.colorAttachments[0].isBlendingEnabled = true
            edgeDesc.colorAttachments[0].rgbBlendOperation = .add
            edgeDesc.colorAttachments[0].alphaBlendOperation = .add
            edgeDesc.colorAttachments[0].sourceRGBBlendFactor = .sourceAlpha
            edgeDesc.colorAttachments[0].destinationRGBBlendFactor = .oneMinusSourceAlpha
            edgeDesc.colorAttachments[0].sourceAlphaBlendFactor = .one
            edgeDesc.colorAttachments[0].destinationAlphaBlendFactor = .oneMinusSourceAlpha
            edgeDesc.depthAttachmentPixelFormat = depthFormat
            self.edgePipeline = try? dev.makeRenderPipelineState(descriptor: edgeDesc)

            let nodeDesc = MTLRenderPipelineDescriptor()
            nodeDesc.vertexFunction = library.makeFunction(name: "nodeVertex")
            nodeDesc.fragmentFunction = library.makeFunction(name: "nodeFragment")
            nodeDesc.colorAttachments[0].pixelFormat = colorFormat
            nodeDesc.colorAttachments[0].isBlendingEnabled = true
            nodeDesc.colorAttachments[0].rgbBlendOperation = .add
            nodeDesc.colorAttachments[0].alphaBlendOperation = .add
            nodeDesc.colorAttachments[0].sourceRGBBlendFactor = .sourceAlpha
            nodeDesc.colorAttachments[0].destinationRGBBlendFactor = .oneMinusSourceAlpha
            nodeDesc.colorAttachments[0].sourceAlphaBlendFactor = .one
            nodeDesc.colorAttachments[0].destinationAlphaBlendFactor = .oneMinusSourceAlpha
            nodeDesc.depthAttachmentPixelFormat = depthFormat
            self.nodePipeline = try? dev.makeRenderPipelineState(descriptor: nodeDesc)

            let rwDepth = MTLDepthStencilDescriptor()
            rwDepth.depthCompareFunction = .lessEqual
            rwDepth.isDepthWriteEnabled = true
            self.depthReadWriteState = dev.makeDepthStencilState(descriptor: rwDepth)

            let roDepth = MTLDepthStencilDescriptor()
            roDepth.depthCompareFunction = .lessEqual
            roDepth.isDepthWriteEnabled = false
            self.depthReadOnlyState = dev.makeDepthStencilState(descriptor: roDepth)
        } else {
            self.cloudPipeline = nil
            self.edgePipeline = nil
            self.nodePipeline = nil
            self.depthReadWriteState = nil
            self.depthReadOnlyState = nil
        }

        super.init()
    }

    var isSupported: Bool {
        device != nil && commandQueue != nil && nodePipeline != nil
    }

    func attach(view: MTKView) {
        mtkView = view
        view.isPaused = !(isViewActive && needsRedraw)
    }

    func setActive(_ active: Bool) {
        isViewActive = active
        if active {
            requestRedraw()
        } else {
            mtkView?.isPaused = true
        }
    }

    func requestRedraw() {
        needsRedraw = true
        if isViewActive {
            mtkView?.isPaused = false
        }
    }

    func configure(
        scene: GraphSceneData,
        layout: ComputedGraphLayout,
        highlight: GraphHighlightSet?,
        config: GraphVisualConfig,
        palette: TerminalPalette,
        fitCamera: Bool = false
    ) {
        self.sceneData = scene
        self.layout = layout
        self.highlight = highlight
        self.visualConfig = config
        self.palette = palette

        if fitCamera {
            fitToGraph(animated: false, userInitiated: false)
        }
        rebuildBuffers()
        lastEmittedLabels = []
        requestRedraw()
    }

    func updateStyle(highlight: GraphHighlightSet?, config: GraphVisualConfig, palette: TerminalPalette) {
        self.highlight = highlight
        self.visualConfig = config
        self.palette = palette
        rebuildBuffers()
        lastEmittedLabels = []
        requestRedraw()
    }

    func fitToGraph(animated: Bool = true, userInitiated: Bool = true) {
        if userInitiated {
            hasUserInteracted = true
        }
        let d = max(96.0, layout.boundingRadius * 2.15)
        targetCenter = .zero
        targetDistance = d
        if !animated {
            center = .zero
            distance = d
            yaw = targetYaw
            pitch = targetPitch
        }
        requestRedraw()
    }

    func focusNode(id: String) {
        guard let pos = layout.positions[id] else { return }
        targetCenter = pos
        targetDistance = min(max(36.0, layout.boundingRadius * 0.35), 86.0)
        requestRedraw()
    }

    func orbit(deltaX: Float, deltaY: Float) {
        hasUserInteracted = true
        targetYaw -= deltaX * 0.0075
        targetPitch = max(-1.42, min(1.42, targetPitch + deltaY * 0.0075))
        yaw = targetYaw
        pitch = targetPitch
        requestRedraw()
    }

    func pan(deltaX: Float, deltaY: Float) {
        hasUserInteracted = true
        let vectors = cameraVectors()
        let speed = max(0.08, distance * 0.0014)
        let delta = (-vectors.right * deltaX + vectors.up * deltaY) * speed
        targetCenter += delta
        center = targetCenter
        requestRedraw()
    }

    func zoom(scale: Float) {
        hasUserInteracted = true
        let clamped = max(0.5, min(2.0, scale))
        targetDistance = max(18.0, min(1800.0, targetDistance / clamped))
        distance = targetDistance
        requestRedraw()
    }

    func hitTest(point: CGPoint, viewportSize: CGSize) -> String? {
        guard viewportSize.width > 1, viewportSize.height > 1 else { return nil }
        let vp = viewProjectionMatrix(viewportSize: viewportSize)
        var bestId: String?
        var bestDepth: Float = .greatestFiniteMagnitude

        for node in sceneData.nodes {
            guard let worldPos = layout.positions[node.id] else { continue }
            let clip = vp * SIMD4<Float>(worldPos, 1.0)
            guard clip.w > 0.001 else { continue }
            let ndc = SIMD3<Float>(clip.x, clip.y, clip.z) / clip.w
            guard ndc.z >= -1.0, ndc.z <= 1.0 else { continue }

            let sx = CGFloat((ndc.x * 0.5 + 0.5)) * viewportSize.width
            let sy = CGFloat((-ndc.y * 0.5 + 0.5)) * viewportSize.height
            let dx = sx - point.x
            let dy = sy - point.y
            let distPx = sqrt(dx * dx + dy * dy)
            let radiusWorld = nodeWorldRadius(for: node) * visualConfig.nodeScale
            let approxPx = max(18.0, min(40.0, CGFloat(radiusWorld * Float(viewportSize.height) / max(clip.w, 1.0))))
            if distPx <= approxPx && clip.w < bestDepth {
                bestDepth = clip.w
                bestId = node.id
            }
        }
        return bestId
    }

    // MARK: - MTKViewDelegate

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {
        lastViewportSize = size
        requestRedraw()
    }

    func draw(in view: MTKView) {
        guard isViewActive,
              let queue = self.commandQueue,
              let passDescriptor = view.currentRenderPassDescriptor,
              let drawable = view.currentDrawable else {
            return
        }

        // Smooth camera easing
        let dYaw = targetYaw - yaw
        let dPitch = targetPitch - pitch
        let dDist = targetDistance - distance
        let dCenter = targetCenter - center
        let maxDelta = max(abs(dYaw), abs(dPitch), abs(dDist) * 0.02, simd_length(dCenter) * 0.02)

        yaw += dYaw * 0.16
        pitch += dPitch * 0.16
        distance += dDist * 0.16
        center += dCenter * 0.16

        let style = visualConfig.preset.style
        let bg = rgba(hex: style.bgHex, alpha: 1.0)
        passDescriptor.colorAttachments[0].clearColor = MTLClearColor(
            red: Double(bg.x),
            green: Double(bg.y),
            blue: Double(bg.z),
            alpha: 1.0
        )
        passDescriptor.colorAttachments[0].loadAction = .clear
        passDescriptor.depthAttachment.clearDepth = 1.0

        let viewSize = view.bounds.size
        guard viewSize.width > 1, viewSize.height > 1 else { return }

        let vectors = cameraVectors()
        let vp = viewProjectionMatrix(viewportSize: viewSize)
        var uniforms = MetalGraphUniforms(
            viewProj: vp,
            cameraRight: SIMD4<Float>(vectors.right, 0),
            cameraUp: SIMD4<Float>(vectors.up, 0),
            cameraForward: SIMD4<Float>(vectors.forward, 0),
            params: SIMD4<Float>(visualConfig.nodeScale, Float(CACurrentMediaTime().truncatingRemainder(dividingBy: 1000)), 0, 0)
        )

        guard let cmd = queue.makeCommandBuffer(),
              let encoder = cmd.makeRenderCommandEncoder(descriptor: passDescriptor) else {
            return
        }

        if let cloudPipeline, let cloudBuffer, cloudCount > 0 {
            encoder.setRenderPipelineState(cloudPipeline)
            if let ro = depthReadOnlyState { encoder.setDepthStencilState(ro) }
            encoder.setVertexBytes(&uniforms, length: MemoryLayout<MetalGraphUniforms>.stride, index: 0)
            encoder.setVertexBuffer(cloudBuffer, offset: 0, index: 1)
            encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: cloudCount)
        }

        if visualConfig.showEdges, let edgePipeline, let edgeBuffer, edgeVertexCount > 0 {
            encoder.setRenderPipelineState(edgePipeline)
            if let ro = depthReadOnlyState { encoder.setDepthStencilState(ro) }
            encoder.setVertexBytes(&uniforms, length: MemoryLayout<MetalGraphUniforms>.stride, index: 0)
            encoder.setVertexBuffer(edgeBuffer, offset: 0, index: 1)
            encoder.drawPrimitives(type: .line, vertexStart: 0, vertexCount: edgeVertexCount)
        }

        if let nodePipeline, let nodeBuffer, nodeCount > 0 {
            encoder.setRenderPipelineState(nodePipeline)
            if let rw = depthReadWriteState { encoder.setDepthStencilState(rw) }
            encoder.setVertexBytes(&uniforms, length: MemoryLayout<MetalGraphUniforms>.stride, index: 0)
            encoder.setVertexBuffer(nodeBuffer, offset: 0, index: 1)
            encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: nodeCount)
        }

        encoder.endEncoding()
        cmd.present(drawable)
        cmd.commit()

        emitProjectedLabelsIfChanged(vp: vp, viewportSize: viewSize)

        if maxDelta < 0.0006 && !needsRedraw {
            yaw = targetYaw
            pitch = targetPitch
            distance = targetDistance
            center = targetCenter
            view.isPaused = true
        } else {
            needsRedraw = false
        }
    }

    // MARK: - Buffer Construction

    private func rebuildBuffers() {
        guard let device else { return }
        let style = visualConfig.preset.style

        // Per-node nebula puffs + inter-cluster gas threads (nebula.ts)
        var cloudInstances: [MetalCloudInstance] = []
        if visualConfig.showClouds || visualConfig.showThreads {
            cloudInstances.reserveCapacity(layout.puffs.count)
            let basePuffOpacity = style.puffOpacity > 0 ? style.puffOpacity : 0.065
            let puffAlpha: Float = highlight != nil ? 0.02 : basePuffOpacity
            let threadAlpha: Float = highlight != nil ? 0.025 : 0.12

            for puff in layout.puffs {
                if puff.isThread {
                    guard visualConfig.showThreads else { continue }
                    let hexA = style.topicColor(forClusterId: puff.clusterId)
                    let hexB = style.topicColor(forClusterId: puff.secondaryClusterId)
                    let aColor = rgba(hex: hexA, alpha: threadAlpha * puff.alphaScale)
                    let bColor = rgba(hex: hexB, alpha: threadAlpha * puff.alphaScale)
                    let blended = (aColor + bColor) * 0.5
                    cloudInstances.append(
                        MetalCloudInstance(
                            positionAndRadius: SIMD4<Float>(puff.position, puff.radius),
                            color: blended
                        )
                    )
                } else {
                    guard visualConfig.showClouds else { continue }
                    let hex = style.topicColor(forClusterId: puff.clusterId)
                    cloudInstances.append(
                        MetalCloudInstance(
                            positionAndRadius: SIMD4<Float>(puff.position, puff.radius),
                            color: rgba(hex: hex, alpha: puffAlpha * puff.alphaScale)
                        )
                    )
                }
            }
        }
        cloudCount = cloudInstances.count
        cloudBuffer = cloudInstances.isEmpty
            ? nil
            : device.makeBuffer(bytes: cloudInstances, length: MemoryLayout<MetalCloudInstance>.stride * cloudInstances.count)

        // Delicate edges matching web/src/settingsDefaults.ts & nebula.ts
        var edgeVerts: [MetalEdgeVertex] = []
        edgeVerts.reserveCapacity(sceneData.edges.count * 2)
        let isLargeGraph = sceneData.edges.count > 1500
        let defaultOpacity = isLargeGraph ? min(visualConfig.edgeOpacity, 0.11) : visualConfig.edgeOpacity

        for (idx, edge) in sceneData.edges.enumerated() {
            guard let p1 = layout.positions[edge.src], let p2 = layout.positions[edge.dst] else { continue }
            let isLit = highlight?.edgeIndices.contains(idx) ?? false
            let edgeHex = edgeColorHex(for: edge.relation, isLight: style.isLight)
            let alpha: Float
            if highlight != nil {
                alpha = isLit ? 0.90 : 0.025
            } else {
                alpha = defaultOpacity
            }
            let col = isLit
                ? rgba(hex: style.highlightEdgeHex, alpha: alpha)
                : rgba(hex: edgeHex, alpha: alpha)
            edgeVerts.append(MetalEdgeVertex(position: SIMD4<Float>(p1, 1.0), color: col))
            edgeVerts.append(MetalEdgeVertex(position: SIMD4<Float>(p2, 1.0), color: col))
        }
        edgeVertexCount = edgeVerts.count
        edgeBuffer = edgeVerts.isEmpty
            ? nil
            : device.makeBuffer(bytes: edgeVerts, length: MemoryLayout<MetalEdgeVertex>.stride * edgeVerts.count)

        // Luminous pearl nodes + shape variants
        var nodeInstances: [MetalNodeInstance] = []
        nodeInstances.reserveCapacity(sceneData.nodes.count)
        for node in sceneData.nodes {
            guard let pos = layout.positions[node.id] else { continue }
            let state: UInt32
            if let highlight {
                if highlight.selectedId == node.id {
                    state = 3
                } else if highlight.nodes.contains(node.id) {
                    state = 2
                } else {
                    state = 0
                }
            } else {
                state = 1
            }

            let colorHex: UInt32
            let emissive: Float
            let dimFactor: Float

            switch state {
            case 3:
                colorHex = style.selectedHex
                emissive = max(style.glow, 0.55)
                dimFactor = 1.0
            case 2:
                colorHex = style.topicColor(forClusterId: node.cluster)
                emissive = max(style.glow, 0.35)
                dimFactor = 1.0
            case 0:
                colorHex = style.nodeHex
                emissive = 0.02
                dimFactor = 0.22
            default:
                colorHex = style.nodeHex
                emissive = style.glow
                dimFactor = 1.0
            }

            let alpha: Float = node.expired ? 0.55 : 1.0
            nodeInstances.append(
                MetalNodeInstance(
                    positionAndRadius: SIMD4<Float>(pos, nodeWorldRadius(for: node)),
                    color: rgba(hex: colorHex, alpha: alpha),
                    glowAndFlags: SIMD4<Float>(emissive, dimFactor, 0, 0),
                    flags: SIMD4<UInt32>(shapeKind(for: node.kind), state, 0, 0)
                )
            )
        }
        nodeCount = nodeInstances.count
        nodeBuffer = nodeInstances.isEmpty
            ? nil
            : device.makeBuffer(bytes: nodeInstances, length: MemoryLayout<MetalNodeInstance>.stride * nodeInstances.count)
    }

    private func emitProjectedLabelsIfChanged(vp: simd_float4x4, viewportSize: CGSize) {
        let style = visualConfig.preset.style
        var projected: [ProjectedGraphLabel] = []

        if let selectedId = highlight?.selectedId {
            // Matching web nebula.ts: hide cluster pills while inspecting a selected node
            if let node = sceneData.nodes.first(where: { $0.id == selectedId }),
               let pos = layout.positions[selectedId],
               let pt = project(worldPos: pos, vp: vp, viewportSize: viewportSize) {
                let accent = style.topicColor(forClusterId: node.cluster)
                projected.append(
                    ProjectedGraphLabel(
                        id: "n:\(selectedId)",
                        text: node.label,
                        point: CGPoint(
                            x: max(70, min(viewportSize.width - 70, pt.x)),
                            y: max(24, pt.y - 24)
                        ),
                        isSelected: true,
                        accentHex: accent,
                        clusterSize: 999
                    )
                )
            }
        } else if visualConfig.showLabels {
            // Screen-space de-overlapped cluster pills sorted by cluster size descending (max 8 visible)
            let sortedClouds = layout.clouds.sorted { $0.size > $1.size }
            var placedRects: [CGRect] = []
            let safeTop: CGFloat = 22
            let safeBottom = max(safeTop + 40, viewportSize.height - 54)

            for cloud in sortedClouds {
                guard let pt = project(worldPos: cloud.center, vp: vp, viewportSize: viewportSize) else { continue }
                let estWidth = min(195, max(54, CGFloat(cloud.shortLabel.count) * 6.5 + 30))
                let estHeight: CGFloat = 22
                let halfW = estWidth * 0.5
                let clampedX = max(halfW + 10, min(viewportSize.width - halfW - 10, pt.x))
                let clampedY = max(safeTop, min(safeBottom, pt.y))
                let rect = CGRect(
                    x: clampedX - halfW,
                    y: clampedY - estHeight * 0.5,
                    width: estWidth,
                    height: estHeight
                )
                let padded = rect.insetBy(dx: -6, dy: -5)
                if placedRects.contains(where: { $0.intersects(padded) }) {
                    continue
                }
                placedRects.append(rect)
                projected.append(
                    ProjectedGraphLabel(
                        id: "c:\(cloud.clusterId)",
                        text: cloud.shortLabel,
                        point: CGPoint(x: clampedX, y: clampedY),
                        isSelected: false,
                        accentHex: style.topicColor(forClusterId: cloud.clusterId),
                        clusterSize: cloud.size
                    )
                )
                if projected.count >= 8 { break }
            }
        }

        if labelsDifferSignificantly(from: projected) {
            lastEmittedLabels = projected
            onLabelsUpdated?(projected)
        }
    }

    private func labelsDifferSignificantly(from next: [ProjectedGraphLabel]) -> Bool {
        if lastEmittedLabels.count != next.count { return true }
        for (a, b) in zip(lastEmittedLabels, next) {
            if a.id != b.id || a.text != b.text || a.isSelected != b.isSelected || a.accentHex != b.accentHex {
                return true
            }
            if abs(a.point.x - b.point.x) > 0.75 || abs(a.point.y - b.point.y) > 0.75 {
                return true
            }
        }
        return false
    }

    private func project(worldPos: SIMD3<Float>, vp: simd_float4x4, viewportSize: CGSize) -> CGPoint? {
        let clip = vp * SIMD4<Float>(worldPos, 1.0)
        guard clip.w > 0.01 else { return nil }
        let ndc = SIMD3<Float>(clip.x, clip.y, clip.z) / clip.w
        guard ndc.x >= -1.05, ndc.x <= 1.05, ndc.y >= -1.05, ndc.y <= 1.05, ndc.z >= -1.0, ndc.z <= 1.0 else {
            return nil
        }
        let x = CGFloat(ndc.x * 0.5 + 0.5) * viewportSize.width
        let y = CGFloat(-ndc.y * 0.5 + 0.5) * viewportSize.height
        return CGPoint(x: x, y: y)
    }

    // MARK: - Math & Web Style Mapping

    private func cameraVectors() -> (eye: SIMD3<Float>, forward: SIMD3<Float>, right: SIMD3<Float>, up: SIMD3<Float>) {
        let cp = cos(pitch)
        let sp = sin(pitch)
        let cy = cos(yaw)
        let sy = sin(yaw)
        let offset = SIMD3<Float>(cp * sy, sp, cp * cy) * distance
        let eye = center + offset
        let forward = simd_normalize(center - eye)
        let worldUp = SIMD3<Float>(0, 1, 0)
        let right = simd_normalize(simd_cross(forward, worldUp))
        let up = simd_normalize(simd_cross(right, forward))
        return (eye, forward, right, up)
    }

    private func viewProjectionMatrix(viewportSize: CGSize) -> simd_float4x4 {
        let v = cameraVectors()
        let view = lookAt(eye: v.eye, center: center, up: v.up)
        let aspect = Float(max(viewportSize.width, 1) / max(viewportSize.height, 1))
        let proj = perspective(fovY: 50.0 * Float.pi / 180.0, aspect: aspect, nearZ: 0.5, farZ: 4500.0)
        return proj * view
    }

    private func lookAt(eye: SIMD3<Float>, center: SIMD3<Float>, up: SIMD3<Float>) -> simd_float4x4 {
        let z = simd_normalize(eye - center)
        let x = simd_normalize(simd_cross(up, z))
        let y = simd_cross(z, x)
        return simd_float4x4(
            SIMD4<Float>(x.x, y.x, z.x, 0),
            SIMD4<Float>(x.y, y.y, z.y, 0),
            SIMD4<Float>(x.z, y.z, z.z, 0),
            SIMD4<Float>(-simd_dot(x, eye), -simd_dot(y, eye), -simd_dot(z, eye), 1)
        )
    }

    private func perspective(fovY: Float, aspect: Float, nearZ: Float, farZ: Float) -> simd_float4x4 {
        let yScale = 1.0 / tan(fovY * 0.5)
        let xScale = yScale / max(aspect, 0.01)
        let zRange = farZ - nearZ
        return simd_float4x4(
            SIMD4<Float>(xScale, 0, 0, 0),
            SIMD4<Float>(0, yScale, 0, 0),
            SIMD4<Float>(0, 0, -farZ / zRange, -1),
            SIMD4<Float>(0, 0, -(farZ * nearZ) / zRange, 0)
        )
    }

    private func nodeWorldRadius(for node: GraphSceneNode) -> Float {
        let style = visualConfig.preset.style
        let base = style.sizeBase * 0.65
        let degBonus = min(Float(sqrt(Double(max(node.degree, 0)))), 4.0) * style.sizePerDegree * 0.45
        return base + degBonus
    }

    /// Exact shape mapping matching `web/src/settingsDefaults.ts`.
    private func shapeKind(for kind: String) -> UInt32 {
        switch kind {
        case "note", "function", "method": return 0                  // sphere
        case "knowledge", "class", "struct", "interface": return 1   // octahedron / diamond
        case "tag", "file": return 2                                 // box
        case "entity", "docs", "other": return 3                     // tetrahedron / triangle
        case "code": return 4                                        // dodecahedron / hexagon
        default: return 0
        }
    }

    private func edgeColorHex(for relation: String, isLight: Bool) -> UInt32 {
        if isLight {
            switch relation {
            case "links_to", "calls": return 0xC23872
            case "mentions", "inherits", "implements": return 0xB86A14
            case "similar", "imports", "references": return 0x2563EB
            case "tagged": return 0x64748B
            case "about", "contains": return 0x16804D
            default: return 0x475569
            }
        }
        switch relation {
        case "links_to", "calls": return 0xF28DB2
        case "mentions", "inherits", "implements": return 0xFFD9A8
        case "similar", "imports", "references": return 0x8FC8FF
        case "tagged": return 0x6F7387
        case "about", "contains": return 0x7FD6A4
        default: return 0xB9BCCB
        }
    }

    private func rgba(hex: UInt32, alpha: Float) -> SIMD4<Float> {
        let r = Float((hex >> 16) & 0xFF) / 255.0
        let g = Float((hex >> 8) & 0xFF) / 255.0
        let b = Float(hex & 0xFF) / 255.0
        return SIMD4<Float>(r, g, b, alpha)
    }
}
