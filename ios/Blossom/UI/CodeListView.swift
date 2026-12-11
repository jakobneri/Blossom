import SwiftUI

struct CodeListView: View {
    var onOpenCommandPalette: (() -> Void)? = nil

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var graphs: [CodeGraphSummary]?
    @State private var errorMessage: String?

    private var displayedGraphs: [CodeGraphSummary]? {
        graphs ?? container.cache.codeGraphs
    }

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: L10n.string("code.title"),
                showBack: true,
                onBack: { dismiss() },
                trailing: {
                    if let onOpenCommandPalette {
                        TerminalIconButton(systemName: "magnifyingglass", action: onOpenCommandPalette)
                    }
                }
            )

            Group {
                if let graphs = displayedGraphs {
                    if graphs.isEmpty {
                        VStack(spacing: 10) {
                            TerminalBadge(text: "CODE", role: .code)
                            Text(L10n.string("code.empty"))
                                .font(.system(size: 12.5, design: .monospaced))
                                .foregroundStyle(theme.inkMuted)
                                .multilineTextAlignment(.center)
                        }
                        .padding(24)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(TerminalDotGridBackground())
                    } else {
                        ScrollView {
                            LazyVStack(spacing: 8) {
                                ForEach(graphs) { graph in
                                    NavigationLink(value: BlossomRoute.code(id: graph.id, symbol: nil)) {
                                        HStack(spacing: 12) {
                                            TerminalBadge(text: "CODE", role: .code)
                                            VStack(alignment: .leading, spacing: 3) {
                                                Text(graph.name)
                                                    .font(.system(size: 13.5, weight: .semibold, design: .monospaced))
                                                    .foregroundStyle(theme.ink)
                                                    .lineLimit(1)
                                                Text(subtitle(for: graph))
                                                    .font(.system(size: 10.5, design: .monospaced))
                                                    .foregroundStyle(theme.inkMuted)
                                                    .lineLimit(1)
                                            }
                                            Spacer()
                                            Image(systemName: "chevron.right")
                                                .font(.system(size: 11, weight: .bold))
                                                .foregroundStyle(theme.inkMuted)
                                        }
                                        .terminalCard()
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                            .padding(14)
                        }
                        .background(TerminalDotGridBackground())
                    }
                } else if let errorMessage {
                    ErrorRetryView(message: errorMessage) {
                        Task { await reload() }
                    }
                    .background(TerminalDotGridBackground())
                } else {
                    ProgressView(L10n.string("common.loading"))
                        .font(.system(size: 12, design: .monospaced))
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(TerminalDotGridBackground())
                }
            }
        }
        .toolbar(.hidden, for: .navigationBar)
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
        if let cached = container.cache.codeGraphs, graphs == nil {
            graphs = cached
        }
        do {
            let fresh = try await container.api.codeGraphs()
            container.cache.setCodeGraphs(fresh)
            graphs = fresh
            errorMessage = nil
        } catch {
            if displayedGraphs == nil {
                errorMessage = error.localizedDescription
            }
        }
    }
}
