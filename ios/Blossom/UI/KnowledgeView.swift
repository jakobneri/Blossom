import SwiftUI

struct KnowledgeView: View {
    @Binding var toastMessage: String?
    var onOpenCommandPalette: (() -> Void)? = nil

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme

    @State private var items: [Knowledge]?
    @State private var expandedId: String?
    @State private var errorMessage: String?
    @State private var pendingForget: Knowledge?

    private var displayedItems: [Knowledge]? {
        items ?? container.cache.knowledge
    }

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: L10n.string("knowledge.title"),
                trailing: {
                    if let onOpenCommandPalette {
                        TerminalIconButton(systemName: "magnifyingglass", action: onOpenCommandPalette)
                    }
                }
            )

            Group {
                if let items = displayedItems {
                    if items.isEmpty {
                        ScrollView {
                            VStack(spacing: 10) {
                                TerminalBadge(text: "EMPTY", role: .knowledge)
                                Text(L10n.string("knowledge.empty"))
                                    .font(.system(size: 12.5, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)
                            }
                            .padding(.top, 80)
                            .frame(maxWidth: .infinity)
                        }
                        .background(TerminalDotGridBackground())
                        .refreshable { await reload() }
                    } else {
                        ScrollView {
                            LazyVStack(spacing: 8) {
                                ForEach(items) { item in
                                    knowledgeRow(item)
                                }
                            }
                            .padding(14)
                        }
                        .background(TerminalDotGridBackground())
                        .refreshable { await reload() }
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
        let rel = BlossomFormatters.relativeTime(fromMs: item.updatedAt)

        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                TerminalBadge(text: BlossomFormatters.kindLabel(item.kind), role: .knowledge)
                if let scope = item.scope, !scope.isEmpty {
                    TerminalBadge(text: scope, role: .meta)
                }
                Spacer()
                if !rel.isEmpty {
                    Text(rel)
                        .font(.system(size: 10.5, design: .monospaced))
                        .foregroundStyle(theme.inkMuted)
                }
            }

            Text(item.content)
                .font(.system(size: 13, design: .monospaced))
                .foregroundStyle(theme.ink)
                .lineLimit(isOpen ? nil : 4)
                .frame(maxWidth: .infinity, alignment: .leading)

            if isOpen {
                if let ref = item.sourceRef, !ref.isEmpty {
                    Text(L10n.format("knowledge.source", ref))
                        .font(.system(size: 10.5, design: .monospaced))
                        .foregroundStyle(theme.inkMuted)
                }
                HStack {
                    Spacer()
                    Button(L10n.string("knowledge.forget").uppercased()) {
                        pendingForget = item
                    }
                    .buttonStyle(TerminalButtonStyle(variant: .danger))
                }
            }
        }
        .terminalCard(border: isOpen ? theme.knowledge : theme.border)
        .contentShape(Rectangle())
        .onTapGesture {
            expandedId = isOpen ? nil : item.id
        }
    }

    private func reload() async {
        if let cached = container.cache.knowledge, items == nil {
            items = cached
        }
        do {
            let fresh = try await container.api.knowledge()
            container.cache.setKnowledge(fresh)
            items = fresh
            errorMessage = nil
        } catch {
            if displayedItems == nil {
                errorMessage = error.localizedDescription
            }
        }
    }

    private func forget(_ item: Knowledge) {
        Task {
            do {
                try await container.api.forgetKnowledge(id: item.id, version: item.version)
                container.cache.removeKnowledge(id: item.id)
                items?.removeAll { $0.id == item.id }
                toastMessage = L10n.string("knowledge.toast.forgotten")
            } catch {
                toastMessage = error.localizedDescription
            }
        }
    }
}
