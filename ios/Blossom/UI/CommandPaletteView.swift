import SwiftUI

struct CommandPaletteView: View {
    let onSelectRoute: (BlossomRoute) -> Void
    let onSelectTab: (MainTabView.Tab) -> Void
    let onNewNote: () -> Void

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var query = ""
    @State private var remoteHits: [SearchHit] = []
    @State private var codeHits: [CodeSymbolHit] = []
    @FocusState private var isFocused: Bool

    private struct PaletteItem: Identifiable {
        let id: String
        let group: String
        let badge: String
        let role: TerminalRole
        let title: String
        let meta: String
        let action: () -> Void
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Text(">")
                    .font(.system(size: 15, weight: .bold, design: .monospaced))
                    .foregroundStyle(theme.focus)

                TextField(L10n.string("cmd.placeholder"), text: $query)
                    .focused($isFocused)
                    .font(.system(size: 13, design: .monospaced))
                    .foregroundStyle(theme.ink)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()

                Button {
                    dismiss()
                } label: {
                    Text("ESC")
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(theme.inkDim)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 4)
                        .background(theme.raised)
                        .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .background(theme.panel)
            .overlay(alignment: .bottom) {
                Rectangle().fill(theme.borderHi).frame(height: 1)
            }

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    let sections = groupedItems
                    if sections.isEmpty {
                        Text(L10n.string("cmd.empty"))
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(theme.inkMuted)
                            .padding(.top, 20)
                    } else {
                        ForEach(sections, id: \.group) { section in
                            VStack(alignment: .leading, spacing: 6) {
                                TerminalSectionHeader(title: section.group)
                                ForEach(section.items) { item in
                                    Button {
                                        dismiss()
                                        item.action()
                                    } label: {
                                        HStack(spacing: 10) {
                                            TerminalBadge(text: item.badge, role: item.role)
                                            VStack(alignment: .leading, spacing: 2) {
                                                Text(item.title)
                                                    .font(.system(size: 12.5, weight: .medium, design: .monospaced))
                                                    .foregroundStyle(theme.ink)
                                                    .lineLimit(1)
                                                if !item.meta.isEmpty {
                                                    Text(item.meta)
                                                        .font(.system(size: 10.5, design: .monospaced))
                                                        .foregroundStyle(theme.inkMuted)
                                                        .lineLimit(1)
                                                }
                                            }
                                            Spacer()
                                        }
                                        .padding(10)
                                        .background(theme.surface)
                                        .overlay(Rectangle().stroke(theme.border, lineWidth: 1))
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }
                    }
                }
                .padding(14)
            }
        }
        .background(TerminalDotGridBackground())
        .onAppear { isFocused = true }
        .task(id: query) {
            await runSearch()
        }
    }

    private var groupedItems: [(group: String, items: [PaletteItem])] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var all: [PaletteItem] = []

        for h in remoteHits {
            let isNote = h.kind == "note"
            all.append(
                PaletteItem(
                    id: "hit:\(h.kind):\(h.id)",
                    group: isNote ? L10n.string("cmd.groupNotes") : L10n.string("cmd.groupKnowledge"),
                    badge: isNote ? L10n.string("cmd.badgeNote") : L10n.string("cmd.badgeKnowledge"),
                    role: isNote ? .note : .knowledge,
                    title: h.title,
                    meta: h.path ?? "",
                    action: {
                        if isNote {
                            onSelectRoute(.note(h.id))
                        } else {
                            onSelectTab(.knowledge)
                        }
                    }
                )
            )
        }

        for c in codeHits {
            all.append(
                PaletteItem(
                    id: "code:\(c.graphId):\(c.key)",
                    group: L10n.string("cmd.groupCode"),
                    badge: c.kind.uppercased(),
                    role: .code,
                    title: c.label,
                    meta: [c.graphName, c.sourceFile].compactMap { $0 }.joined(separator: " · "),
                    action: {
                        onSelectRoute(.code(id: c.graphId, symbol: c.key))
                    }
                )
            )
        }

        var staticItems: [PaletteItem] = [
            PaletteItem(
                id: "act:new-note",
                group: L10n.string("cmd.groupActions"),
                badge: L10n.string("cmd.badgeNew"),
                role: .ok,
                title: L10n.string("cmd.newNote"),
                meta: "INBOX/",
                action: onNewNote
            ),
            PaletteItem(
                id: "nav:notes",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .focus,
                title: L10n.string("tab.notes"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectTab(.notes) }
            ),
            PaletteItem(
                id: "nav:graph",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .focus,
                title: L10n.string("tab.graph"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectTab(.graph) }
            ),
            PaletteItem(
                id: "nav:knowledge",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .focus,
                title: L10n.string("tab.knowledge"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectTab(.knowledge) }
            ),
            PaletteItem(
                id: "nav:codes",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .code,
                title: L10n.string("settings.code"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectRoute(.codeList) }
            ),
            PaletteItem(
                id: "nav:maintenance",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .warn,
                title: L10n.string("settings.maintenance"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectRoute(.maintenance) }
            ),
            PaletteItem(
                id: "nav:stats",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .note,
                title: L10n.string("settings.stats"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectRoute(.stats) }
            ),
            PaletteItem(
                id: "nav:appearance",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .meta,
                title: L10n.string("settings.appearance"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectRoute(.appearance) }
            ),
            PaletteItem(
                id: "nav:trash",
                group: L10n.string("cmd.groupNav"),
                badge: L10n.string("cmd.badgeGo"),
                role: .danger,
                title: L10n.string("settings.trash"),
                meta: L10n.string("cmd.badgeView"),
                action: { onSelectRoute(.trash) }
            ),
        ]

        for presetID in ThemePresetID.allCases {
            let p = presetID.palette
            staticItems.append(
                PaletteItem(
                    id: "theme:\(p.id.rawValue)",
                    group: L10n.string("cmd.groupTheme"),
                    badge: p.isLight ? L10n.string("cmd.badgeLight") : L10n.string("cmd.badgeDark"),
                    role: .meta,
                    title: L10n.format("cmd.themePrefix", p.name),
                    meta: L10n.string(p.subtitleKey),
                    action: { theme.selectPreset(presetID) }
                )
            )
        }

        if q.isEmpty {
            all.append(contentsOf: staticItems)
        } else {
            all.append(contentsOf: staticItems.filter {
                $0.title.lowercased().contains(q) || $0.group.lowercased().contains(q) || $0.meta.lowercased().contains(q)
            })
        }

        var order: [String] = []
        var map: [String: [PaletteItem]] = [:]
        for item in all {
            if map[item.group] == nil {
                order.append(item.group)
                map[item.group] = []
            }
            map[item.group]?.append(item)
        }
        return order.compactMap { g in
            guard let items = map[g], !items.isEmpty else { return nil }
            return (g, items)
        }
    }

    private func runSearch() async {
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !term.isEmpty else {
            remoteHits = []
            codeHits = []
            return
        }
        try? await Task.sleep(for: .milliseconds(200))
        guard !Task.isCancelled else { return }

        async let notesTask = (try? container.api.search(query: term, scope: "all")) ?? []
        async let codeTask: [CodeSymbolHit] = term.count >= 2
            ? ((try? container.api.codeSymbols(query: term, limit: 6)) ?? [])
            : []

        let (hits, codes) = await (notesTask, codeTask)
        guard !Task.isCancelled else { return }
        remoteHits = Array(hits.prefix(8))
        codeHits = Array(codes.prefix(6))
    }
}
