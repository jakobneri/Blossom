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
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(AppNavigation.self) private var nav
    @Environment(BlossomTheme.self) private var theme

    @State private var query: String
    @State private var scope: Scope = .all
    @State private var hits: [SearchHit]?
    @State private var isLoading = false
    @State private var errorMessage: String?
    @State private var selectedKnowledge: Knowledge?

    init(initialQuery: String, toastMessage: Binding<String?>) {
        self.initialQuery = initialQuery
        self._toastMessage = toastMessage
        self._query = State(initialValue: initialQuery)
    }

    var body: some View {
        VStack(spacing: 0) {
            Picker("", selection: $scope) {
                ForEach(Scope.allCases) { item in
                    Text(item.label).tag(item)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .frame(maxWidth: 520)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)

            if isLoading {
                ProgressView()
                    .progressViewStyle(.linear)
                    .tint(theme.rose)
            }

            if let errorMessage {
                Text(errorMessage)
                    .font(.footnote)
                    .foregroundStyle(theme.danger)
                    .padding(.horizontal, 16)
                    .padding(.top, 8)
            }

            resultsList
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(theme.backgroundGradient.ignoresSafeArea())
        .navigationTitle(L10n.string("search.title"))
        .searchable(text: $query, prompt: L10n.string("search.placeholder"))
        .task(id: "\(scope.rawValue)|\(query)|\(nav.reloadTick)") {
            await runDebouncedSearch()
        }
        .sheet(item: $selectedKnowledge) { item in
            KnowledgeDetailSheet(item: item) { selectedKnowledge = nil }
        }
    }

    @ViewBuilder
    private var resultsList: some View {
        if let hits {
            if hits.isEmpty {
                ContentUnavailableView(
                    L10n.string("search.no_results"),
                    systemImage: "magnifyingglass"
                )
            } else {
                CardList {
                    CardSection {
                        ForEach(Array(hits.enumerated()), id: \.element.id) { index, hit in
                            hitRow(hit, showsDivider: index < hits.count - 1)
                        }
                    }
                }
            }
        } else {
            ContentUnavailableView(
                L10n.string("search.empty_prompt"),
                systemImage: "sparkle.magnifyingglass"
            )
        }
    }

    @ViewBuilder
    private func hitRow(_ hit: SearchHit, showsDivider: Bool) -> some View {
        switch hit.kind {
        case "note":
            CardLink(route: .note(hit.id), showsDivider: showsDivider) {
                hitLabel(hit, icon: "doc.text.fill", tint: theme.blush)
            }
        case "code_symbol":
            if let parts = parseCodeHitID(hit.id) {
                CardLink(route: .code(id: parts.graphId, symbol: parts.symbolKey), showsDivider: showsDivider) {
                    hitLabel(hit, icon: "chevron.left.forwardslash.chevron.right", tint: theme.rose)
                }
            } else {
                CardRow(showsDivider: showsDivider) {
                    hitLabel(hit, icon: "chevron.left.forwardslash.chevron.right", tint: theme.rose)
                }
            }
        case "knowledge":
            CardButton(showsDivider: showsDivider) {
                Task {
                    selectedKnowledge = try? await container.api.knowledgeItem(id: hit.id)
                }
            } label: {
                hitLabel(hit, icon: "lightbulb.fill", tint: theme.rose)
            }
        default:
            CardLink(route: .entity(hit.id), showsDivider: showsDivider) {
                hitLabel(hit, icon: "circle.hexagongrid.fill", tint: theme.rose)
            }
        }
    }

    private func hitLabel(_ hit: SearchHit, icon: String, tint: Color) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: icon)
                .foregroundStyle(tint)
                .frame(width: 20)
                .padding(.top, 2)
            VStack(alignment: .leading, spacing: 3) {
                Text(hit.title)
                    .foregroundStyle(theme.ink)
                    .lineLimit(1)
                if !hit.snippet.isEmpty {
                    Text(highlightedSnippet(hit.snippet))
                        .font(.caption)
                        .foregroundStyle(theme.muted)
                        .lineLimit(2)
                } else if let path = hit.path, !path.isEmpty {
                    Text(path)
                        .font(.caption)
                        .foregroundStyle(theme.muted)
                        .lineLimit(1)
                }
            }
        }
    }

    /// The server marks matches with `**…**`; show them bold in rose instead of as raw asterisks.
    private func highlightedSnippet(_ snippet: String) -> AttributedString {
        var result = AttributedString()
        for (index, part) in snippet.components(separatedBy: "**").enumerated() {
            var run = AttributedString(part)
            if !index.isMultiple(of: 2) {
                run.foregroundColor = theme.blush
                run.inlinePresentationIntent = .stronglyEmphasized
            }
            result += run
        }
        return result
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
