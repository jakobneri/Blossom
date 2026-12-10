import SwiftUI

struct RootView: View {
    @Environment(AuthManager.self) private var auth
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        Group {
            if auth.session == nil {
                LoginView()
            } else {
                MainTabView()
            }
        }
        .background(theme.backgroundGradient.ignoresSafeArea())
    }
}

struct MainTabView: View {
    enum Tab: Hashable {
        case notes, search, graph, knowledge, more
    }

    @Environment(BlossomTheme.self) private var theme
    @State private var selectedTab: Tab = .notes
    @State private var notesPath = NavigationPath()
    @State private var searchPath = NavigationPath()
    @State private var graphPath = NavigationPath()
    @State private var morePath = NavigationPath()
    @State private var toastMessage: String?

    var body: some View {
        TabView(selection: $selectedTab) {
            NavigationStack(path: $notesPath) {
                FolderView(path: "", toastMessage: $toastMessage)
                    .navigationDestination(for: BlossomRoute.self) { route in
                        destination(for: route)
                    }
            }
            .tabItem {
                Label(L10n.string("tab.notes"), systemImage: "folder.fill")
            }
            .tag(Tab.notes)

            NavigationStack(path: $searchPath) {
                SearchView(initialQuery: "", toastMessage: $toastMessage)
                    .navigationDestination(for: BlossomRoute.self) { route in
                        destination(for: route)
                    }
            }
            .tabItem {
                Label(L10n.string("tab.search"), systemImage: "magnifyingglass")
            }
            .tag(Tab.search)

            NavigationStack(path: $graphPath) {
                BlossomWebViewScreen(
                    title: L10n.string("tab.graph"),
                    page: "graph",
                    onOpenNote: { id in graphPath.append(BlossomRoute.note(id)) },
                    onOpenEntity: { id in graphPath.append(BlossomRoute.entity(id)) }
                )
                .navigationDestination(for: BlossomRoute.self) { route in
                    destination(for: route)
                }
            }
            .tabItem {
                Label(L10n.string("tab.graph"), systemImage: "point.3.connected.trianglepath.dotted")
            }
            .tag(Tab.graph)

            NavigationStack {
                KnowledgeView(toastMessage: $toastMessage)
            }
            .tabItem {
                Label(L10n.string("tab.knowledge"), systemImage: "lightbulb.fill")
            }
            .tag(Tab.knowledge)

            NavigationStack(path: $morePath) {
                SettingsView(toastMessage: $toastMessage)
                    .navigationDestination(for: BlossomRoute.self) { route in
                        destination(for: route)
                    }
            }
            .tabItem {
                Label(L10n.string("tab.more"), systemImage: "gearshape.fill")
            }
            .tag(Tab.more)
        }
        .tint(theme.rose)
        .blossomToast($toastMessage)
    }

    @ViewBuilder
    private func destination(for route: BlossomRoute) -> some View {
        switch route {
        case .folder(let path):
            FolderView(path: path, toastMessage: $toastMessage)
        case .note(let id):
            NoteDetailView(noteId: id, toastMessage: $toastMessage)
        case .search(let query):
            SearchView(initialQuery: query, toastMessage: $toastMessage)
        case .stats:
            BlossomWebViewScreen(
                title: L10n.string("settings.stats"),
                page: "stats",
                onOpenNote: { id in morePath.append(BlossomRoute.note(id)) },
                onOpenEntity: { id in morePath.append(BlossomRoute.entity(id)) }
            )
        case .appearance:
            BlossomWebViewScreen(
                title: L10n.string("settings.appearance"),
                page: "settings",
                onOpenNote: { id in morePath.append(BlossomRoute.note(id)) },
                onOpenEntity: { id in morePath.append(BlossomRoute.entity(id)) }
            )
        case .codeList:
            CodeListView()
        case .code(let id, let symbol):
            let encoded = symbol?.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed)
            let page = encoded.map { "code/\(id)?symbol=\($0)" } ?? "code/\(id)"
            BlossomWebViewScreen(
                title: L10n.string("code.title"),
                page: page,
                onOpenNote: { id in pushToCurrentTab(BlossomRoute.note(id)) },
                onOpenEntity: { id in pushToCurrentTab(BlossomRoute.entity(id)) }
            )
        case .entity(let id):
            BlossomWebViewScreen(
                title: "Entity",
                page: "e/\(id)",
                onOpenNote: { id in pushToCurrentTab(BlossomRoute.note(id)) },
                onOpenEntity: { id in pushToCurrentTab(BlossomRoute.entity(id)) }
            )
        }
    }

    private func pushToCurrentTab(_ route: BlossomRoute) {
        switch selectedTab {
        case .notes: notesPath.append(route)
        case .search: searchPath.append(route)
        case .graph: graphPath.append(route)
        case .more: morePath.append(route)
        case .knowledge: break
        }
    }
}
