import SwiftUI

struct KnowledgeView: View {
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme

    @State private var items: [Knowledge]?
    @State private var expandedId: String?
    @State private var errorMessage: String?
    @State private var pendingForget: Knowledge?

    var body: some View {
        Group {
            if let items {
                if items.isEmpty {
                    ScrollView {
                        ContentUnavailableView(
                            L10n.string("knowledge.empty"),
                            systemImage: "lightbulb"
                        )
                        .padding(.top, 80)
                    }
                    .background(theme.backgroundGradient.ignoresSafeArea())
                    .refreshable { await reload() }
                } else {
                    List {
                        ForEach(items) { item in
                            knowledgeRow(item)
                                .listRowBackground(theme.slate.opacity(0.65))
                        }
                    }
                    .listStyle(.insetGrouped)
                    .blossomListSurface(theme)
                    .refreshable { await reload() }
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
        .navigationTitle(L10n.string("knowledge.title"))
        .navigationBarTitleDisplayMode(.inline)
        .alert(L10n.string("knowledge.forget.title"), isPresented: Binding(
            get: { pendingForget != nil },
            set: { if !$0 { pendingForget = nil } }
        )) {
            Button(L10n.string("common.cancel"), role: .cancel) { pendingForget = nil }
            Button(L10n.string("knowledge.forget"), role: .destructive) {
                if let target = pendingForget {
                    pendingForget = nil
                    forget(target)
                }
            }
        } message: {
            if let target = pendingForget {
                Text(target.content)
            }
        }
        .task {
            await reload()
        }
    }

    private func knowledgeRow(_ item: Knowledge) -> some View {
        let isOpen = expandedId == item.id
        let header = [
            BlossomFormatters.kindLabel(item.kind),
            item.scope,
            BlossomFormatters.relativeTime(fromMs: item.updatedAt),
        ]
        .compactMap { $0 }
        .filter { !$0.isEmpty }
        .joined(separator: "  ·  ")

        return VStack(alignment: .leading, spacing: 8) {
            Text(header)
                .font(.caption.weight(.semibold))
                .foregroundStyle(theme.rose)

            Text(item.content)
                .foregroundStyle(theme.ink)
                .lineLimit(isOpen ? nil : 4)

            if isOpen {
                if let ref = item.sourceRef, !ref.isEmpty {
                    Text(L10n.format("knowledge.source", ref))
                        .font(.caption2)
                        .foregroundStyle(theme.muted)
                }
                HStack {
                    Spacer()
                    Button(L10n.string("knowledge.forget"), role: .destructive) {
                        pendingForget = item
                    }
                    .font(.caption.weight(.semibold))
                }
            }
        }
        .padding(.vertical, 4)
        .contentShape(Rectangle())
        .onTapGesture {
            expandedId = isOpen ? nil : item.id
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            Button(role: .destructive) {
                pendingForget = item
            } label: {
                Label(L10n.string("knowledge.forget"), systemImage: "trash")
            }
        }
    }

    private func reload() async {
        do {
            items = try await container.api.knowledge()
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func forget(_ item: Knowledge) {
        Task {
            do {
                try await container.api.forgetKnowledge(id: item.id, version: item.version)
                items?.removeAll { $0.id == item.id }
                toastMessage = L10n.string("knowledge.toast.forgotten")
            } catch {
                toastMessage = error.localizedDescription
            }
        }
    }
}
