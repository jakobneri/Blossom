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
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(theme.backgroundGradient.ignoresSafeArea())
                } else {
                    CardList {
                        CardSection {
                            ForEach(Array(graphs.enumerated()), id: \.element.id) { index, graph in
                                CardLink(
                                    route: .code(id: graph.id, symbol: nil),
                                    showsDivider: index < graphs.count - 1
                                ) {
                                    HStack(spacing: 12) {
                                        Image(systemName: "chevron.left.forwardslash.chevron.right")
                                            .foregroundStyle(theme.rose)
                                            .frame(width: 20)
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
                                }
                            }
                        }
                    }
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
