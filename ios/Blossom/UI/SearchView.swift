import SwiftUI

struct SearchView: View {
    enum Scope: String, CaseIterable, Identifiable {
        case all, notes, knowledge, code
        var id: String { rawValue }

        var label: String {
            switch self {
            case .all: return L10n.string("search.scope.all")
            case .notes: return L10n.string("search.scope.notes")
            case .knowledge: return L10n.string("search.scope.knowledge")
            case .code: return L10n.string("search.scope.code")
            }
        }
    }

    let initialQuery: String
    var showBack: Bool = false
    @Binding var toastMessage: String?
    var onOpenCommandPalette: (() -> Void)? = nil

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var query: String
    @State private var scope: Scope = .all
    @State private var hits: [SearchHit]?
    @State private var isLoading = false
    @State private var errorMessage: String?
    @State private var selectedKnowledge: Knowledge?

    init(
        initialQuery: String,
        showBack: Bool = false,
        toastMessage: Binding<String?>,
        onOpenCommandPalette: (() -> Void)? = nil
    ) {
        self.initialQuery = initialQuery
        self.showBack = showBack
        self._toastMessage = toastMessage
        self.onOpenCommandPalette = onOpenCommandPalette
        self._query = State(initialValue: initialQuery)
    }

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: L10n.string("search.title"),
                showBack: showBack,
                onBack: { dismiss() },
                trailing: {
                    if let onOpenCommandPalette {
                        TerminalIconButton(systemName: "command", action: onOpenCommandPalette)
                    }
                }
            )

            VStack(spacing: 8) {
                HStack(spacing: 8) {
                    Text(">")
                        .font(.system(size: 14, weight: .bold, design: .monospaced))
                        .foregroundStyle(theme.focus)
                    TextField(L10n.string("search.placeholder"), text: $query)
                        .font(.system(size: 12.5, design: .monospaced))
                        .foregroundStyle(theme.ink)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    if !query.isEmpty {
                        Button {
                            query = ""
                        } label: {
                            Image(systemName: "xmark")
                                .font(.system(size: 11, weight: .bold))
                                .foregroundStyle(theme.inkMuted)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 10)
                .frame(height: 36)
                .background(theme.bg)
                .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))

                HStack(spacing: 0) {
                    ForEach(Scope.allCases) { item in
                        let selected = scope == item
                        Button {
                            scope = item
                        } label: {
                            Text(item.label.uppercased())
                                .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                                .foregroundStyle(selected ? theme.focus : theme.inkDim)
                                .frame(maxWidth: .infinity)
                                .frame(height: 28)
                                .background(selected ? theme.focusBg : theme.surface)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
            }
            .padding(12)
            .background(theme.panel)
            .overlay(alignment: .bottom) {
                Rectangle().fill(theme.border).frame(height: 1)
            }

            if isLoading {
                ProgressView()
                    .progressViewStyle(.linear)
                    .tint(theme.focus)
            }

            if let errorMessage {
                Text(errorMessage)
                    .font(.system(size: 11.5, design: .monospaced))
                    .foregroundStyle(theme.danger)
                    .padding(10)
            }

            resultsList
        }
        .background(TerminalDotGridBackground())
        .toolbar(.hidden, for: .navigationBar)
        .task(id: "\(scope.rawValue)|\(query)") {
            await runDebouncedSearch()
        }
        .sheet(item: $selectedKnowledge) { item in
            NavigationStack {
                VStack(spacing: 0) {
                    TerminalTopBar(
                        title: BlossomFormatters.kindLabel(item.kind),
                        trailing: {
                            TerminalIconButton(systemName: "xmark") { selectedKnowledge = nil }
                        }
                    )
                    ScrollView {
                        VStack(alignment: .leading, spacing: 12) {
                            TerminalBadge(text: BlossomFormatters.kindLabel(item.kind), role: .knowledge)
                            Text(item.content)
                                .font(.system(size: 13, design: .monospaced))
                                .foregroundStyle(theme.ink)
                            if let sourceRef = item.sourceRef, !sourceRef.isEmpty {
                                Text(L10n.format("knowledge.source", sourceRef))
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
    }

    @ViewBuilder
    private var resultsList: some View {
        if let hits {
            if hits.isEmpty {
                VStack(spacing: 10) {
                    TerminalBadge(text: "0 HITS", role: .neutral)
                    Text(L10n.string("search.no_results"))
                        .font(.system(size: 12.5, design: .monospaced))
                        .foregroundStyle(theme.inkMuted)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVStack(spacing: 8) {
                        ForEach(hits) { hit in
                            hitRow(hit)
                        }
                    }
                    .padding(14)
                }
            }
        } else {
            VStack(spacing: 10) {
                TerminalBadge(text: "READY", role: .focus)
                Text(L10n.string("search.empty_prompt"))
                    .font(.system(size: 12.5, design: .monospaced))
                    .foregroundStyle(theme.inkMuted)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    @ViewBuilder
    private func hitRow(_ hit: SearchHit) -> some View {
        switch hit.kind {
        case "note":
            NavigationLink(value: BlossomRoute.note(hit.id)) {
                hitLabel(hit, badge: "NOTE", role: .note)
            }
            .buttonStyle(.plain)
        case "code_symbol":
            if let parts = parseCodeHitID(hit.id) {
                NavigationLink(value: BlossomRoute.code(id: parts.graphId, symbol: parts.symbolKey)) {
                    hitLabel(hit, badge: "CODE", role: .code)
                }
                .buttonStyle(.plain)
            } else {
                hitLabel(hit, badge: "CODE", role: .code)
            }
        case "knowledge":
            Button {
                Task {
                    selectedKnowledge = try? await container.api.knowledgeItem(id: hit.id)
                }
            } label: {
                hitLabel(hit, badge: "FACT", role: .knowledge)
            }
            .buttonStyle(.plain)
        default:
            NavigationLink(value: BlossomRoute.entity(hit.id)) {
                hitLabel(hit, badge: "ENTITY", role: .entity)
            }
            .buttonStyle(.plain)
        }
    }

    private func hitLabel(_ hit: SearchHit, badge: String, role: TerminalRole) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                TerminalBadge(text: badge, role: role)
                Text(hit.title)
                    .font(.system(size: 13, weight: .semibold, design: .monospaced))
                    .foregroundStyle(theme.ink)
                    .lineLimit(1)
                Spacer()
            }
            if !hit.snippet.isEmpty {
                Text(hit.snippet)
                    .font(.system(size: 11.5, design: .monospaced))
                    .foregroundStyle(theme.inkDim)
                    .lineLimit(2)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else if let path = hit.path, !path.isEmpty {
                Text(path)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(theme.inkMuted)
                    .lineLimit(1)
            }
        }
        .terminalCard()
    }

    private func runDebouncedSearch() async {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else {
            hits = nil
            errorMessage = nil
            return
        }
        try? await Task.sleep(for: .milliseconds(300))
        guard !Task.isCancelled else { return }

        isLoading = true
        defer { isLoading = false }

        do {
            if q.hasPrefix("#"), q.count > 1, !q.contains(" ") {
                let tag = String(q.dropFirst())
                let notes = try await container.api.notesByTag(tag)
                hits = notes.map {
                    SearchHit(kind: "note", id: $0.id, title: $0.title, path: $0.path, source: $0.source)
                }
            } else if scope == .code {
                let symbols = try await container.api.codeSymbols(query: q, limit: 30)
                hits = codeHits(from: symbols)
            } else {
                let main = try await container.api.search(query: q, scope: scope.rawValue)
                let code: [SearchHit]
                if scope == .all && q.count >= 2 {
                    let syms = (try? await container.api.codeSymbols(query: q, limit: 10)) ?? []
                    code = codeHits(from: syms)
                } else {
                    code = []
                }
                hits = main + code
            }
            errorMessage = nil
        } catch is CancellationError {
            return
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func codeHits(from symbols: [CodeSymbolHit]) -> [SearchHit] {
        symbols.map { s in
            let loc = [s.sourceFile, s.sourceLocation].compactMap { $0 }.joined(separator: ":")
            let snippet = [s.graphName, loc].filter { !$0.isEmpty }.joined(separator: " · ")
            return SearchHit(
                kind: "code_symbol",
                id: "\(s.graphId)|\(s.key)",
                title: s.label,
                path: s.graphName,
                snippet: snippet
            )
        }
    }

    private func parseCodeHitID(_ raw: String) -> (graphId: String, symbolKey: String)? {
        let parts = raw.split(separator: "|", maxSplits: 1).map(String.init)
        guard parts.count == 2 else { return nil }
        return (parts[0], parts[1])
    }
}
