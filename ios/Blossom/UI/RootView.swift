import SwiftUI

struct RootView: View {
    @Environment(AuthManager.self) private var auth

    var body: some View {
        Group {
            if auth.session == nil {
                LoginView()
            } else {
                MainTabView()
            }
        }
        .background(TerminalDotGridBackground())
    }
}

struct MainTabView: View {
    enum Tab: Hashable {
        case notes, search, graph, knowledge, more
    }

    @Environment(OutboxStore.self) private var outbox
    @State private var selectedTab: Tab = .notes
    @State private var notesPath = NavigationPath()
    @State private var searchPath = NavigationPath()
    @State private var graphPath = NavigationPath()
    @State private var knowledgePath = NavigationPath()
    @State private var morePath = NavigationPath()
    @State private var toastMessage: String?
    @State private var showCommandPalette = false
    @State private var showQuickNewNote = false

    var body: some View {
        TabView(selection: $selectedTab) {
            NavigationStack(path: $notesPath) {
                FolderView(
                    path: "",
                    showBack: false,
                    toastMessage: $toastMessage,
                    onOpenCommandPalette: { showCommandPalette = true }
                )
                .navigationDestination(for: BlossomRoute.self) { route in
                    destination(for: route)
                }
            }
            .tabItem {
                Label(L10n.string("tab.notes"), systemImage: "folder")
            }
            .tag(Tab.notes)

            NavigationStack(path: $searchPath) {
                SearchView(
                    initialQuery: "",
                    showBack: false,
                    toastMessage: $toastMessage,
                    onOpenCommandPalette: { showCommandPalette = true }
                )
                .navigationDestination(for: BlossomRoute.self) { route in
                    destination(for: route)
                }
            }
            .tabItem {
                Label(L10n.string("tab.search"), systemImage: "magnifyingglass")
            }
            .tag(Tab.search)

            NavigationStack(path: $graphPath) {
                MetalGraphView(
                    mode: .main,
                    showBack: false,
                    isActive: selectedTab == .graph && graphPath.isEmpty,
                    onOpenNote: { id in graphPath.append(BlossomRoute.note(id)) },
                    onOpenCodeGraph: { id in graphPath.append(BlossomRoute.code(id: id, symbol: nil)) },
                    onOpenEntity: { id in graphPath.append(BlossomRoute.entity(id)) },
                    onOpenCommandPalette: { showCommandPalette = true }
                )
                .navigationDestination(for: BlossomRoute.self) { route in
                    destination(for: route)
                }
            }
            .tabItem {
                Label(L10n.string("tab.graph"), systemImage: "point.3.connected.trianglepath.dotted")
            }
            .tag(Tab.graph)

            NavigationStack(path: $knowledgePath) {
                KnowledgeView(
                    toastMessage: $toastMessage,
                    onOpenCommandPalette: { showCommandPalette = true }
                )
                .navigationDestination(for: BlossomRoute.self) { route in
                    destination(for: route)
                }
            }
            .tabItem {
                Label(L10n.string("tab.knowledge"), systemImage: "lightbulb")
            }
            .tag(Tab.knowledge)

            NavigationStack(path: $morePath) {
                SettingsView(
                    toastMessage: $toastMessage,
                    onOpenCommandPalette: { showCommandPalette = true }
                )
                .navigationDestination(for: BlossomRoute.self) { route in
                    destination(for: route)
                }
            }
            .tabItem {
                Label(L10n.string("tab.more"), systemImage: "terminal")
            }
            .badge(outbox.items.count)
            .tag(Tab.more)
        }
        .overlay(alignment: .bottom) {
            if let toastMessage {
                TerminalToastBanner(message: toastMessage)
                    .padding(.horizontal, 14)
                    .padding(.bottom, 82)
                    .allowsHitTesting(false)
            }
        }
        .task(id: toastMessage) {
            guard toastMessage != nil else { return }
            try? await Task.sleep(for: .seconds(2.4))
            toastMessage = nil
        }
        .sheet(isPresented: $showCommandPalette) {
            CommandPaletteView(
                onSelectRoute: { route in pushToCurrentTab(route) },
                onSelectTab: { tab in selectedTab = tab },
                onNewNote: { showQuickNewNote = true }
            )
        }
        .sheet(isPresented: $showQuickNewNote) {
            NavigationStack {
                NoteEditorView(mode: .new(defaultFolder: ""), toastMessage: $toastMessage)
            }
        }
        .background {
            Button("") { showCommandPalette = true }
                .keyboardShortcut("k", modifiers: .command)
                .opacity(0)
        }
    }

    @ViewBuilder
    private func destination(for route: BlossomRoute) -> some View {
        switch route {
        case .folder(let path):
            FolderView(
                path: path,
                showBack: true,
                toastMessage: $toastMessage,
                onOpenCommandPalette: { showCommandPalette = true }
            )
        case .note(let id):
            NoteDetailView(noteId: id, toastMessage: $toastMessage)
        case .search(let query):
            SearchView(
                initialQuery: query,
                showBack: true,
                toastMessage: $toastMessage,
                onOpenCommandPalette: { showCommandPalette = true }
            )
        case .stats:
            BlossomWebViewScreen(
                title: L10n.string("settings.stats"),
                page: "stats",
                showBack: true,
                onOpenNote: { id in pushToCurrentTab(BlossomRoute.note(id)) },
                onOpenEntity: { id in pushToCurrentTab(BlossomRoute.entity(id)) },
                onOpenCommandPalette: { showCommandPalette = true }
            )
        case .appearance:
            BlossomWebViewScreen(
                title: L10n.string("settings.appearance"),
                page: "settings",
                showBack: true,
                onOpenNote: { id in pushToCurrentTab(BlossomRoute.note(id)) },
                onOpenEntity: { id in pushToCurrentTab(BlossomRoute.entity(id)) },
                onOpenCommandPalette: { showCommandPalette = true }
            )
        case .codeList:
            CodeListView(onOpenCommandPalette: { showCommandPalette = true })
        case .code(let id, let symbol):
            MetalGraphView(
                mode: .code(id: id, initialSymbol: symbol),
                showBack: true,
                isActive: true,
                onOpenNote: { noteId in pushToCurrentTab(BlossomRoute.note(noteId)) },
                onOpenCodeGraph: { gid in pushToCurrentTab(BlossomRoute.code(id: gid, symbol: nil)) },
                onOpenEntity: { eid in pushToCurrentTab(BlossomRoute.entity(eid)) },
                onOpenCommandPalette: { showCommandPalette = true }
            )
        case .maintenance:
            BlossomWebViewScreen(
                title: L10n.string("settings.maintenance"),
                page: "maintenance",
                showBack: true,
                onOpenNote: { id in pushToCurrentTab(BlossomRoute.note(id)) },
                onOpenEntity: { id in pushToCurrentTab(BlossomRoute.entity(id)) },
                onOpenCommandPalette: { showCommandPalette = true }
            )
        case .trash:
            BlossomWebViewScreen(
                title: L10n.string("settings.trash"),
                page: "trash",
                showBack: true,
                onOpenNote: { id in pushToCurrentTab(BlossomRoute.note(id)) },
                onOpenEntity: { id in pushToCurrentTab(BlossomRoute.entity(id)) },
                onOpenCommandPalette: { showCommandPalette = true }
            )
        case .entity(let id):
            BlossomWebViewScreen(
                title: "Entity",
                page: "e/\(id)",
                showBack: true,
                onOpenNote: { noteId in pushToCurrentTab(BlossomRoute.note(noteId)) },
                onOpenEntity: { eid in pushToCurrentTab(BlossomRoute.entity(eid)) },
                onOpenCommandPalette: { showCommandPalette = true }
            )
        }
    }

    private func pushToCurrentTab(_ route: BlossomRoute) {
        switch selectedTab {
        case .notes: notesPath.append(route)
        case .search: searchPath.append(route)
        case .graph: graphPath.append(route)
        case .knowledge: knowledgePath.append(route)
        case .more: morePath.append(route)
        }
    }
}
