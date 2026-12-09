import SwiftUI

struct CodeListView: View {
    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme

    @State private var graphs: [CodeGraphSummary]?
    @State private var errorMessage: String?

    var body: some View {
        Group {
            if let graphs {
                if graphs.isEmpty {
                    ContentUnavailableView(
                        L10n.string("code.empty"),
                        systemImage: "chevron.left.forwardslash.chevron.right"
                    )
                    .background(theme.backgroundGradient.ignoresSafeArea())
                } else {
                    List(graphs) { graph in
                        NavigationLink(value: BlossomRoute.code(id: graph.id, symbol: nil)) {
                            HStack(spacing: 12) {
                                Image(systemName: "chevron.left.forwardslash.chevron.right")
                                    .foregroundStyle(theme.rose)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(graph.name)
                                        .foregroundStyle(theme.ink)
                                        .lineLimit(1)
                                    Text(subtitle(for: graph))
                                        .font(.caption)
                                        .foregroundStyle(theme.muted)
                                        .lineLimit(1)
                                }
                            }
                            .padding(.vertical, 2)
                        }
                        .listRowBackground(theme.slate.opacity(0.6))
                    }
                    .listStyle(.insetGrouped)
                    .blossomListSurface(theme)
                }
            } else if let errorMessage {
                ErrorRetryView(message: errorMessage) {
                    Task { await reload() }
                }
                .background(theme.backgroundGradient.ignoresSafeArea())
            } else {
                ProgressView(L10n.string("common.loading"))
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(theme.backgroundGradient.ignoresSafeArea())
            }
        }
        .navigationTitle(L10n.string("code.title"))
        .navigationBarTitleDisplayMode(.inline)
        .task {
            await reload()
        }
    }

    private func subtitle(for graph: CodeGraphSummary) -> String {
        let counts = L10n.format("code.summary", Int(graph.nodeCount), Int(graph.edgeCount))
        let commit = graph.builtAtCommit.map { String($0.prefix(7)) }
        let updated = BlossomFormatters.relativeTime(fromMs: graph.updatedAt)
        return [counts, commit, updated.isEmpty ? nil : updated]
            .compactMap { $0 }
            .joined(separator: "  ·  ")
    }

    private func reload() async {
        do {
            graphs = try await container.api.codeGraphs()
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}
