import MetalKit
import SwiftUI

struct MetalGraphView: View {
    enum Mode: Hashable {
        case main
        case code(id: String, initialSymbol: String?)
    }

    let mode: Mode
    let showBack: Bool
    var isActive: Bool = true
    let onOpenNote: (String) -> Void
    let onOpenCodeGraph: (String) -> Void
    let onOpenEntity: (String) -> Void
    var onOpenCommandPalette: (() -> Void)? = nil

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var renderer = MetalGraphRenderer()
    @State private var visualSettings = GraphVisualSettings()
    @State private var sceneData: GraphSceneData?
    @State private var layout: ComputedGraphLayout?
    @State private var selectedNode: GraphSceneNode?
    @State private var labels: [ProjectedGraphLabel] = []
    @State private var isLoading = false
    @State private var errorMessage: String?
    @State private var showConfig = false
    @State private var knowledgeSheet: Knowledge?
    @State private var isAppeared = false

    // Code symbol quick search
    @State private var symbolQuery = ""
    @State private var symbolHits: [CodeSymbolHit] = []

    private var titleText: String {
        switch mode {
        case .main:
            return L10n.string("tab.graph")
        case .code:
            return L10n.string("code.title")
        }
    }

    private var effectiveActive: Bool {
        isActive && isAppeared
    }

    var body: some View {
        let presetStyle = visualSettings.config.preset.style

        VStack(spacing: 0) {
            TerminalTopBar(
                title: titleText,
                showBack: showBack,
                onBack: { dismiss() },
                trailing: {
                    HStack(spacing: 6) {
                        if let onOpenCommandPalette {
                            TerminalIconButton(systemName: "magnifyingglass", action: onOpenCommandPalette)
                        }
                        TerminalIconButton(systemName: "slider.horizontal.3") {
                            showConfig = true
                        }
                        TerminalIconButton(systemName: "scope") {
                            renderer.fitToGraph(animated: true)
                        }
                        TerminalIconButton(systemName: "arrow.clockwise") {
                            Task { await reload(forceRefresh: true) }
                        }
                    }
                }
            )

            if case .code(let graphId, _) = mode {
                codeSearchBar(graphId: graphId)
            }

            ZStack(alignment: .bottom) {
                Color(hex: presetStyle.bgHex).ignoresSafeArea()

                if renderer.isSupported {
                    MetalGraphCanvasView(
                        renderer: renderer,
                        onTapNode: { nodeId in
                            selectNode(id: nodeId)
                        },
                        onDoubleTap: {
                            renderer.fitToGraph(animated: true)
                        }
                    )

                    labelOverlay(style: presetStyle)
                        .allowsHitTesting(false)
                } else {
                    VStack(spacing: 8) {
                        TerminalBadge(text: "METAL UNAVAILABLE", role: .warn)
                        Text(L10n.string("graph.metal.unavailable"))
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(theme.inkMuted)
                    }
                }

                if isLoading && sceneData == nil {
                    ProgressView(L10n.string("common.loading"))
                        .font(.system(size: 12, design: .monospaced))
                        .padding(12)
                        .background(theme.panel)
                        .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                if let errorMessage, sceneData == nil {
                    ErrorRetryView(message: errorMessage) {
                        Task { await reload(forceRefresh: true) }
                    }
                }

                VStack(spacing: 8) {
                    if let sceneData, selectedNode == nil {
                        HStack {
                            TerminalBadge(
                                text: "METAL · \(sceneData.nodes.count)N · \(sceneData.edges.count)E",
                                role: .neutral
                            )
                            Spacer()
                        }
                        .padding(.horizontal, 12)
                        .padding(.bottom, 12)
                    }

                    if let selectedNode {
                        nodeDetailDrawer(selectedNode)
                    }
                }
            }
        }
        .toolbar(.hidden, for: .navigationBar)
        .sheet(isPresented: $showConfig) {
            GraphConfigSheet(
                settings: visualSettings,
                onStyleChanged: { applyRendererStyle() },
                onRelayoutNeeded: { recomputeLayout(fitCamera: true) }
            )
            .presentationDetents([.medium, .large])
        }
        .sheet(item: $knowledgeSheet) { item in
            NavigationStack {
                VStack(spacing: 0) {
                    TerminalTopBar(
                        title: BlossomFormatters.kindLabel(item.kind),
                        trailing: {
                            TerminalIconButton(systemName: "xmark") { knowledgeSheet = nil }
                        }
                    )
                    ScrollView {
                        VStack(alignment: .leading, spacing: 12) {
                            TerminalBadge(text: BlossomFormatters.kindLabel(item.kind), role: .knowledge)
                            Text(item.content)
                                .font(.system(size: 13, design: .monospaced))
                                .foregroundStyle(theme.ink)
                            if let ref = item.sourceRef, !ref.isEmpty {
                                Text(L10n.format("knowledge.source", ref))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)
                            }
                        }
                        .padding(16)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .background(TerminalDotGridBackground())
                }
                .toolbar(.hidden, for: .navigationBar)
            }
        }
        .onAppear {
            isAppeared = true
            renderer.onLabelsUpdated = { projected in
                labels = projected
            }
            renderer.setActive(effectiveActive)
        }
        .onDisappear {
            isAppeared = false
            renderer.setActive(false)
        }
        .onChange(of: isActive) { _, _ in
            renderer.setActive(effectiveActive)
        }
        .onChange(of: theme.preset) { _, _ in
            applyRendererStyle()
        }
        .task(id: mode) {
            await reload()
        }
    }

    // MARK: - Web-Style Nebula Pill Labels

    @ViewBuilder
    private func labelOverlay(style: GraphPresetStyle) -> some View {
        let accentFallback = style.selectedHex
        GeometryReader { _ in
            ForEach(labels) { item in
                let accent = Color(hex: item.accentHex)
                let fill: Color = item.isSelected
                    ? Color(hex: accentFallback)
                    : Color(hex: style.labelBgHex).opacity(style.labelBgAlpha)
                let textColor: Color = item.isSelected
                    ? (style.isLight ? .white : Color(hex: style.bgHex))
                    : Color(hex: style.labelTextHex)
                let borderColor: Color = item.isSelected
                    ? Color(hex: accentFallback)
                    : accent.opacity(0.68)

                HStack(spacing: 5) {
                    Circle()
                        .fill(item.isSelected ? textColor : accent)
                        .frame(width: 6, height: 6)
                    Text(item.text)
                        .font(.system(size: item.isSelected ? 11.5 : 10.5, weight: item.isSelected ? .bold : .medium, design: .monospaced))
                        .foregroundStyle(textColor)
                        .lineLimit(1)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 3.5)
                .background(Capsule().fill(fill))
                .overlay(Capsule().stroke(borderColor, lineWidth: 1))
                .position(item.point)
            }
        }
    }

    private func codeSearchBar(graphId: String) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Text(">")
                    .font(.system(size: 13, weight: .bold, design: .monospaced))
                    .foregroundStyle(theme.code)
                TextField(L10n.string("graph.code.search"), text: $symbolQuery)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(theme.ink)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                if !symbolQuery.isEmpty {
                    Button {
                        symbolQuery = ""
                        symbolHits = []
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(theme.inkMuted)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 12)
            .frame(height: 34)
            .background(theme.surface)
            .overlay(alignment: .bottom) {
                Rectangle().fill(theme.border).frame(height: 1)
            }
            .task(id: symbolQuery) {
                let q = symbolQuery.trimmingCharacters(in: .whitespacesAndNewlines)
                guard q.count >= 2 else {
                    symbolHits = []
                    return
                }
                try? await Task.sleep(for: .milliseconds(220))
                guard !Task.isCancelled else { return }
                symbolHits = (try? await container.api.codeSymbols(query: q, graphId: graphId, limit: 8)) ?? []
            }

            if !symbolHits.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(symbolHits, id: \.key) { hit in
                            Button {
                                symbolQuery = ""
                                symbolHits = []
                                focusOrReloadSymbol(graphId: graphId, key: hit.key)
                            } label: {
                                HStack(spacing: 6) {
                                    TerminalBadge(text: hit.kind, role: .code)
                                    Text(hit.label)
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(theme.ink)
                                }
                                .padding(.horizontal, 8)
                                .padding(.vertical, 5)
                                .background(theme.raised)
                                .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                }
                .background(theme.panel)
                .overlay(alignment: .bottom) {
                    Rectangle().fill(theme.border).frame(height: 1)
                }
            }
        }
    }

    private func nodeDetailDrawer(_ node: GraphSceneNode) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                TerminalBadge(text: node.kind, role: role(for: node.kind))
                Text(node.label)
                    .font(.system(size: 13, weight: .bold, design: .monospaced))
                    .foregroundStyle(theme.ink)
                    .lineLimit(1)
                Spacer()
                TerminalBadge(text: "DEG \(node.degree)", role: .neutral)
                TerminalIconButton(systemName: "xmark", size: 26) {
                    selectNode(id: nil)
                }
            }

            if let detail = node.detail, !detail.isEmpty {
                Text(detail)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(theme.inkDim)
                    .lineLimit(2)
            }

            HStack(spacing: 8) {
                if node.kind == "note" {
                    Button(L10n.string("graph.action.open_note")) {
                        onOpenNote(node.id)
                    }
                    .buttonStyle(TerminalButtonStyle(variant: .primary))
                } else if node.kind == "code" {
                    Button(L10n.string("graph.action.open_code")) {
                        onOpenCodeGraph(node.id)
                    }
                    .buttonStyle(TerminalButtonStyle(variant: .primary))
                } else if node.kind == "knowledge" {
                    Button(L10n.string("graph.action.inspect")) {
                        Task {
                            knowledgeSheet = try? await container.api.knowledgeItem(id: node.id)
                        }
                    }
                    .buttonStyle(TerminalButtonStyle(variant: .primary))
                } else if node.kind == "entity" {
                    Button(L10n.string("graph.action.open_entity")) {
                        onOpenEntity(node.id)
                    }
                    .buttonStyle(TerminalButtonStyle(variant: .primary))
                }

                Button(L10n.string("graph.action.focus")) {
                    renderer.focusNode(id: node.id)
                }
                .buttonStyle(TerminalButtonStyle(variant: .secondary))
            }
        }
        .terminalCard(background: theme.panel, border: theme.borderHi, padding: 12)
        .padding(.horizontal, 12)
        .padding(.bottom, 12)
    }

    private func role(for kind: String) -> TerminalRole {
        switch kind {
        case "note": return .note
        case "knowledge": return .knowledge
        case "entity": return .ok
        case "code", "file", "class", "struct", "function", "method": return .code
        case "tag", "docs": return .meta
        default: return .focus
        }
    }

    // MARK: - Progressive 2-Stage Cached Data & Layout

    private func layoutCacheKey(focusSymbol: String?, config: GraphVisualConfig) -> String {
        let spacing = Int((config.clusterSpacing * 100).rounded())
        switch mode {
        case .main:
            return "main:\(config.ringLayout):\(spacing)"
        case .code(let id, let initialSymbol):
            let focusPart = (focusSymbol ?? initialSymbol) ?? ""
            return "code:\(id):\(focusPart):\(config.ringLayout):\(spacing)"
        }
    }

    private func applyConfiguredScene(
        scene: GraphSceneData,
        computed: ComputedGraphLayout,
        initialFocus: String?,
        config: GraphVisualConfig,
        fitCamera: Bool
    ) {
        self.sceneData = scene
        self.layout = computed
        self.errorMessage = nil

        let highlight: GraphHighlightSet? = initialFocus.map {
            GraphLayoutEngine.computeHighlight(scene: scene, selectedId: $0)
        }
        if let initialFocus, let match = scene.nodes.first(where: { $0.id == initialFocus }) {
            self.selectedNode = match
        } else if initialFocus == nil && selectedNode == nil {
            self.selectedNode = nil
        }

        renderer.configure(
            scene: scene,
            layout: computed,
            highlight: highlight,
            config: config,
            palette: theme.palette,
            fitCamera: fitCamera
        )
        if let initialFocus {
            renderer.focusNode(id: initialFocus)
        }
    }

    private func reload(focusSymbol: String? = nil, forceRefresh: Bool = false) async {
        let configSnapshot = visualSettings.config
        let cacheKey = layoutCacheKey(focusSymbol: focusSymbol, config: configSnapshot)
        let initialFocus: String? = {
            if case .code(_, let symbol) = mode { return focusSymbol ?? symbol }
            return nil
        }()

        // Instant cached path (0 ms)
        if !forceRefresh {
            let cachedScene: GraphSceneData? = {
                switch mode {
                case .main: return container.cache.mainGraph
                case .code(let id, _):
                    return focusSymbol == nil ? container.cache.codeGraphScene(id: id) : nil
                }
            }()
            if let cachedScene, let cachedLayout = container.cache.layout(key: cacheKey) {
                applyConfiguredScene(
                    scene: cachedScene,
                    computed: cachedLayout,
                    initialFocus: initialFocus,
                    config: configSnapshot,
                    fitCamera: initialFocus == nil
                )
                return
            }
        }

        isLoading = true
        defer { isLoading = false }

        do {
            let scene: GraphSceneData
            switch mode {
            case .main:
                if !forceRefresh, let cached = container.cache.mainGraph {
                    scene = cached
                } else {
                    let raw = try await container.api.graph()
                    scene = .from(mainGraph: raw)
                    container.cache.setMainGraph(scene)
                }
            case .code(let id, _):
                if !forceRefresh && focusSymbol == nil, let cached = container.cache.codeGraphScene(id: id) {
                    scene = cached
                } else {
                    let raw = try await container.api.codeGraphView(id: id, limit: 5000, focus: initialFocus)
                    scene = .from(codeGraph: raw)
                    if focusSymbol == nil {
                        container.cache.setCodeGraphScene(scene, id: id)
                    }
                }
            }

            // Stage 1: instant cluster placement (< 10 ms) so Metal draws immediately
            let initialLayout = GraphLayoutEngine.computeInitialLayout(scene: scene, config: configSnapshot)
            applyConfiguredScene(
                scene: scene,
                computed: initialLayout,
                initialFocus: initialFocus,
                config: configSnapshot,
                fitCamera: initialFocus == nil
            )
            isLoading = false

            // Stage 2: background force refinement (cached for all future opens)
            let refinedLayout = await Task.detached(priority: .userInitiated) {
                GraphLayoutEngine.computeLayout(scene: scene, config: configSnapshot)
            }.value
            guard !Task.isCancelled else { return }

            container.cache.setLayout(refinedLayout, key: cacheKey)
            let currentHighlight = selectedNode.map {
                GraphLayoutEngine.computeHighlight(scene: scene, selectedId: $0.id)
            } ?? initialFocus.map {
                GraphLayoutEngine.computeHighlight(scene: scene, selectedId: $0)
            }
            self.layout = refinedLayout
            renderer.configure(
                scene: scene,
                layout: refinedLayout,
                highlight: currentHighlight,
                config: configSnapshot,
                palette: theme.palette,
                fitCamera: initialFocus == nil && !renderer.hasUserInteracted
            )
        } catch {
            if sceneData == nil {
                errorMessage = error.localizedDescription
            }
        }
    }

    private func recomputeLayout(fitCamera: Bool) {
        guard let sceneData else { return }
        let configSnapshot = visualSettings.config
        let cacheKey = layoutCacheKey(focusSymbol: nil, config: configSnapshot)
        Task {
            let computed = await Task.detached(priority: .userInitiated) {
                GraphLayoutEngine.computeLayout(scene: sceneData, config: configSnapshot)
            }.value
            guard !Task.isCancelled else { return }
            container.cache.setLayout(computed, key: cacheKey)
            self.layout = computed
            let highlight = selectedNode.map { GraphLayoutEngine.computeHighlight(scene: sceneData, selectedId: $0.id) }
            renderer.configure(
                scene: sceneData,
                layout: computed,
                highlight: highlight,
                config: configSnapshot,
                palette: theme.palette,
                fitCamera: fitCamera
            )
        }
    }

    private func applyRendererStyle() {
        guard let sceneData else { return }
        let highlight = selectedNode.map { GraphLayoutEngine.computeHighlight(scene: sceneData, selectedId: $0.id) }
        renderer.updateStyle(highlight: highlight, config: visualSettings.config, palette: theme.palette)
    }

    private func selectNode(id: String?) {
        guard let sceneData else { return }
        if let id, let node = sceneData.nodes.first(where: { $0.id == id }) {
            selectedNode = node
            let hl = GraphLayoutEngine.computeHighlight(scene: sceneData, selectedId: id)
            renderer.updateStyle(highlight: hl, config: visualSettings.config, palette: theme.palette)
            renderer.focusNode(id: id)
        } else {
            selectedNode = nil
            renderer.updateStyle(highlight: nil, config: visualSettings.config, palette: theme.palette)
        }
    }

    private func focusOrReloadSymbol(graphId: String, key: String) {
        if let sceneData, sceneData.nodes.contains(where: { $0.id == key }) {
            selectNode(id: key)
        } else {
            Task { await reload(focusSymbol: key, forceRefresh: true) }
        }
        _ = graphId
    }
}

private struct MetalGraphCanvasView: UIViewRepresentable {
    let renderer: MetalGraphRenderer
    let onTapNode: (String?) -> Void
    let onDoubleTap: () -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(renderer: renderer, onTapNode: onTapNode, onDoubleTap: onDoubleTap)
    }

    func makeUIView(context: Context) -> MTKView {
        let mtk = MTKView()
        mtk.device = renderer.device
        mtk.delegate = renderer
        mtk.colorPixelFormat = .bgra8Unorm
        mtk.depthStencilPixelFormat = .depth32Float
        mtk.clearDepth = 1.0
        mtk.preferredFramesPerSecond = 60
        mtk.enableSetNeedsDisplay = false
        mtk.isPaused = false
        mtk.isMultipleTouchEnabled = true

        let orbitPan = UIPanGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handlePan(_:)))
        orbitPan.minimumNumberOfTouches = 1
        orbitPan.maximumNumberOfTouches = 2
        mtk.addGestureRecognizer(orbitPan)

        let pinch = UIPinchGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handlePinch(_:)))
        mtk.addGestureRecognizer(pinch)

        let doubleTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleDoubleTap))
        doubleTap.numberOfTapsRequired = 2
        mtk.addGestureRecognizer(doubleTap)

        let tap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleTap(_:)))
        tap.require(toFail: doubleTap)
        mtk.addGestureRecognizer(tap)

        renderer.attach(view: mtk)
        return mtk
    }

    func updateUIView(_ uiView: MTKView, context: Context) {
        context.coordinator.onTapNode = onTapNode
        context.coordinator.onDoubleTap = onDoubleTap
        renderer.attach(view: uiView)
    }

    @MainActor
    final class Coordinator: NSObject {
        let renderer: MetalGraphRenderer
        var onTapNode: (String?) -> Void
        var onDoubleTap: () -> Void
        private var lastPanTranslation: CGPoint = .zero
        private var lastPinchScale: CGFloat = 1.0

        init(renderer: MetalGraphRenderer, onTapNode: @escaping (String?) -> Void, onDoubleTap: @escaping () -> Void) {
            self.renderer = renderer
            self.onTapNode = onTapNode
            self.onDoubleTap = onDoubleTap
        }

        @objc func handlePan(_ gesture: UIPanGestureRecognizer) {
            guard let view = gesture.view else { return }
            if gesture.state == .began {
                lastPanTranslation = .zero
                return
            }
            let current = gesture.translation(in: view)
            let dx = Float(current.x - lastPanTranslation.x)
            let dy = Float(current.y - lastPanTranslation.y)
            lastPanTranslation = current

            if gesture.numberOfTouches >= 2 {
                renderer.pan(deltaX: dx, deltaY: dy)
            } else {
                renderer.orbit(deltaX: dx, deltaY: dy)
            }
        }

        @objc func handlePinch(_ gesture: UIPinchGestureRecognizer) {
            if gesture.state == .began {
                lastPinchScale = 1.0
                return
            }
            let deltaScale = Float(gesture.scale / max(lastPinchScale, 0.01))
            lastPinchScale = gesture.scale
            renderer.zoom(scale: deltaScale)
        }

        @objc func handleTap(_ gesture: UITapGestureRecognizer) {
            guard let view = gesture.view else { return }
            let pt = gesture.location(in: view)
            let hit = renderer.hitTest(point: pt, viewportSize: view.bounds.size)
            onTapNode(hit)
        }

        @objc func handleDoubleTap() {
            onDoubleTap()
        }
    }
}
